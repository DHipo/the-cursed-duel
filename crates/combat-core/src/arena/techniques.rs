//! Paying for techniques and moving while casting them.

use glam::Vec3;

use crate::archetype::{TechniqueSlot, effective_energy_cost};
use crate::combat::{CombatEvent, CombatEvents};
use crate::config::FighterPhysicsConfig;
use crate::input::{FighterSlot, LockOnMoveInput, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, COMBO_BUFFER_WINDOW};
use crate::locomotion::{FighterState, LocomotionState, advance_locomotion_state};
use crate::moves::MoveId;

const CASTING_MOVE_SCALE: f32 = 0.6;

/// Casting only slows the fighter down; dashing and jumping stay unavailable.
pub(super) fn walk_while_casting(
    fighter: &mut FighterState,
    opponent_pos: Vec3,
    input: PlayerInputFrame,
    cfg: &FighterPhysicsConfig,
) {
    let walk = PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: input.movement.forward * CASTING_MOVE_SCALE,
            strafe: input.movement.strafe * CASTING_MOVE_SCALE,
        },
        ..PlayerInputFrame::NEUTRAL
    };
    advance_locomotion_state(
        fighter,
        LocomotionState::GroundedFree,
        opponent_pos,
        walk,
        cfg,
    );
}

/// Consumes a buffered `Technique + Light/Heavy` press and its energy cost.
pub(super) fn try_pay_for_technique(
    slot: FighterSlot,
    fighter: &mut FighterState,
    input: PlayerInputFrame,
    current_tick: u32,
    events: &mut CombatEvents,
) -> Option<MoveId> {
    if !input.technique_down {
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
    Some(move_id)
}
