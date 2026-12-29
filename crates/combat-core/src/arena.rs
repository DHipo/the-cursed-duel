use core::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::camera::CameraPose;
use crate::combat::{
    ActionState, AttackContact, CombatEvent, CombatEvents, HitstunKind,
    sphere_hits_vertical_capsule,
};
use crate::config::{ConfigError, FighterPhysicsConfig, SimConfig};
use crate::frame_meter::{FrameMeter, FrameStateKind};
use crate::input::{DualInputFrame, FighterSlot, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, COMBO_BUFFER_WINDOW, JUST_FRAME_VANISH_WINDOW, RelDir};
use crate::locomotion::{
    FighterState, LocomotionState, advance_locomotion_state, resolve_lock_on_xz,
};
use crate::moves::{
    CancelCondition, CancelTrigger, HEAVY_FULL_CHARGE_TICKS, HEAVY_MAX_HOLD_TICKS, HitReaction,
    MoveId, VANISH_COOLDOWN_TICKS, VANISH_DURATION_TICKS, move_spec,
};
use crate::{DT_SECONDS, Tick};

const SPAWN_HALF_SEPARATION: f32 = 3.5;
const VANISH_BEHIND_DISTANCE: f32 = 1.35;
const AIR_PURSUIT_STOP_DISTANCE: f32 = 1.25;
const CLASH_HITSTOP_TICKS: u16 = 12;
const CLASH_PUSHBACK_METERS: f32 = 0.45;
const FRONT_GUARD_DOT_THRESHOLD: f32 = -0.25;
const GROUND_HITSTUN_FRICTION: f32 = 8.0;
const DEFAULT_KNOCKDOWN_TICKS: u16 = 24;

/// Deterministic Stage 1.2 arena simulation holding both fighters, camera, and Frame Meter.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaSimulation {
    tick: Tick,
    config: SimConfig,
    p1: FighterState,
    p2: FighterState,
    camera: CameraPose,
    frame_meter: FrameMeter,
}

impl ArenaSimulation {
    /// Creates a new validated arena simulation at tick 0.
    pub fn new(config: SimConfig) -> Result<Self, ConfigError> {
        config.validate()?;
        let (p1, p2) = initial_fighters();
        let camera = CameraPose::initial(&p1, &p2, &config);
        Ok(Self {
            tick: Tick::default(),
            config,
            p1,
            p2,
            camera,
            frame_meter: FrameMeter::new(),
        })
    }

    /// Creates a standard 1v1 duel simulation using validated default tuning parameters.
    #[must_use]
    pub fn default_duel() -> Self {
        let config = SimConfig::default_duel();
        let (p1, p2) = initial_fighters();
        let camera = CameraPose::initial(&p1, &p2, &config);
        Self {
            tick: Tick::default(),
            config,
            p1,
            p2,
            camera,
            frame_meter: FrameMeter::new(),
        }
    }

    /// Resets positions, HP, states, input buffers, Frame Meter, camera pose, and tick counter.
    pub fn reset(&mut self) {
        let (p1, p2) = initial_fighters();
        self.p1 = p1;
        self.p2 = p2;
        self.camera = CameraPose::initial(&self.p1, &self.p2, &self.config);
        self.frame_meter.reset();
        self.tick = Tick::default();
    }

    /// Advances the arena by one fixed 60 Hz tick without port priority.
    pub fn step(&mut self, inputs: DualInputFrame) -> CombatEvents {
        let mut events = CombatEvents::default();
        let current_tick = self.tick.0;

        // Phase 1: Input ingestion (ALWAYS runs even during hitstop so inputs are never dropped).
        self.p1.input_buffer.push(current_tick, inputs.p1);
        self.p2.input_buffer.push(current_tick, inputs.p2);

        let p1_prev_pos = self.p1.position;
        let p2_prev_pos = self.p2.position;
        let p1_prev_fwd = self.p1.facing;
        let p2_prev_fwd = self.p2.facing;

        // Defensive Guard-Cancel / Hitstun Vanish (when cooldown is ready).
        try_stun_cancel_vanish(
            FighterSlot::P1,
            &mut self.p1,
            p2_prev_pos,
            p2_prev_fwd,
            inputs.p1,
            &self.config,
            &mut events,
        );
        try_stun_cancel_vanish(
            FighterSlot::P2,
            &mut self.p2,
            p1_prev_pos,
            p1_prev_fwd,
            inputs.p2,
            &self.config,
            &mut events,
        );

        // Phase 2: Cooldowns & hitstop gate.
        self.p1.vanish_cooldown_ticks = self.p1.vanish_cooldown_ticks.saturating_sub(1);
        self.p2.vanish_cooldown_ticks = self.p2.vanish_cooldown_ticks.saturating_sub(1);

        let p1_frozen = if self.p1.hitstop_ticks > 0 {
            self.p1.hitstop_ticks -= 1;
            self.p1.input_buffer.freeze_age_for_hitstop();
            true
        } else {
            false
        };
        let p2_frozen = if self.p2.hitstop_ticks > 0 {
            self.p2.hitstop_ticks -= 1;
            self.p2.input_buffer.freeze_age_for_hitstop();
            true
        } else {
            false
        };

        // Phase 3 & 4: Action transitions, cancel DAG, kinematics & startup micro-homing.
        if !p1_frozen {
            advance_fighter_tick(
                FighterSlot::P1,
                &mut self.p1,
                p2_prev_pos,
                inputs.p1,
                current_tick,
                &self.config.fighter,
                &mut events,
            );
        }
        if !p2_frozen {
            advance_fighter_tick(
                FighterSlot::P2,
                &mut self.p2,
                p1_prev_pos,
                inputs.p2,
                current_tick,
                &self.config.fighter,
                &mut events,
            );
        }

        // Skip pushboxes while either combatant is vanishing to avoid teleport push artefacts.
        if !matches!(self.p1.action, ActionState::Vanish { .. })
            && !matches!(self.p2.action, ActionState::Vanish { .. })
        {
            resolve_pushboxes(&mut self.p1, &mut self.p2, &self.config.fighter);
        }

        let max_fighter_radius = self.config.arena.radius - self.config.fighter.pushbox_radius;
        clamp_fighter_to_arena(&mut self.p1, max_fighter_radius);
        clamp_fighter_to_arena(&mut self.p2, max_fighter_radius);

        // Refresh lock-on facing only in free locomotion / charging (locks facing in guard/recovery!).
        let p1_post = self.p1.position;
        let p2_post = self.p2.position;
        if should_auto_lock_facing(self.p1.action) {
            self.p1.facing = resolve_lock_on_xz(p1_post, p2_post, self.p1.facing);
        }
        if should_auto_lock_facing(self.p2.action) {
            self.p2.facing = resolve_lock_on_xz(p2_post, p1_post, self.p2.facing);
        }

        // Phase 5: Simultaneous 3D hitbox vs hurtbox detection (zero port priority).
        resolve_combat_collisions(
            &mut self.p1,
            &mut self.p2,
            current_tick,
            &self.config,
            &mut events,
        );

        // Phase 6: Frame Meter sampling, camera update, and tick increment.
        if events.iter().any(|e| {
            matches!(
                e,
                CombatEvent::HitLanded { .. } | CombatEvent::AttackBlocked { .. }
            )
        }) {
            self.frame_meter.p1_advantage = Some(
                i32::from(self.p2.busy_ticks_remaining())
                    - i32::from(self.p1.busy_ticks_remaining()),
            );
        }
        self.frame_meter
            .p1
            .record(FrameStateKind::from_fighter(&self.p1));
        self.frame_meter
            .p2
            .record(FrameStateKind::from_fighter(&self.p2));

        self.camera.step(&self.p1, &self.p2, &self.config);
        self.tick = self.tick.next();
        events
    }

    #[must_use]
    pub const fn tick(&self) -> Tick {
        self.tick
    }

    #[must_use]
    pub const fn config(&self) -> &SimConfig {
        &self.config
    }

    #[must_use]
    pub const fn p1(&self) -> &FighterState {
        &self.p1
    }

    #[must_use]
    pub const fn p2(&self) -> &FighterState {
        &self.p2
    }

    #[must_use]
    pub const fn fighter(&self, slot: FighterSlot) -> &FighterState {
        match slot {
            FighterSlot::P1 => &self.p1,
            FighterSlot::P2 => &self.p2,
        }
    }

    #[must_use]
    pub const fn camera(&self) -> &CameraPose {
        &self.camera
    }

    #[must_use]
    pub const fn frame_meter(&self) -> &FrameMeter {
        &self.frame_meter
    }

    #[must_use]
    pub fn horizontal_distance(&self) -> f32 {
        Vec2::new(
            self.p2.position.x - self.p1.position.x,
            self.p2.position.z - self.p1.position.z,
        )
        .length()
    }
}

fn initial_fighters() -> (FighterState, FighterState) {
    let p1 = FighterState::new(
        Vec3::new(0.0, 0.0, SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, -1.0),
    );
    let p2 = FighterState::new(
        Vec3::new(0.0, 0.0, -SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, 1.0),
    );
    (p1, p2)
}

const fn should_auto_lock_facing(action: ActionState) -> bool {
    matches!(
        action,
        ActionState::Locomotion(_) | ActionState::ChargingHeavy { .. } | ActionState::Vanish { .. }
    )
}

fn try_stun_cancel_vanish(
    slot: FighterSlot,
    defender: &mut FighterState,
    attacker_pos: Vec3,
    attacker_fwd: Vec2,
    input: PlayerInputFrame,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let in_stun_cancelable_state = matches!(
        defender.action,
        ActionState::Guarding {
            blockstun_ticks: 1..
        } | ActionState::Hitstun { .. }
    );
    if in_stun_cancelable_state
        && input.guard_down
        && input.dash_just_pressed
        && defender.vanish_cooldown_ticks == 0
    {
        execute_vanish(slot, defender, attacker_pos, attacker_fwd, cfg, events);
    }
}

fn execute_vanish(
    slot: FighterSlot,
    defender: &mut FighterState,
    attacker_pos: Vec3,
    attacker_fwd: Vec2,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let fwd = attacker_fwd.normalize_or(Vec2::new(0.0, -1.0));
    let mut behind_pos = Vec3::new(
        attacker_pos.x - fwd.x * VANISH_BEHIND_DISTANCE,
        attacker_pos.y.max(0.0),
        attacker_pos.z - fwd.y * VANISH_BEHIND_DISTANCE,
    );
    let max_r = cfg.arena.radius - cfg.fighter.pushbox_radius;
    let xz = Vec2::new(behind_pos.x, behind_pos.z);
    let len = xz.length();
    if len > max_r {
        let clamped = (xz / len) * max_r;
        behind_pos.x = clamped.x;
        behind_pos.z = clamped.y;
    }

    defender.position = behind_pos;
    defender.velocity = Vec3::ZERO;
    defender.facing = resolve_lock_on_xz(behind_pos, attacker_pos, fwd);
    defender.hitstop_ticks = 0;
    defender.vanish_cooldown_ticks = VANISH_COOLDOWN_TICKS;
    defender.action = ActionState::Vanish {
        ticks_left: VANISH_DURATION_TICKS,
    };
    events.push(CombatEvent::Vanished {
        defender: slot,
        behind: slot.opponent(),
    });
}

fn advance_fighter_tick(
    slot: FighterSlot,
    fighter: &mut FighterState,
    opponent_pos: Vec3,
    input: PlayerInputFrame,
    current_tick: u32,
    cfg: &FighterPhysicsConfig,
    events: &mut CombatEvents,
) {
    match fighter.action {
        ActionState::Locomotion(LocomotionState::GroundedFree) => {
            if let Some(action) =
                try_start_grounded_combat_action(slot, fighter, input, current_tick, events)
            {
                fighter.action = action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
            } else if input.guard_down {
                fighter.velocity = Vec3::ZERO;
                fighter.facing = resolve_lock_on_xz(fighter.position, opponent_pos, fighter.facing);
                fighter.action = ActionState::Guarding { blockstun_ticks: 0 };
            } else {
                advance_locomotion_state(
                    fighter,
                    LocomotionState::GroundedFree,
                    opponent_pos,
                    input,
                    cfg,
                );
            }
        }
        ActionState::Locomotion(LocomotionState::Airborne {
            velocity_xz,
            velocity_y,
        }) => {
            if let Some(action) = try_start_air_attack(slot, fighter, current_tick, events) {
                fighter.action = action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
            } else {
                advance_locomotion_state(
                    fighter,
                    LocomotionState::Airborne {
                        velocity_xz,
                        velocity_y,
                    },
                    opponent_pos,
                    input,
                    cfg,
                );
            }
        }
        ActionState::Locomotion(other) => {
            advance_locomotion_state(fighter, other, opponent_pos, input, cfg);
        }
        ActionState::ChargingHeavy {
            move_id,
            charge_ticks,
        } => {
            if !input.heavy_down || charge_ticks >= HEAVY_MAX_HOLD_TICKS {
                let charged = charge_ticks >= HEAVY_FULL_CHARGE_TICKS;
                fighter.action = ActionState::Attacking {
                    move_id,
                    tick: 1,
                    charged,
                    contact: AttackContact::Whiffed,
                };
                events.push(CombatEvent::MoveStarted {
                    attacker: slot,
                    move_id,
                    charged,
                });
                step_combat_motion_if_attacking(fighter, opponent_pos);
            } else {
                fighter.velocity = Vec3::ZERO;
                fighter.action = ActionState::ChargingHeavy {
                    move_id,
                    charge_ticks: charge_ticks.saturating_add(1),
                };
            }
        }
        ActionState::Attacking {
            move_id,
            tick,
            charged,
            contact,
        } => {
            if let Some(next_action) = try_eval_cancel_routes(
                slot,
                fighter,
                move_id,
                tick,
                contact,
                input,
                current_tick,
                events,
            ) {
                fighter.action = next_action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
                return;
            }

            let spec = move_spec(move_id);
            if tick >= spec.total_ticks() {
                fighter.velocity = Vec3::ZERO;
                fighter.action = exit_to_locomotion(fighter.position.y);
            } else {
                fighter.action = ActionState::Attacking {
                    move_id,
                    tick: tick.saturating_add(1),
                    charged,
                    contact,
                };
                step_combat_motion_if_attacking(fighter, opponent_pos);
            }
        }
        ActionState::Guarding { blockstun_ticks } => {
            fighter.velocity = Vec3::ZERO;
            if blockstun_ticks > 1 {
                fighter.action = ActionState::Guarding {
                    blockstun_ticks: blockstun_ticks - 1,
                };
            } else if blockstun_ticks == 1 || input.guard_down {
                fighter.action = ActionState::Guarding { blockstun_ticks: 0 };
            } else {
                fighter.action = ActionState::Locomotion(LocomotionState::GroundedFree);
            }
        }
        ActionState::Vanish { ticks_left } => {
            fighter.velocity = Vec3::ZERO;
            if ticks_left <= 1 {
                fighter.action = exit_to_locomotion(fighter.position.y);
            } else {
                fighter.action = ActionState::Vanish {
                    ticks_left: ticks_left - 1,
                };
            }
        }
        ActionState::Hitstun {
            kind,
            ticks_left,
            mut velocity,
        } => {
            let apply_air_gravity = fighter.position.y > 0.0
                || velocity.y > 0.0
                || matches!(
                    kind,
                    HitstunKind::Launched | HitstunKind::HeavyKnockback | HitstunKind::MeteorSlam
                );
            if apply_air_gravity {
                velocity.y -= cfg.gravity * DT_SECONDS;
            } else {
                let friction = (1.0 - GROUND_HITSTUN_FRICTION * DT_SECONDS).max(0.0);
                velocity.x *= friction;
                velocity.z *= friction;
                velocity.y = 0.0;
            }

            fighter.position += velocity * DT_SECONDS;
            fighter.velocity = velocity;

            if fighter.position.y <= 0.0 {
                fighter.position.y = 0.0;
                velocity.y = 0.0;
                if matches!(kind, HitstunKind::MeteorSlam)
                    || (matches!(kind, HitstunKind::Launched | HitstunKind::HeavyKnockback)
                        && ticks_left <= 1)
                {
                    fighter.velocity = Vec3::ZERO;
                    fighter.action = ActionState::Knockdown {
                        ticks_left: DEFAULT_KNOCKDOWN_TICKS,
                    };
                    return;
                }
            }

            if ticks_left <= 1 && fighter.position.y == 0.0 {
                fighter.velocity = Vec3::ZERO;
                fighter.action = ActionState::Locomotion(LocomotionState::GroundedFree);
            } else {
                fighter.action = ActionState::Hitstun {
                    kind,
                    ticks_left: ticks_left.saturating_sub(1),
                    velocity,
                };
            }
        }
        ActionState::Knockdown { ticks_left } => {
            fighter.position.y = 0.0;
            fighter.velocity = Vec3::ZERO;
            if ticks_left <= 1 {
                fighter.action = ActionState::Locomotion(LocomotionState::GroundedFree);
            } else {
                fighter.action = ActionState::Knockdown {
                    ticks_left: ticks_left - 1,
                };
            }
        }
    }
}

fn try_start_grounded_combat_action(
    slot: FighterSlot,
    fighter: &mut FighterState,
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<ActionState> {
    if fighter
        .input_buffer
        .consume_press(
            current_tick,
            COMBO_BUFFER_WINDOW,
            ButtonMask::HEAVY,
            Some(RelDir::Toward),
        )
        .is_some()
    {
        events.push(CombatEvent::MoveStarted {
            attacker: slot,
            move_id: MoveId::LiftStrike,
            charged: false,
        });
        return Some(ActionState::Attacking {
            move_id: MoveId::LiftStrike,
            tick: 1,
            charged: false,
            contact: AttackContact::Whiffed,
        });
    }
    if fighter
        .input_buffer
        .consume_press(
            current_tick,
            COMBO_BUFFER_WINDOW,
            ButtonMask::HEAVY,
            Some(RelDir::Away),
        )
        .is_some()
    {
        events.push(CombatEvent::MoveStarted {
            attacker: slot,
            move_id: MoveId::SweepKick,
            charged: false,
        });
        return Some(ActionState::Attacking {
            move_id: MoveId::SweepKick,
            tick: 1,
            charged: false,
            contact: AttackContact::Whiffed,
        });
    }
    if fighter
        .input_buffer
        .consume_press(current_tick, COMBO_BUFFER_WINDOW, ButtonMask::HEAVY, None)
        .is_some()
    {
        if input.heavy_down {
            return Some(ActionState::ChargingHeavy {
                move_id: MoveId::HeavySmash,
                charge_ticks: 1,
            });
        }
        events.push(CombatEvent::MoveStarted {
            attacker: slot,
            move_id: MoveId::HeavySmash,
            charged: false,
        });
        return Some(ActionState::Attacking {
            move_id: MoveId::HeavySmash,
            tick: 1,
            charged: false,
            contact: AttackContact::Whiffed,
        });
    }
    if fighter
        .input_buffer
        .consume_press(current_tick, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None)
        .is_some()
    {
        events.push(CombatEvent::MoveStarted {
            attacker: slot,
            move_id: MoveId::Rush1,
            charged: false,
        });
        return Some(ActionState::Attacking {
            move_id: MoveId::Rush1,
            tick: 1,
            charged: false,
            contact: AttackContact::Whiffed,
        });
    }
    None
}

fn try_start_air_attack(
    slot: FighterSlot,
    fighter: &mut FighterState,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<ActionState> {
    if fighter
        .input_buffer
        .consume_press(current_tick, COMBO_BUFFER_WINDOW, ButtonMask::HEAVY, None)
        .is_some()
    {
        events.push(CombatEvent::MoveStarted {
            attacker: slot,
            move_id: MoveId::AirSmashDown,
            charged: false,
        });
        return Some(ActionState::Attacking {
            move_id: MoveId::AirSmashDown,
            tick: 1,
            charged: false,
            contact: AttackContact::Whiffed,
        });
    }
    if fighter
        .input_buffer
        .consume_press(current_tick, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None)
        .is_some()
    {
        events.push(CombatEvent::MoveStarted {
            attacker: slot,
            move_id: MoveId::AirRush1,
            charged: false,
        });
        return Some(ActionState::Attacking {
            move_id: MoveId::AirRush1,
            tick: 1,
            charged: false,
            contact: AttackContact::Whiffed,
        });
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn try_eval_cancel_routes(
    slot: FighterSlot,
    fighter: &mut FighterState,
    move_id: MoveId,
    tick: u16,
    contact: AttackContact,
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<ActionState> {
    let spec = move_spec(move_id);
    for route in spec.cancel_routes {
        if tick < route.start_tick || tick > route.end_tick {
            continue;
        }
        let cond_ok = match route.condition {
            CancelCondition::Always => true,
            CancelCondition::OnHitOrBlock => {
                matches!(
                    contact,
                    AttackContact::HitConfirmed | AttackContact::Blocked
                )
            }
            CancelCondition::OnHit => matches!(contact, AttackContact::HitConfirmed),
        };
        if !cond_ok {
            continue;
        }

        let matched = match route.trigger {
            CancelTrigger::DirButton(dir, btn) => fighter
                .input_buffer
                .consume_press(current_tick, COMBO_BUFFER_WINDOW, btn, Some(dir))
                .is_some(),
            CancelTrigger::AnyButton(btn) => fighter
                .input_buffer
                .consume_press(current_tick, COMBO_BUFFER_WINDOW, btn, None)
                .is_some(),
        };

        if matched {
            if route.chargeable_heavy && input.heavy_down {
                return Some(ActionState::ChargingHeavy {
                    move_id: route.target,
                    charge_ticks: 1,
                });
            }
            events.push(CombatEvent::MoveStarted {
                attacker: slot,
                move_id: route.target,
                charged: false,
            });
            return Some(ActionState::Attacking {
                move_id: route.target,
                tick: 1,
                charged: false,
                contact: AttackContact::Whiffed,
            });
        }
    }
    None
}

fn step_combat_motion_if_attacking(fighter: &mut FighterState, opponent_pos: Vec3) {
    let ActionState::Attacking { move_id, tick, .. } = fighter.action else {
        return;
    };
    let spec = move_spec(move_id);

    // Special 3D homing rush for AirPursuit after LiftStrike.
    if move_id == MoveId::AirPursuit {
        let target_pos = Vec3::new(opponent_pos.x, opponent_pos.y, opponent_pos.z);
        let delta = target_pos - fighter.position;
        let dist = delta.length();
        fighter.facing = resolve_lock_on_xz(fighter.position, opponent_pos, fighter.facing);
        if dist > AIR_PURSUIT_STOP_DISTANCE {
            let step = (spec.step_in_speed * DT_SECONDS).min(dist - AIR_PURSUIT_STOP_DISTANCE);
            let dir = delta / dist;
            fighter.position += dir * step;
            fighter.velocity = dir * (step / DT_SECONDS);
        } else {
            fighter.velocity = Vec3::ZERO;
        }
        return;
    }

    // Bounded micro-homing + step-in ONLY during Startup. Active & Recovery lock facing!
    if spec.is_startup(tick) {
        let desired_fwd = resolve_lock_on_xz(fighter.position, opponent_pos, fighter.facing);
        let max_rad = spec.startup_homing_deg_per_tick.to_radians();
        fighter.facing = rotate_toward_2d(fighter.facing, desired_fwd, max_rad);

        let step = spec.step_in_speed * DT_SECONDS;
        let dist_xz = Vec2::new(
            opponent_pos.x - fighter.position.x,
            opponent_pos.z - fighter.position.z,
        )
        .length();
        if dist_xz > 1.05 {
            let clamped_step = step.min(dist_xz - 1.05);
            fighter.position.x += fighter.facing.x * clamped_step;
            fighter.position.z += fighter.facing.y * clamped_step;
            fighter.velocity = Vec3::new(
                fighter.facing.x * (clamped_step / DT_SECONDS),
                0.0,
                fighter.facing.y * (clamped_step / DT_SECONDS),
            );
        } else {
            fighter.velocity = Vec3::ZERO;
        }
    } else {
        fighter.velocity = Vec3::ZERO;
    }
}

fn rotate_toward_2d(current: Vec2, desired: Vec2, max_angle_rad: f32) -> Vec2 {
    let cur_a = current.y.atan2(current.x);
    let des_a = desired.y.atan2(desired.x);
    let diff = (des_a - cur_a + PI).rem_euclid(TAU) - PI;
    let delta = diff.clamp(-max_angle_rad, max_angle_rad);
    Vec2::from_angle(cur_a + delta).normalize_or(desired)
}

const fn exit_to_locomotion(pos_y: f32) -> ActionState {
    if pos_y > 0.0 {
        ActionState::Locomotion(LocomotionState::Airborne {
            velocity_xz: Vec2::ZERO,
            velocity_y: 0.0,
        })
    } else {
        ActionState::Locomotion(LocomotionState::GroundedFree)
    }
}

fn resolve_combat_collisions(
    p1: &mut FighterState,
    p2: &mut FighterState,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let p1_hits_p2 = check_attack_connects(p1, p2, &cfg.fighter);
    let p2_hits_p1 = check_attack_connects(p2, p1, &cfg.fighter);

    if p1_hits_p2 && p2_hits_p1 {
        mark_attack_contact(p1, AttackContact::HitConfirmed);
        mark_attack_contact(p2, AttackContact::HitConfirmed);
        p1.hitstop_ticks = CLASH_HITSTOP_TICKS;
        p2.hitstop_ticks = CLASH_HITSTOP_TICKS;

        let axis = resolve_lock_on_xz(p1.position, p2.position, p1.facing);
        p1.position.x -= axis.x * CLASH_PUSHBACK_METERS;
        p1.position.z -= axis.y * CLASH_PUSHBACK_METERS;
        p2.position.x += axis.x * CLASH_PUSHBACK_METERS;
        p2.position.z += axis.y * CLASH_PUSHBACK_METERS;
        events.push(CombatEvent::Clashed);
        return;
    }

    if p1_hits_p2 {
        apply_single_attack(FighterSlot::P1, p1, p2, current_tick, cfg, events);
    }
    if p2_hits_p1 {
        apply_single_attack(FighterSlot::P2, p2, p1, current_tick, cfg, events);
    }
}

fn check_attack_connects(
    attacker: &FighterState,
    defender: &FighterState,
    cfg: &FighterPhysicsConfig,
) -> bool {
    let ActionState::Attacking {
        contact: AttackContact::Whiffed,
        ..
    } = attacker.action
    else {
        return false;
    };
    if defender.is_invulnerable() {
        return false;
    }
    let Some(hitbox) = attacker.active_hitbox() else {
        return false;
    };
    sphere_hits_vertical_capsule(
        hitbox.center,
        hitbox.radius,
        defender.position,
        cfg.pushbox_radius,
        cfg.pushbox_height,
    )
}

fn mark_attack_contact(fighter: &mut FighterState, new_contact: AttackContact) {
    if let ActionState::Attacking { contact, .. } = &mut fighter.action {
        *contact = new_contact;
    }
}

fn apply_single_attack(
    attacker_slot: FighterSlot,
    attacker: &mut FighterState,
    defender: &mut FighterState,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let ActionState::Attacking {
        move_id, charged, ..
    } = attacker.action
    else {
        return;
    };
    let defender_slot = attacker_slot.opponent();

    // 1. Just-Frame Z-Counter Vanish check before guard/hit.
    if defender.vanish_cooldown_ticks == 0
        && defender
            .input_buffer
            .consume_press(
                current_tick,
                JUST_FRAME_VANISH_WINDOW,
                ButtonMask::GUARD,
                None,
            )
            .is_some()
    {
        execute_vanish(
            defender_slot,
            defender,
            attacker.position,
            attacker.facing,
            cfg,
            events,
        );
        return;
    }

    let spec = move_spec(move_id);
    let hitstop = if charged {
        spec.charged_hitstop_ticks
    } else {
        spec.hitstop_ticks
    };

    // 2. Front Guard check (charged HeavySmash breaks guard; back attacks bypass guard).
    let is_guarding = matches!(defender.action, ActionState::Guarding { .. });
    let to_attacker = Vec2::new(
        attacker.position.x - defender.position.x,
        attacker.position.z - defender.position.z,
    )
    .normalize_or(defender.facing);
    let is_front = to_attacker.dot(defender.facing) > FRONT_GUARD_DOT_THRESHOLD;
    let breaks_guard = charged && move_id == MoveId::HeavySmash;

    if is_guarding && is_front && !breaks_guard {
        mark_attack_contact(attacker, AttackContact::Blocked);
        defender.action = ActionState::Guarding {
            blockstun_ticks: spec.blockstun_ticks,
        };
        attacker.hitstop_ticks = hitstop;
        defender.hitstop_ticks = hitstop;
        events.push(CombatEvent::AttackBlocked {
            attacker: attacker_slot,
            defender: defender_slot,
            move_id,
        });
        return;
    }

    // 3. Unblocked hit (or guard-break).
    let damage = if charged {
        spec.charged_damage
    } else {
        spec.base_damage
    };
    mark_attack_contact(attacker, AttackContact::HitConfirmed);
    defender.hp = defender.hp.saturating_sub(damage);
    attacker.hitstop_ticks = hitstop;
    defender.hitstop_ticks = hitstop;

    let push_dir = resolve_lock_on_xz(attacker.position, defender.position, attacker.facing);
    defender.action = match spec.reaction {
        HitReaction::LightFlinch {
            stun_ticks,
            pushback_speed,
        } => ActionState::Hitstun {
            kind: HitstunKind::Light,
            ticks_left: stun_ticks,
            velocity: Vec3::new(
                push_dir.x * pushback_speed,
                0.0,
                push_dir.y * pushback_speed,
            ),
        },
        HitReaction::HeavyKnockback {
            stun_ticks,
            speed_xz,
            speed_y,
        } => ActionState::Hitstun {
            kind: HitstunKind::HeavyKnockback,
            ticks_left: stun_ticks,
            velocity: Vec3::new(push_dir.x * speed_xz, speed_y, push_dir.y * speed_xz),
        },
        HitReaction::Launch {
            stun_ticks,
            speed_xz,
            speed_y,
        } => ActionState::Hitstun {
            kind: HitstunKind::Launched,
            ticks_left: stun_ticks,
            velocity: Vec3::new(push_dir.x * speed_xz, speed_y, push_dir.y * speed_xz),
        },
        HitReaction::AirJuggle {
            stun_ticks,
            speed_xz,
            speed_y,
        } => ActionState::Hitstun {
            kind: HitstunKind::Launched,
            ticks_left: stun_ticks,
            velocity: Vec3::new(push_dir.x * speed_xz, speed_y, push_dir.y * speed_xz),
        },
        HitReaction::SweepKnockdown { knockdown_ticks } => ActionState::Knockdown {
            ticks_left: knockdown_ticks,
        },
        HitReaction::MeteorSlam {
            stun_ticks,
            speed_xz,
            speed_y,
        } => ActionState::Hitstun {
            kind: HitstunKind::MeteorSlam,
            ticks_left: stun_ticks,
            velocity: Vec3::new(push_dir.x * speed_xz, speed_y, push_dir.y * speed_xz),
        },
    };

    events.push(CombatEvent::HitLanded {
        attacker: attacker_slot,
        defender: defender_slot,
        move_id,
        damage,
        guard_broken: is_guarding && (breaks_guard || !is_front),
    });
}

fn resolve_pushboxes(p1: &mut FighterState, p2: &mut FighterState, cfg: &FighterPhysicsConfig) {
    let vertically_overlapping = p1.position.y < p2.position.y + cfg.pushbox_height
        && p2.position.y < p1.position.y + cfg.pushbox_height;
    if !vertically_overlapping {
        return;
    }

    let min_sep = cfg.pushbox_radius * 2.0;
    let delta = Vec2::new(p2.position.x - p1.position.x, p2.position.z - p1.position.z);
    let dist = delta.length();

    if dist < min_sep {
        let axis = if dist > 1e-4 {
            delta / dist
        } else {
            p1.facing.normalize_or(Vec2::new(0.0, -1.0))
        };
        let half_overlap = (min_sep - dist) * 0.5;
        p1.position.x -= axis.x * half_overlap;
        p1.position.z -= axis.y * half_overlap;
        p2.position.x += axis.x * half_overlap;
        p2.position.z += axis.y * half_overlap;
    }

    let resolved_dist =
        Vec2::new(p2.position.x - p1.position.x, p2.position.z - p1.position.z).length();
    if resolved_dist <= cfg.homing_dash_stop_distance + 1e-4 {
        if matches!(
            p1.action,
            ActionState::Locomotion(LocomotionState::HomingDash { .. })
        ) {
            p1.velocity = Vec3::ZERO;
            p1.action = ActionState::Locomotion(LocomotionState::DashRecovery {
                ticks_left: cfg.dash_recovery_ticks,
            });
        }
        if matches!(
            p2.action,
            ActionState::Locomotion(LocomotionState::HomingDash { .. })
        ) {
            p2.velocity = Vec3::ZERO;
            p2.action = ActionState::Locomotion(LocomotionState::DashRecovery {
                ticks_left: cfg.dash_recovery_ticks,
            });
        }
    }
}

fn clamp_fighter_to_arena(fighter: &mut FighterState, max_radius: f32) {
    let pos_xz = Vec2::new(fighter.position.x, fighter.position.z);
    let len = pos_xz.length();
    if len <= max_radius {
        return;
    }

    let normal = pos_xz / len;
    let clamped = normal * max_radius;
    fighter.position.x = clamped.x;
    fighter.position.z = clamped.y;

    let outward_speed = fighter.velocity.x * normal.x + fighter.velocity.z * normal.y;
    if outward_speed > 0.0 {
        fighter.velocity.x -= normal.x * outward_speed;
        fighter.velocity.z -= normal.y * outward_speed;
    }

    if let ActionState::Locomotion(LocomotionState::Airborne {
        velocity_xz,
        velocity_y,
    }) = fighter.action
    {
        let air_outward = velocity_xz.dot(normal);
        let adjusted_xz = if air_outward > 0.0 {
            velocity_xz - normal * air_outward
        } else {
            velocity_xz
        };
        fighter.action = ActionState::Locomotion(LocomotionState::Airborne {
            velocity_xz: adjusted_xz,
            velocity_y,
        });
    }
}
