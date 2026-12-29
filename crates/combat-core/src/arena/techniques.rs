//! Paying for techniques and moving while casting them.

use glam::Vec3;

use crate::combat::{CombatEvent, CombatEvents};
use crate::config::FighterPhysicsConfig;
use crate::input::{FighterSlot, LockOnMoveInput, PlayerInputFrame};
use crate::locomotion::{FighterState, LocomotionState, advance_locomotion_state};
use crate::moves::{MoveId, move_spec};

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

/// Pays the energy cost for `move_id`, returning `true` on success.
pub(super) fn pay_for_technique(
    slot: FighterSlot,
    fighter: &mut FighterState,
    move_id: MoveId,
    events: &mut CombatEvents,
) -> bool {
    let cost = fighter.energy_cost(move_spec(move_id).energy_cost);
    if fighter.energy < cost {
        events.push(CombatEvent::InsufficientEnergy {
            fighter: slot,
            required: cost,
            current: fighter.energy,
        });
        return false;
    }

    fighter.energy -= cost;
    events.push(CombatEvent::TechniqueUsed {
        attacker: slot,
        move_id,
        energy_spent: cost,
    });
    true
}
