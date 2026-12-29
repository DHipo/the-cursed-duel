//! What a fighter does on its own tick: starting, cancelling, and finishing actions.

use glam::{Vec2, Vec3};

use super::movement::step_combat_motion_if_attacking;
use super::projectiles::spawn_projectile;
use super::techniques::{try_pay_for_technique, walk_while_casting};
use crate::DT_SECONDS;
use crate::casting::{CAST_TICKS, CastPower, CastProgress};
use crate::combat::{
    ActionState, AttackContact, CombatEvent, CombatEvents, FlashTiming, HitstunKind,
};
use crate::config::FighterPhysicsConfig;
use crate::input::{FighterSlot, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, COMBO_BUFFER_WINDOW, RelDir};
use crate::locomotion::{
    FighterState, LocomotionState, advance_locomotion_state, resolve_lock_on_xz,
};
use crate::moves::{
    CancelTrigger, HEAVY_FULL_CHARGE_TICKS, HEAVY_MAX_HOLD_TICKS, MoveId, move_spec,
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
            if let Some(move_id) = try_pay_for_technique(slot, fighter, input, current_tick, events)
            {
                fighter.velocity = Vec3::ZERO;
                fighter.action = ActionState::Casting {
                    move_id,
                    tick: 1,
                    progress: CastProgress::default(),
                };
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
                    flash_timing: FlashTiming::Waiting,
                    power: CastPower::Base,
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
            flash_timing,
            power,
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
                let next_flash_timing = if move_id.can_critical_flash()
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
                    flash_timing.after_press(next_tick)
                } else {
                    flash_timing
                };
                fighter.action = ActionState::Attacking {
                    move_id,
                    tick: next_tick,
                    charged,
                    critical_flash,
                    flash_timing: next_flash_timing,
                    power,
                    contact,
                };
                step_combat_motion_if_attacking(fighter, opponent_pos);
                if next_tick == spec.startup_ticks.saturating_add(1)
                    && let Some(kind) = spec.spawns_projectile
                {
                    spawn_projectile(slot, fighter, opponent_pos, kind, power, projectiles);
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
        return Some(ActionState::attack(MoveId::LiftStrike));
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
        return Some(ActionState::attack(MoveId::SweepKick));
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
        return Some(ActionState::attack(MoveId::HeavySmash));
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
        return Some(ActionState::attack(MoveId::Rush1));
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
        return Some(ActionState::attack(MoveId::AirSmashDown));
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
        return Some(ActionState::attack(MoveId::AirRush1));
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

    // Rush strings cancel into techniques on hit/block. The cancel skips the cast, so it keeps
    // combos tight but can never be boosted.
    if input.technique_down
        && move_id.cancels_into_technique()
        && matches!(
            contact,
            AttackContact::HitConfirmed | AttackContact::Blocked
        )
        && tick >= spec.startup_ticks.saturating_add(1)
        && tick <= spec.total_ticks().saturating_sub(3)
        && let Some(tech) = try_pay_for_technique(slot, fighter, input, current_tick, events)
    {
        return Some(ActionState::attack(tech));
    }

    for route in spec.cancel_routes {
        if !route.is_open(tick, contact) {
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
            return Some(ActionState::attack(route.target));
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
