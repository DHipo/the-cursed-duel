//! Melee collisions and what they do to both fighters.

use glam::{Vec2, Vec3};

use super::movement::clamp_fighter_to_arena;
use super::vanish::try_just_frame_vanish;
use crate::combat::{
    ActionState, AttackContact, CombatEvent, CombatEvents, HitstunKind,
    sphere_hits_vertical_capsule,
};
use crate::config::{FighterPhysicsConfig, SimConfig};
use crate::economy::{
    BLOCK_ENERGY_GAIN, CRITICAL_FLASH_DAMAGE, CRITICAL_FLASH_ENERGY_REFUND,
    CRITICAL_FLASH_HITSTOP_TICKS, critical_flash_window, timed_flash_damage,
};
use crate::effects::EffectId;
use crate::input::FighterSlot;
use crate::locomotion::{FighterState, resolve_lock_on_xz};
use crate::moves::{GuardBreak, HitReaction, move_spec};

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
        // The pushback happens after the regular wall clamp of this tick.
        let max_radius = cfg.arena.radius - cfg.fighter.pushbox_radius;
        clamp_fighter_to_arena(FighterSlot::P1, p1, max_radius, events);
        clamp_fighter_to_arena(FighterSlot::P2, p2, max_radius, events);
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

/// Guard only covers hits coming from the front; everything behind the fighter gets through.
pub(super) fn faces_attacker(defender: &FighterState, attacker_pos: Vec3) -> bool {
    let to_attacker = Vec2::new(
        attacker_pos.x - defender.position.x,
        attacker_pos.z - defender.position.z,
    )
    .normalize_or(defender.facing);
    to_attacker.dot(defender.facing) > FRONT_GUARD_DOT_THRESHOLD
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
        tick,
        charged,
        critical_flash: charged_flash,
        flash_timing,
        power,
        ..
    } = attacker.action
    else {
        return;
    };
    let timed_flash = move_id.can_critical_flash()
        && flash_timing.hits_window(tick, critical_flash_window(attacker.flash_stacks));
    let critical_flash = charged_flash || timed_flash;
    let defender_slot = attacker_slot.opponent();

    // 1. Just-Frame Z-Counter Vanish check (energy-gated).
    if try_just_frame_vanish(
        defender_slot,
        defender,
        attacker.position,
        attacker.facing,
        current_tick,
        cfg,
        events,
    ) {
        return;
    }

    let spec = move_spec(move_id);
    let Some(strike) = spec.melee() else {
        return;
    };
    let breaks_guard = match strike.guard_break {
        GuardBreak::Never => false,
        GuardBreak::WhenCharged => charged,
        GuardBreak::Always => true,
    };
    let normal_damage = if charged {
        strike.charged_damage
    } else {
        power.scale_damage(strike.base_damage)
    };
    let base_damage = if charged_flash {
        CRITICAL_FLASH_DAMAGE
    } else if timed_flash {
        timed_flash_damage(normal_damage)
    } else {
        normal_damage
    };
    let damage = defender.incoming_damage(attacker.outgoing_damage(base_damage));

    // 2. Super-armor startup absorption (e.g., Brawler ShockwaveSlam).
    if let ActionState::Attacking {
        move_id: def_move,
        tick: def_tick,
        ..
    } = defender.action
    {
        let def_spec = move_spec(def_move);
        if def_spec.super_armor_startup && def_spec.is_startup(def_tick) && !breaks_guard {
            let armor_damage = damage / 2;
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
        strike.charged_hitstop_ticks
    } else {
        strike.hitstop_ticks
    };

    // 3. Front Guard check (charged HeavySmash / Critical Flash breaks guard; back hits bypass).
    let is_guarding = matches!(defender.action, ActionState::Guarding { .. });
    let is_front = faces_attacker(defender, attacker.position);

    if is_guarding && is_front && !breaks_guard {
        mark_attack_contact(attacker, AttackContact::Blocked);
        defender.action = ActionState::Guarding {
            blockstun_ticks: strike.blockstun_ticks,
        };
        // A blocked hit never flashes, so it keeps the move's ordinary hitstop.
        attacker.hitstop_ticks = strike.hitstop_ticks;
        defender.hitstop_ticks = strike.hitstop_ticks;
        defender.gain_energy(BLOCK_ENERGY_GAIN);
        events.push(CombatEvent::AttackBlocked {
            attacker: attacker_slot,
            defender: defender_slot,
            move_id,
        });
        return;
    }

    // 4. Unblocked hit (or Critical Flash / Guard Break).
    mark_attack_contact(attacker, AttackContact::HitConfirmed);
    defender.hp = defender.hp.saturating_sub(damage);
    attacker.hitstop_ticks = hitstop;
    defender.hitstop_ticks = hitstop;

    attacker.gain_energy(strike.energy_gain_on_hit);

    if critical_flash {
        attacker.apply_effect(EffectId::Zone);
        attacker.flash_stacks = attacker.flash_stacks.saturating_add(1);
        attacker.energy = attacker
            .energy
            .saturating_add(CRITICAL_FLASH_ENERGY_REFUND)
            .min(attacker.stats().max_energy);
    }

    let push_dir = resolve_lock_on_xz(attacker.position, defender.position, attacker.facing);
    defender.action = match strike.reaction {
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
