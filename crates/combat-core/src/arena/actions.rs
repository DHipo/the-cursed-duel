//! What a fighter does on its own tick: starting, cancelling, and finishing actions.

use glam::{Vec2, Vec3};

use super::movement::step_combat_motion_if_attacking;
use super::projectiles::spawn_projectile;
use super::techniques::{pay_for_technique, walk_while_casting};
use crate::DT_SECONDS;
use crate::casting::{CAST_TICKS, CastPower, CastProgress};
use crate::combat::{
    ActionState, AttackContact, CombatEvent, CombatEvents, HitstunKind, PerfectTiming,
};
use crate::config::FighterPhysicsConfig;
use crate::effects::Capability;
use crate::fighters::fighter_spec;
use crate::input::{FighterSlot, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, COMBO_BUFFER_WINDOW};
use crate::locomotion::{
    FighterState, LocomotionState, advance_locomotion_state, resolve_lock_on_xz,
};
use crate::moves::{
    Action, CancelRoute, CancelTarget, CancelTrigger, HEAVY_FULL_CHARGE_TICKS,
    HEAVY_MAX_HOLD_TICKS, MoveId, StarterRoute, TechniqueRoute, move_spec,
};
use crate::projectiles::ProjectilePool;

const GROUND_HITSTUN_FRICTION: f32 = 8.0;
const DEFAULT_KNOCKDOWN_TICKS: u16 = 24;

#[allow(clippy::too_many_arguments)]
pub(super) fn advance_fighter_tick(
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
            let spec = fighter_spec(fighter.archetype);
            if let Some(action) = try_eval_ground_starters(
                slot,
                fighter,
                spec.techniques,
                spec.normals.ground_starters,
                input,
                current_tick,
                events,
            ) {
                fighter.action = action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
                fire_shots_for_current_tick(slot, fighter, opponent_pos, projectiles);
            } else if input.guard_down && fighter.can(Capability::Guard) {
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
        ActionState::Casting {
            move_id,
            tick,
            progress,
        } => {
            let tick = tick.saturating_add(1);
            let next = progress.after_press(fighter.archetype, tick, input.boost_just_pressed);
            if next.power != progress.power {
                events.push(CombatEvent::CastBoosted {
                    caster: slot,
                    power: next.power,
                });
            } else if next.locked && !progress.locked {
                events.push(CombatEvent::BoostMissed { caster: slot });
            }

            if next.power == CastPower::Full || tick > CAST_TICKS {
                fighter.action = ActionState::technique(move_id, next.power);
                step_combat_motion_if_attacking(fighter, opponent_pos);
                fire_shots_for_current_tick(slot, fighter, opponent_pos, projectiles);
            } else {
                walk_while_casting(fighter, opponent_pos, input, cfg);
                fighter.action = ActionState::Casting {
                    move_id,
                    tick,
                    progress: next,
                };
            }
        }
        ActionState::Locomotion(LocomotionState::Airborne {
            velocity_xz,
            velocity_y,
        }) => {
            if let Some(action) = try_eval_starters(
                slot,
                fighter,
                fighter_spec(fighter.archetype).normals.air_starters,
                input,
                current_tick,
                events,
            ) {
                fighter.action = action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
                fire_shots_for_current_tick(slot, fighter, opponent_pos, projectiles);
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
                let perfect_hit = fighter.archetype.is_perfect_hit_charge(charge_ticks);
                let charged = perfect_hit || charge_ticks >= HEAVY_FULL_CHARGE_TICKS;
                fighter.action = ActionState::Attacking {
                    move_id,
                    tick: 1,
                    charged,
                    perfect_hit,
                    perfect_timing: PerfectTiming::Waiting,
                    power: CastPower::Base,
                    contact: AttackContact::Whiffed,
                    strikes_spent: 0,
                };
                events.push(CombatEvent::MoveStarted {
                    attacker: slot,
                    move_id,
                    charged,
                });
                step_combat_motion_if_attacking(fighter, opponent_pos);
                fire_shots_for_current_tick(slot, fighter, opponent_pos, projectiles);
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
            perfect_hit,
            perfect_timing,
            power,
            contact,
            strikes_spent,
        } => {
            let fighter_data = fighter_spec(fighter.archetype);
            if let Some(next_action) = try_eval_cancel_routes(
                slot,
                fighter,
                move_id,
                tick,
                contact,
                fighter_data.techniques,
                fighter_data.cancel_routes(move_id),
                input,
                current_tick,
                events,
            ) {
                fighter.action = next_action;
                step_combat_motion_if_attacking(fighter, opponent_pos);
                fire_shots_for_current_tick(slot, fighter, opponent_pos, projectiles);
                return;
            }

            let spec = move_spec(move_id);
            if tick >= spec.total_ticks() {
                fighter.velocity = Vec3::ZERO;
                fighter.action = exit_to_locomotion(fighter.position.y);
            } else {
                let next_tick = tick.saturating_add(1);
                let next_perfect_timing = if move_id.can_perfect_hit()
                    && contact == AttackContact::Whiffed
                    && (input.light_just_pressed || input.heavy_just_pressed)
                {
                    if input.light_just_pressed {
                        let _ = fighter.input_buffer.consume_press(
                            current_tick,
                            1,
                            ButtonMask::LIGHT,
                            None,
                        );
                    }
                    if input.heavy_just_pressed {
                        let _ = fighter.input_buffer.consume_press(
                            current_tick,
                            1,
                            ButtonMask::HEAVY,
                            None,
                        );
                    }
                    perfect_timing.after_press(next_tick)
                } else {
                    perfect_timing
                };
                fighter.action = ActionState::Attacking {
                    move_id,
                    tick: next_tick,
                    charged,
                    perfect_hit,
                    perfect_timing: next_perfect_timing,
                    power,
                    contact,
                    strikes_spent,
                };
                step_combat_motion_if_attacking(fighter, opponent_pos);
                fire_shots_for_current_tick(slot, fighter, opponent_pos, projectiles);
            }
        }
        ActionState::Guarding { blockstun_ticks } => {
            fighter.velocity = Vec3::ZERO;
            if blockstun_ticks > 1 {
                fighter.action = ActionState::Guarding {
                    blockstun_ticks: blockstun_ticks - 1,
                };
            } else if fighter.can(Capability::Guard) && (blockstun_ticks == 1 || input.guard_down) {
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
        ActionState::KnockedOut => {}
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

enum TechniqueAttempt {
    NoMatch,
    InsufficientEnergy,
    Started(ActionState),
}

fn match_trigger(trigger: CancelTrigger, fighter: &mut FighterState, current_tick: u32) -> bool {
    if trigger.button() == ButtonMask::DASH && !fighter.can(Capability::Dash) {
        return false;
    }
    match trigger {
        CancelTrigger::DirButton(dir, btn) => fighter
            .input_buffer
            .consume_press(current_tick, COMBO_BUFFER_WINDOW, btn, Some(dir))
            .is_some(),
        CancelTrigger::AnyButton(btn) => fighter
            .input_buffer
            .consume_press(current_tick, COMBO_BUFFER_WINDOW, btn, None)
            .is_some(),
    }
}

fn apply_cancel_target(
    slot: FighterSlot,
    target: CancelTarget,
    input: PlayerInputFrame,
    events: &mut CombatEvents,
) -> ActionState {
    match target {
        CancelTarget::Move(move_id) => {
            events.push(CombatEvent::MoveStarted {
                attacker: slot,
                move_id,
                charged: false,
            });
            ActionState::attack(move_id)
        }
        CancelTarget::ChargeableMove(move_id) => {
            if input.heavy_down {
                return ActionState::ChargingHeavy {
                    move_id,
                    charge_ticks: 1,
                };
            }
            events.push(CombatEvent::MoveStarted {
                attacker: slot,
                move_id,
                charged: false,
            });
            ActionState::attack(move_id)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn try_eval_techniques(
    slot: FighterSlot,
    fighter: &mut FighterState,
    techniques: &[TechniqueRoute],
    cast: bool,
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> TechniqueAttempt {
    if !fighter.can(Capability::Techniques) {
        return TechniqueAttempt::NoMatch;
    }
    for directional in [true, false] {
        for route in techniques {
            if route.direction.is_some() != directional {
                continue;
            }
            if fighter
                .input_buffer
                .consume_technique_press(
                    current_tick,
                    COMBO_BUFFER_WINDOW,
                    route.button,
                    route.direction,
                    input.technique_down,
                )
                .is_some()
            {
                return if pay_for_technique(slot, fighter, route.move_id, events) {
                    TechniqueAttempt::Started(if cast {
                        fighter.velocity = Vec3::ZERO;
                        ActionState::Casting {
                            move_id: route.move_id,
                            tick: 1,
                            progress: CastProgress::default(),
                        }
                    } else {
                        ActionState::attack(route.move_id)
                    })
                } else {
                    TechniqueAttempt::InsufficientEnergy
                };
            }
        }
    }
    TechniqueAttempt::NoMatch
}

#[allow(clippy::too_many_arguments)]
pub(super) fn try_eval_ground_starters(
    slot: FighterSlot,
    fighter: &mut FighterState,
    techniques: &[TechniqueRoute],
    starters: &[StarterRoute],
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<ActionState> {
    match try_eval_techniques(slot, fighter, techniques, true, input, current_tick, events) {
        TechniqueAttempt::Started(action) => Some(action),
        TechniqueAttempt::InsufficientEnergy => None,
        TechniqueAttempt::NoMatch => {
            try_eval_starters(slot, fighter, starters, input, current_tick, events)
        }
    }
}

fn try_eval_starters(
    slot: FighterSlot,
    fighter: &mut FighterState,
    starters: &[StarterRoute],
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<ActionState> {
    for tier in [1_u8, 0] {
        for route in starters {
            if route.trigger.specificity() != tier {
                continue;
            }
            if match_trigger(route.trigger, fighter, current_tick) {
                return Some(apply_cancel_target(slot, route.target, input, events));
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(super) fn try_eval_cancel_routes(
    slot: FighterSlot,
    fighter: &mut FighterState,
    move_id: MoveId,
    tick: u16,
    contact: AttackContact,
    techniques: &[TechniqueRoute],
    routes: &[CancelRoute],
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<ActionState> {
    if move_spec(move_id)
        .technique_window
        .is_some_and(|w| w.is_open(tick, contact))
    {
        match try_eval_techniques(
            slot,
            fighter,
            techniques,
            false,
            input,
            current_tick,
            events,
        ) {
            TechniqueAttempt::Started(action) => return Some(action),
            TechniqueAttempt::InsufficientEnergy => return None,
            TechniqueAttempt::NoMatch => {}
        }
    }
    for tier in [1_u8, 0] {
        for route in routes {
            if route.trigger.specificity() != tier || !route.is_open(tick, contact) {
                continue;
            }
            if match_trigger(route.trigger, fighter, current_tick) {
                return Some(apply_cancel_target(slot, route.target, input, events));
            }
        }
    }
    None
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

fn fire_shots_for_current_tick(
    slot: FighterSlot,
    fighter: &FighterState,
    opponent_pos: Vec3,
    projectiles: &mut ProjectilePool,
) {
    let ActionState::Attacking {
        move_id,
        tick,
        power,
        ..
    } = fighter.action
    else {
        return;
    };
    for timed in move_spec(move_id).actions {
        if timed.tick == tick
            && let Action::Shoot(proj_spec) = timed.action
        {
            spawn_projectile(
                slot,
                move_id,
                fighter,
                opponent_pos,
                proj_spec,
                power,
                projectiles,
            );
        }
    }
}
