//! Energy-gated teleports behind the attacker.

use glam::{Vec2, Vec3};

use crate::combat::{ActionState, CombatEvent, CombatEvents};
use crate::config::SimConfig;
use crate::economy::VANISH_ENERGY_COST;
use crate::effects::Capability;
use crate::input::{FighterSlot, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, JUST_FRAME_VANISH_WINDOW};
use crate::locomotion::{FighterState, resolve_lock_on_xz};
use crate::moves::{VANISH_COOLDOWN_TICKS, VANISH_DURATION_TICKS};

const VANISH_BEHIND_DISTANCE: f32 = 1.35;

fn can_vanish(defender: &FighterState) -> bool {
    defender.can(Capability::Vanish)
        && !defender.is_knocked_out()
        && defender.vanish_cooldown_ticks == 0
}

pub(super) fn try_stun_cancel_vanish(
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
        && can_vanish(defender)
        && input.guard_down
        && input.dash_just_pressed
    {
        let cost = defender.energy_cost(VANISH_ENERGY_COST);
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

/// Spends energy to vanish behind the attacker when Guard was pressed right before impact.
pub(super) fn try_just_frame_vanish(
    slot: FighterSlot,
    defender: &mut FighterState,
    attacker_pos: Vec3,
    attacker_fwd: Vec2,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) -> bool {
    if !can_vanish(defender) {
        return false;
    }
    let cost = defender.energy_cost(VANISH_ENERGY_COST);
    if defender.energy < cost
        || defender
            .input_buffer
            .consume_press(
                current_tick,
                JUST_FRAME_VANISH_WINDOW,
                ButtonMask::GUARD,
                None,
            )
            .is_none()
    {
        return false;
    }
    defender.energy -= cost;
    execute_vanish(slot, defender, attacker_pos, attacker_fwd, cfg, events);
    true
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
