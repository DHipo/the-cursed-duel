//! Melee hit detection and clash handling.

use glam::{Vec2, Vec3};

use super::impact::{ContactOutcome, Delivery, ImpactContact, PerfectUpgrade, resolve_impact};
use super::movement::clamp_fighter_to_arena;
use crate::combat::{
    ActionState, AttackContact, CombatEvent, CombatEvents, sphere_hits_vertical_capsule,
};
use crate::config::{FighterPhysicsConfig, SimConfig};
use crate::economy::perfect_hit_window;
use crate::input::FighterSlot;
use crate::locomotion::{FighterState, resolve_lock_on_xz};
use crate::moves::move_spec;

const CLASH_HITSTOP_TICKS: u16 = 12;
const CLASH_PUSHBACK_METERS: f32 = 0.45;
const FRONT_GUARD_DOT_THRESHOLD: f32 = -0.25;

pub(super) fn resolve_combat_collisions(
    p1: &mut FighterState,
    p2: &mut FighterState,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let p1_strike = check_attack_connects(p1, p2, &cfg.fighter);
    let p2_strike = check_attack_connects(p2, p1, &cfg.fighter);

    if let (Some(p1_idx), Some(p2_idx)) = (p1_strike, p2_strike) {
        record_strike_contact(p1, p1_idx, AttackContact::HitConfirmed);
        record_strike_contact(p2, p2_idx, AttackContact::HitConfirmed);
        p1.hitstop_ticks = CLASH_HITSTOP_TICKS;
        p2.hitstop_ticks = CLASH_HITSTOP_TICKS;

        let axis = resolve_lock_on_xz(p1.position, p2.position, p1.facing);
        p1.position.x -= axis.x * CLASH_PUSHBACK_METERS;
        p1.position.z -= axis.y * CLASH_PUSHBACK_METERS;
        p2.position.x += axis.x * CLASH_PUSHBACK_METERS;
        p2.position.z += axis.y * CLASH_PUSHBACK_METERS;
        // The pushback happens after the regular wall clamp of this tick.
        let max_radius = cfg.arena.radius - cfg.fighter.pushbox_radius;
        clamp_fighter_to_arena(FighterSlot::P1, p1, max_radius, events);
        clamp_fighter_to_arena(FighterSlot::P2, p2, max_radius, events);
        events.push(CombatEvent::Clashed);
        return;
    }

    if let Some(strike_idx) = p1_strike {
        apply_single_attack(
            FighterSlot::P1,
            p1,
            p2,
            strike_idx,
            current_tick,
            cfg,
            events,
        );
    }
    if let Some(strike_idx) = p2_strike {
        apply_single_attack(
            FighterSlot::P2,
            p2,
            p1,
            strike_idx,
            current_tick,
            cfg,
            events,
        );
    }
}

const fn is_strike_spent(strikes_spent: u8, strike_idx: u8) -> bool {
    strike_idx < 8 && (strikes_spent & (1_u8 << strike_idx)) != 0
}

fn check_attack_connects(
    attacker: &FighterState,
    defender: &FighterState,
    cfg: &FighterPhysicsConfig,
) -> Option<u8> {
    let ActionState::Attacking {
        move_id,
        tick,
        strikes_spent,
        ..
    } = attacker.action
    else {
        return None;
    };
    let (strike_idx, _, _) = move_spec(move_id).live_strike(tick)?;
    if is_strike_spent(strikes_spent, strike_idx) || defender.is_invulnerable() {
        return None;
    }
    let hitbox = attacker.active_hitbox()?;
    sphere_hits_vertical_capsule(
        hitbox.center,
        hitbox.radius,
        defender.position,
        cfg.pushbox_radius,
        cfg.pushbox_height,
    )
    .then_some(strike_idx)
}

/// Guard only covers hits coming from the front; everything behind the fighter gets through.
pub(super) fn faces_attacker(defender: &FighterState, attacker_pos: Vec3) -> bool {
    let to_attacker = Vec2::new(
        attacker_pos.x - defender.position.x,
        attacker_pos.z - defender.position.z,
    )
    .normalize_or(defender.facing);
    to_attacker.dot(defender.facing) > FRONT_GUARD_DOT_THRESHOLD
}

const fn contact_rank(contact: AttackContact) -> u8 {
    match contact {
        AttackContact::Whiffed => 0,
        AttackContact::Blocked => 1,
        AttackContact::HitConfirmed => 2,
    }
}

fn record_strike_contact(fighter: &mut FighterState, strike_idx: u8, new_contact: AttackContact) {
    if let ActionState::Attacking {
        contact,
        strikes_spent,
        ..
    } = &mut fighter.action
    {
        if strike_idx < 8 {
            *strikes_spent |= 1_u8 << strike_idx;
        }
        if contact_rank(new_contact) > contact_rank(*contact) {
            *contact = new_contact;
        }
    }
}

fn apply_single_attack(
    attacker_slot: FighterSlot,
    attacker: &mut FighterState,
    defender: &mut FighterState,
    strike_idx: u8,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let ActionState::Attacking {
        move_id,
        tick,
        charged,
        perfect_hit: charged_perfect,
        perfect_timing,
        power,
        ..
    } = attacker.action
    else {
        return;
    };
    let spec = move_spec(move_id);
    let Some((live_idx, _, strike_impact)) = spec.live_strike(tick) else {
        return;
    };
    debug_assert_eq!(live_idx, strike_idx);
    let impact = if charged {
        strike_impact.when_charged.unwrap_or(strike_impact)
    } else {
        strike_impact
    };
    let perfect = if charged_perfect && strike_idx == 0 {
        PerfectUpgrade::Charged
    } else if spec.can_perfect_hit
        && strike_idx == 0
        && perfect_timing.hits_window(tick, perfect_hit_window(attacker.perfect_stacks))
    {
        PerfectUpgrade::Timed
    } else {
        PerfectUpgrade::None
    };

    let outcome = resolve_impact(
        ImpactContact {
            delivery: Delivery::Body,
            attacker_slot,
            move_id: Some(move_id),
            impact,
            power,
            outgoing_damage_percent: attacker.outgoing_damage_percent(),
            prescaled_damage: None,
            perfect,
        },
        attacker,
        defender,
        current_tick,
        cfg,
        events,
    );
    match outcome {
        ContactOutcome::Armored | ContactOutcome::Hit => {
            record_strike_contact(attacker, strike_idx, AttackContact::HitConfirmed);
        }
        ContactOutcome::Blocked => {
            record_strike_contact(attacker, strike_idx, AttackContact::Blocked);
        }
        ContactOutcome::Ignored | ContactOutcome::Vanished => {}
    }
}
