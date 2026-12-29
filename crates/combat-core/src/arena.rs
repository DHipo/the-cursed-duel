use core::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::archetype::{
    AWAKENED_DURATION_TICKS, CRITICAL_FLASH_DAMAGE, CRITICAL_FLASH_ENERGY_REFUND,
    CRITICAL_FLASH_HITSTOP_TICKS, ENERGY_CHARGE_PER_TICK, FighterArchetype, MAX_ENERGY,
    TechniqueSlot, VANISH_ENERGY_COST, WALL_SLAM_BONUS_DAMAGE, WALL_SLAM_SPEED_THRESHOLD,
    effective_energy_cost, scale_energy_gain,
};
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
use crate::projectiles::{
    DelayedEcho, ECHO_BLOCKSTUN_TICKS, ECHO_CHIP_DAMAGE, ECHO_DAMAGE, ECHO_DETONATION_DELAY_TICKS,
    MAX_ACTIVE_PROJECTILES, Projectile, ProjectileKind, ProjectilePool,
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
const PROJECTILE_SPAWN_HEIGHT: f32 = 1.1;
const PROJECTILE_SPAWN_FORWARD: f32 = 1.1;

/// Deterministic Stage 1.3 arena simulation holding both asymmetric fighters, projectiles,
/// camera, and Frame Meter.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaSimulation {
    tick: Tick,
    config: SimConfig,
    p1_archetype: FighterArchetype,
    p2_archetype: FighterArchetype,
    p1: FighterState,
    p2: FighterState,
    projectiles: ProjectilePool,
    camera: CameraPose,
    frame_meter: FrameMeter,
}

impl ArenaSimulation {
    /// Creates a new validated arena simulation at tick 0 (`VesselBrawler` vs `ArcaneZoner`).
    pub fn new(config: SimConfig) -> Result<Self, ConfigError> {
        Self::with_archetypes(
            config,
            FighterArchetype::VesselBrawler,
            FighterArchetype::ArcaneZoner,
        )
    }

    /// Creates a validated arena simulation with explicit P1 and P2 archetypes.
    pub fn with_archetypes(
        config: SimConfig,
        p1_archetype: FighterArchetype,
        p2_archetype: FighterArchetype,
    ) -> Result<Self, ConfigError> {
        config.validate()?;
        let (p1, p2) = initial_fighters(p1_archetype, p2_archetype);
        let camera = CameraPose::initial(&p1, &p2, &config);
        Ok(Self {
            tick: Tick::default(),
            config,
            p1_archetype,
            p2_archetype,
            p1,
            p2,
            projectiles: ProjectilePool::new(),
            camera,
            frame_meter: FrameMeter::new(),
        })
    }

    /// Creates a standard 1v1 duel simulation using validated default tuning parameters.
    #[must_use]
    pub fn default_duel() -> Self {
        let config = SimConfig::default_duel();
        let p1_arch = FighterArchetype::VesselBrawler;
        let p2_arch = FighterArchetype::ArcaneZoner;
        let (p1, p2) = initial_fighters(p1_arch, p2_arch);
        let camera = CameraPose::initial(&p1, &p2, &config);
        Self {
            tick: Tick::default(),
            config,
            p1_archetype: p1_arch,
            p2_archetype: p2_arch,
            p1,
            p2,
            projectiles: ProjectilePool::new(),
            camera,
            frame_meter: FrameMeter::new(),
        }
    }

    /// Changes matchup archetypes and cleanly resets the duel.
    pub fn set_archetypes(&mut self, p1_arch: FighterArchetype, p2_arch: FighterArchetype) {
        self.p1_archetype = p1_arch;
        self.p2_archetype = p2_arch;
        self.reset();
    }

    /// Resets positions, HP, energy, projectiles, echoes, buffers, Frame Meter, and tick counter.
    pub fn reset(&mut self) {
        let (p1, p2) = initial_fighters(self.p1_archetype, self.p2_archetype);
        self.p1 = p1;
        self.p2 = p2;
        self.projectiles.clear();
        self.camera = CameraPose::initial(&self.p1, &self.p2, &self.config);
        self.frame_meter.reset();
        self.tick = Tick::default();
    }

    /// Advances the arena by one fixed 60 Hz tick without port priority.
    pub fn step(&mut self, inputs: DualInputFrame) -> CombatEvents {
        let mut events = CombatEvents::default();
        let current_tick = self.tick.0;

        // Phase 1: Input ingestion (always runs even during hitstop so combos are never dropped).
        self.p1.input_buffer.push(current_tick, inputs.p1);
        self.p2.input_buffer.push(current_tick, inputs.p2);

        let p1_prev_pos = self.p1.position;
        let p2_prev_pos = self.p2.position;
        let p1_prev_fwd = self.p1.facing;
        let p2_prev_fwd = self.p2.facing;

        // Defensive Guard-Cancel / Hitstun Vanish (energy-gated).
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

        // Phase 2: Cooldowns, Awakened Zone timer, delayed echoes & hitstop gate.
        self.p1.vanish_cooldown_ticks = self.p1.vanish_cooldown_ticks.saturating_sub(1);
        self.p2.vanish_cooldown_ticks = self.p2.vanish_cooldown_ticks.saturating_sub(1);

        let p1_frozen = if self.p1.hitstop_ticks > 0 {
            self.p1.hitstop_ticks -= 1;
            self.p1.input_buffer.freeze_age_for_hitstop();
            true
        } else {
            self.p1.awakened_ticks = self.p1.awakened_ticks.saturating_sub(1);
            false
        };
        let p2_frozen = if self.p2.hitstop_ticks > 0 {
            self.p2.hitstop_ticks -= 1;
            self.p2.input_buffer.freeze_age_for_hitstop();
            true
        } else {
            self.p2.awakened_ticks = self.p2.awakened_ticks.saturating_sub(1);
            false
        };

        if !p1_frozen {
            tick_pending_echo(FighterSlot::P1, &mut self.p1, &mut events);
        }
        if !p2_frozen {
            tick_pending_echo(FighterSlot::P2, &mut self.p2, &mut events);
        }

        // Phase 3 & 4: Action transitions, BT3 techniques, cancel DAG, kinematics & homing.
        if !p1_frozen {
            advance_fighter_tick(
                FighterSlot::P1,
                &mut self.p1,
                p2_prev_pos,
                inputs.p1,
                current_tick,
                &self.config.fighter,
                &mut self.projectiles,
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
                &mut self.projectiles,
                &mut events,
            );
        }

        if !matches!(self.p1.action, ActionState::Vanish { .. })
            && !matches!(self.p2.action, ActionState::Vanish { .. })
        {
            resolve_pushboxes(&mut self.p1, &mut self.p2, &self.config.fighter);
        }

        let max_fighter_radius = self.config.arena.radius - self.config.fighter.pushbox_radius;
        clamp_fighter_to_arena(
            FighterSlot::P1,
            &mut self.p1,
            max_fighter_radius,
            &mut events,
        );
        clamp_fighter_to_arena(
            FighterSlot::P2,
            &mut self.p2,
            max_fighter_radius,
            &mut events,
        );

        let p1_post = self.p1.position;
        let p2_post = self.p2.position;
        if should_auto_lock_facing(self.p1.action) {
            self.p1.facing = resolve_lock_on_xz(p1_post, p2_post, self.p1.facing);
        }
        if should_auto_lock_facing(self.p2.action) {
            self.p2.facing = resolve_lock_on_xz(p2_post, p1_post, self.p2.facing);
        }

        // Phase 5: Simultaneous melee & projectile collisions.
        resolve_combat_collisions(
            &mut self.p1,
            &mut self.p2,
            current_tick,
            &self.config,
            &mut events,
        );
        step_and_resolve_projectiles(
            &mut self.projectiles,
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
                CombatEvent::HitLanded { .. }
                    | CombatEvent::CriticalFlash { .. }
                    | CombatEvent::AttackBlocked { .. }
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
    pub const fn projectiles(&self) -> &ProjectilePool {
        &self.projectiles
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

fn initial_fighters(
    p1_arch: FighterArchetype,
    p2_arch: FighterArchetype,
) -> (FighterState, FighterState) {
    let p1 = FighterState::with_archetype(
        p1_arch,
        Vec3::new(0.0, 0.0, SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, -1.0),
    );
    let p2 = FighterState::with_archetype(
        p2_arch,
        Vec3::new(0.0, 0.0, -SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, 1.0),
    );
    (p1, p2)
}

const fn should_auto_lock_facing(action: ActionState) -> bool {
    matches!(
        action,
        ActionState::Locomotion(_)
            | ActionState::ChargingEnergy { .. }
            | ActionState::ChargingHeavy { .. }
            | ActionState::Vanish { .. }
    )
}

fn tick_pending_echo(slot: FighterSlot, defender: &mut FighterState, events: &mut CombatEvents) {
    let Some(mut echo) = defender.pending_echo else {
        return;
    };
    if echo.ticks_left > 1 {
        echo.ticks_left -= 1;
        defender.pending_echo = Some(echo);
        return;
    }

    defender.pending_echo = None;
    if defender.is_invulnerable() {
        return;
    }

    if matches!(defender.action, ActionState::Guarding { .. }) {
        defender.hp = defender.hp.saturating_sub(ECHO_CHIP_DAMAGE);
        defender.action = ActionState::Guarding {
            blockstun_ticks: ECHO_BLOCKSTUN_TICKS,
        };
        events.push(CombatEvent::DelayedDetonation {
            attacker: echo.attacker,
            defender: slot,
            damage: ECHO_CHIP_DAMAGE,
            blocked: true,
        });
    } else {
        defender.hp = defender.hp.saturating_sub(echo.damage);
        defender.hitstop_ticks = 6;
        defender.action = ActionState::Hitstun {
            kind: HitstunKind::Light,
            ticks_left: 20,
            velocity: Vec3::new(0.0, 2.5, 0.0),
        };
        events.push(CombatEvent::DelayedDetonation {
            attacker: echo.attacker,
            defender: slot,
            damage: echo.damage,
            blocked: false,
        });
    }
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
    let cost = effective_energy_cost(VANISH_ENERGY_COST, defender.awakened_ticks > 0);
    if in_stun_cancelable_state
        && input.guard_down
        && input.dash_just_pressed
        && defender.vanish_cooldown_ticks == 0
    {
        if defender.energy >= cost {
            defender.energy -= cost;
            execute_vanish(slot, defender, attacker_pos, attacker_fwd, cfg, events);
        } else {
            events.push(CombatEvent::InsufficientEnergy {
                fighter: slot,
                required: cost,
                current: defender.energy,
            });
        }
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

#[allow(clippy::too_many_arguments)]
fn advance_fighter_tick(
    slot: FighterSlot,
    fighter: &mut FighterState,
    opponent_pos: Vec3,
    input: PlayerInputFrame,
    current_tick: u32,
    cfg: &FighterPhysicsConfig,
    projectiles: &mut ProjectilePool,
    events: &mut CombatEvents,
) {
    match fighter.action {
        ActionState::Locomotion(LocomotionState::GroundedFree) => {
            if let Some(action) =
                try_trigger_bt3_technique(slot, fighter, input, current_tick, events)
            {
                fighter.action = action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
            } else if input.charge_down && !input.guard_down {
                let gain = scale_energy_gain(ENERGY_CHARGE_PER_TICK, fighter.awakened_ticks > 0);
                fighter.energy = fighter.energy.saturating_add(gain).min(MAX_ENERGY);
                fighter.velocity = Vec3::ZERO;
                fighter.action = ActionState::ChargingEnergy { ticks_held: 1 };
            } else if let Some(action) =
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
        ActionState::ChargingEnergy { ticks_held } => {
            if let Some(action) =
                try_trigger_bt3_technique(slot, fighter, input, current_tick, events)
            {
                fighter.action = action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
            } else if input.guard_down {
                fighter.velocity = Vec3::ZERO;
                fighter.facing = resolve_lock_on_xz(fighter.position, opponent_pos, fighter.facing);
                fighter.action = ActionState::Guarding { blockstun_ticks: 0 };
            } else if input.dash_just_pressed {
                advance_locomotion_state(
                    fighter,
                    LocomotionState::GroundedFree,
                    opponent_pos,
                    input,
                    cfg,
                );
            } else if !input.charge_down {
                fighter.velocity = Vec3::ZERO;
                fighter.action = ActionState::Locomotion(LocomotionState::GroundedFree);
            } else {
                let gain = scale_energy_gain(ENERGY_CHARGE_PER_TICK, fighter.awakened_ticks > 0);
                fighter.energy = fighter.energy.saturating_add(gain).min(MAX_ENERGY);
                fighter.velocity = Vec3::ZERO;
                fighter.action = ActionState::ChargingEnergy {
                    ticks_held: ticks_held.saturating_add(1),
                };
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
                let critical_flash = fighter.archetype.is_critical_flash_charge(charge_ticks);
                let charged = critical_flash || charge_ticks >= HEAVY_FULL_CHARGE_TICKS;
                fighter.action = ActionState::Attacking {
                    move_id,
                    tick: 1,
                    charged,
                    critical_flash,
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
            critical_flash,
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
                let next_tick = tick.saturating_add(1);
                fighter.action = ActionState::Attacking {
                    move_id,
                    tick: next_tick,
                    charged,
                    critical_flash,
                    contact,
                };
                step_combat_motion_if_attacking(fighter, opponent_pos);
                if next_tick == spec.startup_ticks.saturating_add(1)
                    && let Some(kind) = spec.spawns_projectile
                {
                    spawn_projectile(slot, fighter, opponent_pos, kind, projectiles);
                }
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
                    HitstunKind::Launched
                        | HitstunKind::HeavyKnockback
                        | HitstunKind::MeteorSlam
                        | HitstunKind::WallSlammed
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
                    || (matches!(
                        kind,
                        HitstunKind::Launched
                            | HitstunKind::HeavyKnockback
                            | HitstunKind::WallSlammed
                    ) && ticks_left <= 1)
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

fn try_trigger_bt3_technique(
    slot: FighterSlot,
    fighter: &mut FighterState,
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<ActionState> {
    if !input.charge_down {
        return None;
    }

    let tech_slot = if fighter
        .input_buffer
        .consume_press(current_tick, COMBO_BUFFER_WINDOW, ButtonMask::HEAVY, None)
        .is_some()
    {
        TechniqueSlot::Secondary
    } else if fighter
        .input_buffer
        .consume_press(current_tick, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None)
        .is_some()
    {
        TechniqueSlot::Primary
    } else {
        return None;
    };

    let (move_id, base_cost) = fighter.archetype.technique_move(tech_slot);
    let cost = effective_energy_cost(base_cost, fighter.awakened_ticks > 0);
    if fighter.energy < cost {
        events.push(CombatEvent::InsufficientEnergy {
            fighter: slot,
            required: cost,
            current: fighter.energy,
        });
        return None;
    }

    fighter.energy -= cost;
    events.push(CombatEvent::TechniqueUsed {
        attacker: slot,
        move_id,
        energy_spent: cost,
    });
    Some(ActionState::Attacking {
        move_id,
        tick: 1,
        charged: false,
        critical_flash: false,
        contact: AttackContact::Whiffed,
    })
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
            critical_flash: false,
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
            critical_flash: false,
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
            critical_flash: false,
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
            critical_flash: false,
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
            critical_flash: false,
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
            critical_flash: false,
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

    // Allow cancelling Rush strings directly into BT3 Charge + Light/Heavy techniques on hit/block.
    if input.charge_down
        && matches!(move_id, MoveId::Rush1 | MoveId::Rush2 | MoveId::Rush3)
        && matches!(
            contact,
            AttackContact::HitConfirmed | AttackContact::Blocked
        )
        && tick >= spec.startup_ticks.saturating_add(1)
        && tick <= spec.total_ticks().saturating_sub(3)
        && let Some(tech) = try_trigger_bt3_technique(slot, fighter, input, current_tick, events)
    {
        return Some(tech);
    }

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
                critical_flash: false,
                contact: AttackContact::Whiffed,
            });
        }
    }
    None
}

fn spawn_projectile(
    owner: FighterSlot,
    caster: &FighterState,
    opponent_pos: Vec3,
    kind: ProjectileKind,
    pool: &mut ProjectilePool,
) {
    let fwd = resolve_lock_on_xz(caster.position, opponent_pos, caster.facing);
    let spawn_pos = Vec3::new(
        caster.position.x + fwd.x * PROJECTILE_SPAWN_FORWARD,
        caster.position.y + PROJECTILE_SPAWN_HEIGHT,
        caster.position.z + fwd.y * PROJECTILE_SPAWN_FORWARD,
    );
    let target_chest = Vec3::new(
        opponent_pos.x,
        opponent_pos.y + PROJECTILE_SPAWN_HEIGHT,
        opponent_pos.z,
    );
    let dir = (target_chest - spawn_pos).normalize_or(Vec3::new(fwd.x, 0.0, fwd.y));
    pool.spawn(Projectile {
        owner,
        kind,
        position: spawn_pos,
        velocity: dir * kind.speed(),
        radius: kind.radius(),
        ticks_left: kind.lifetime_ticks(),
    });
}

fn step_and_resolve_projectiles(
    pool: &mut ProjectilePool,
    p1: &mut FighterState,
    p2: &mut FighterState,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let slots = pool.slots_mut();
    for slot in slots.iter_mut() {
        let Some(mut proj) = *slot else {
            continue;
        };
        if proj.ticks_left <= 1 {
            *slot = None;
            continue;
        }
        proj.ticks_left -= 1;

        let target_pos = match proj.owner {
            FighterSlot::P1 => p2.position,
            FighterSlot::P2 => p1.position,
        };
        let homing_deg = proj.kind.homing_deg_per_tick();
        if homing_deg > 0.0 {
            let cur_xz = Vec2::new(proj.velocity.x, proj.velocity.z);
            let cur_dir = cur_xz.normalize_or(Vec2::new(0.0, -1.0));
            let des_dir = resolve_lock_on_xz(proj.position, target_pos, cur_dir);
            let rotated = rotate_toward_2d(cur_dir, des_dir, homing_deg.to_radians());
            let speed = proj.kind.speed();
            proj.velocity.x = rotated.x * speed;
            proj.velocity.z = rotated.y * speed;
        }

        proj.position += proj.velocity * DT_SECONDS;
        if proj.position.x * proj.position.x + proj.position.z * proj.position.z
            > (cfg.arena.radius + 2.0) * (cfg.arena.radius + 2.0)
        {
            *slot = None;
        } else {
            *slot = Some(proj);
        }
    }

    // Mid-air opposing projectile clash annihilation.
    for i in 0..MAX_ACTIVE_PROJECTILES {
        for j in (i + 1)..MAX_ACTIVE_PROJECTILES {
            let (Some(a), Some(b)) = (slots[i], slots[j]) else {
                continue;
            };
            if a.owner == b.owner {
                continue;
            }
            let r_sum = a.radius + b.radius;
            if a.position.distance_squared(b.position) <= r_sum * r_sum {
                slots[i] = None;
                slots[j] = None;
                events.push(CombatEvent::Clashed);
            }
        }
    }

    // Projectile vs defender capsule resolution.
    for slot in slots.iter_mut() {
        let Some(proj) = *slot else {
            continue;
        };
        let (attacker_slot, defender_slot, attacker_pos, attacker_fwd, defender) = match proj.owner
        {
            FighterSlot::P1 => (
                FighterSlot::P1,
                FighterSlot::P2,
                p1.position,
                p1.facing,
                &mut *p2,
            ),
            FighterSlot::P2 => (
                FighterSlot::P2,
                FighterSlot::P1,
                p2.position,
                p2.facing,
                &mut *p1,
            ),
        };
        if defender.is_invulnerable() {
            continue;
        }
        if !sphere_hits_vertical_capsule(
            proj.position,
            proj.radius,
            defender.position,
            cfg.fighter.pushbox_radius,
            cfg.fighter.pushbox_height,
        ) {
            continue;
        }

        *slot = None;
        let move_id = match proj.kind {
            ProjectileKind::GravityPull => MoveId::GravityPullOrb,
            ProjectileKind::Repulsor => MoveId::RepulsorBlast,
        };

        // Allow Just-Frame Vanish against projectiles too!
        let vanish_cost = effective_energy_cost(VANISH_ENERGY_COST, defender.awakened_ticks > 0);
        if defender.vanish_cooldown_ticks == 0
            && defender.energy >= vanish_cost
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
            defender.energy -= vanish_cost;
            execute_vanish(
                defender_slot,
                defender,
                attacker_pos,
                attacker_fwd,
                cfg,
                events,
            );
            continue;
        }

        let is_guarding = matches!(defender.action, ActionState::Guarding { .. });
        let to_attacker = Vec2::new(
            attacker_pos.x - defender.position.x,
            attacker_pos.z - defender.position.z,
        )
        .normalize_or(defender.facing);
        if is_guarding && to_attacker.dot(defender.facing) > FRONT_GUARD_DOT_THRESHOLD {
            defender.action = ActionState::Guarding {
                blockstun_ticks: proj.kind.blockstun_ticks(),
            };
            defender.hitstop_ticks = proj.kind.hitstop_ticks();
            events.push(CombatEvent::AttackBlocked {
                attacker: attacker_slot,
                defender: defender_slot,
                move_id,
            });
            continue;
        }

        let damage = proj.kind.damage();
        defender.hp = defender.hp.saturating_sub(damage);
        defender.hitstop_ticks = proj.kind.hitstop_ticks();

        defender.action = match proj.kind {
            ProjectileKind::GravityPull => {
                let toward_owner =
                    resolve_lock_on_xz(defender.position, attacker_pos, -attacker_fwd);
                ActionState::Hitstun {
                    kind: HitstunKind::Pulled,
                    ticks_left: 24,
                    velocity: Vec3::new(toward_owner.x * 13.5, 2.5, toward_owner.y * 13.5),
                }
            }
            ProjectileKind::Repulsor => {
                let away_from_owner =
                    resolve_lock_on_xz(attacker_pos, defender.position, attacker_fwd);
                ActionState::Hitstun {
                    kind: HitstunKind::HeavyKnockback,
                    ticks_left: 34,
                    velocity: Vec3::new(away_from_owner.x * 18.5, 4.0, away_from_owner.y * 18.5),
                }
            }
        };

        events.push(CombatEvent::HitLanded {
            attacker: attacker_slot,
            defender: defender_slot,
            move_id,
            damage,
            guard_broken: false,
        });
    }
}

fn step_combat_motion_if_attacking(fighter: &mut FighterState, opponent_pos: Vec3) {
    let ActionState::Attacking { move_id, tick, .. } = fighter.action else {
        return;
    };
    let spec = move_spec(move_id);

    if move_id == MoveId::AirPursuit {
        let delta = opponent_pos - fighter.position;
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
        if step > 0.0 && dist_xz > 1.05 {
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
        move_id,
        charged,
        critical_flash,
        ..
    } = attacker.action
    else {
        return;
    };
    let defender_slot = attacker_slot.opponent();

    // 1. Just-Frame Z-Counter Vanish check (energy-gated).
    let vanish_cost = effective_energy_cost(VANISH_ENERGY_COST, defender.awakened_ticks > 0);
    if defender.vanish_cooldown_ticks == 0
        && defender.energy >= vanish_cost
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
        defender.energy -= vanish_cost;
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
    let breaks_guard = charged && move_id == MoveId::HeavySmash;

    // 2. Super-armor startup absorption (e.g., Brawler ShockwaveSlam).
    if let ActionState::Attacking {
        move_id: def_move,
        tick: def_tick,
        ..
    } = defender.action
    {
        let def_spec = move_spec(def_move);
        if def_spec.super_armor_startup && def_spec.is_startup(def_tick) && !breaks_guard {
            let armor_damage = (if critical_flash {
                CRITICAL_FLASH_DAMAGE
            } else if charged {
                spec.charged_damage
            } else {
                spec.base_damage
            }) / 2;
            mark_attack_contact(attacker, AttackContact::HitConfirmed);
            defender.hp = defender.hp.saturating_sub(armor_damage);
            attacker.hitstop_ticks = 4;
            events.push(CombatEvent::HitLanded {
                attacker: attacker_slot,
                defender: defender_slot,
                move_id,
                damage: armor_damage,
                guard_broken: false,
            });
            return;
        }
    }

    let hitstop = if critical_flash {
        CRITICAL_FLASH_HITSTOP_TICKS
    } else if charged {
        spec.charged_hitstop_ticks
    } else {
        spec.hitstop_ticks
    };

    // 3. Front Guard check (charged HeavySmash / Critical Flash breaks guard; back hits bypass).
    let is_guarding = matches!(defender.action, ActionState::Guarding { .. });
    let to_attacker = Vec2::new(
        attacker.position.x - defender.position.x,
        attacker.position.z - defender.position.z,
    )
    .normalize_or(defender.facing);
    let is_front = to_attacker.dot(defender.facing) > FRONT_GUARD_DOT_THRESHOLD;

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

    // 4. Unblocked hit (or Critical Flash / Guard Break).
    let damage = if critical_flash {
        CRITICAL_FLASH_DAMAGE
    } else if charged {
        spec.charged_damage
    } else {
        spec.base_damage
    };
    mark_attack_contact(attacker, AttackContact::HitConfirmed);
    defender.hp = defender.hp.saturating_sub(damage);
    attacker.hitstop_ticks = hitstop;
    defender.hitstop_ticks = hitstop;

    let energy_gain = scale_energy_gain(spec.energy_gain_on_hit, attacker.awakened_ticks > 0);
    attacker.energy = attacker.energy.saturating_add(energy_gain).min(MAX_ENERGY);

    if spec.plants_echo {
        defender.pending_echo = Some(DelayedEcho {
            attacker: attacker_slot,
            ticks_left: ECHO_DETONATION_DELAY_TICKS,
            damage: ECHO_DAMAGE,
        });
    }

    if critical_flash {
        attacker.awakened_ticks = AWAKENED_DURATION_TICKS;
        attacker.energy = attacker
            .energy
            .saturating_add(CRITICAL_FLASH_ENERGY_REFUND)
            .min(MAX_ENERGY);
    }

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
        }
        | HitReaction::AirJuggle {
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

    if critical_flash {
        events.push(CombatEvent::CriticalFlash {
            attacker: attacker_slot,
            defender: defender_slot,
            damage,
        });
    } else {
        events.push(CombatEvent::HitLanded {
            attacker: attacker_slot,
            defender: defender_slot,
            move_id,
            damage,
            guard_broken: is_guarding && (breaks_guard || !is_front),
        });
    }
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

fn clamp_fighter_to_arena(
    slot: FighterSlot,
    fighter: &mut FighterState,
    max_radius: f32,
    events: &mut CombatEvents,
) {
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
    if outward_speed >= WALL_SLAM_SPEED_THRESHOLD
        && let ActionState::Hitstun {
            kind: HitstunKind::HeavyKnockback,
            ticks_left,
            ..
        } = fighter.action
    {
        fighter.hp = fighter.hp.saturating_sub(WALL_SLAM_BONUS_DAMAGE);
        let bounce = Vec3::new(-normal.x * 2.5, 3.0, -normal.y * 2.5);
        fighter.velocity = bounce;
        fighter.action = ActionState::Hitstun {
            kind: HitstunKind::WallSlammed,
            ticks_left: ticks_left.max(18),
            velocity: bounce,
        };
        events.push(CombatEvent::WallSlam {
            victim: slot,
            damage: WALL_SLAM_BONUS_DAMAGE,
        });
        return;
    }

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
