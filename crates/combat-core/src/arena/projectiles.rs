//! Projectile flight, impacts, and the delayed echoes they plant.

use glam::{Vec2, Vec3};

use super::hits::faces_attacker;
use super::movement::rotate_toward_2d;
use super::vanish::try_just_frame_vanish;
use crate::DT_SECONDS;
use crate::casting::CastPower;
use crate::combat::{
    ActionState, CombatEvent, CombatEvents, HitstunKind, sphere_hits_vertical_capsule,
};
use crate::config::SimConfig;
use crate::input::FighterSlot;
use crate::locomotion::{FighterState, resolve_lock_on_xz};
use crate::projectiles::{
    DelayedEcho, ECHO_BLOCKSTUN_TICKS, ECHO_CHIP_DAMAGE, ECHO_DETONATION_DELAY_TICKS,
    MAX_ACTIVE_PROJECTILES, PROJECTILE_SPAWN_FORWARD, Projectile, ProjectileKind, ProjectilePool,
    projectile_spec,
};

const PROJECTILE_SPAWN_HEIGHT: f32 = 1.1;

pub(super) fn spawn_projectile(
    owner: FighterSlot,
    caster: &FighterState,
    opponent_pos: Vec3,
    kind: ProjectileKind,
    power: CastPower,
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
    let spec = projectile_spec(kind);
    pool.spawn(Projectile {
        owner,
        kind,
        position: spawn_pos,
        velocity: dir * spec.speed,
        radius: spec.radius * power.radius_scale(),
        damage: caster.outgoing_damage(power.scale_damage(spec.damage)),
        planted_echo_damage: spec
            .planted_echo_damage
            .map(|echo| caster.outgoing_damage(power.scale_damage(echo))),
        power,
        ticks_left: spec.lifetime_ticks,
    });
}

pub(super) fn step_and_resolve_projectiles(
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
        let spec = projectile_spec(proj.kind);
        let homing_deg = spec.homing_deg_per_tick;
        if homing_deg > 0.0 {
            let cur_xz = Vec2::new(proj.velocity.x, proj.velocity.z);
            let cur_dir = cur_xz.normalize_or(Vec2::new(0.0, -1.0));
            let des_dir = resolve_lock_on_xz(proj.position, target_pos, cur_dir);
            let rotated = rotate_toward_2d(cur_dir, des_dir, homing_deg.to_radians());
            let speed = spec.speed;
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
        let spec = projectile_spec(proj.kind);
        let move_id = spec.move_id;

        // Just-Frame Vanish also works against projectiles.
        if try_just_frame_vanish(
            defender_slot,
            defender,
            attacker_pos,
            attacker_fwd,
            current_tick,
            cfg,
            events,
        ) {
            continue;
        }

        if matches!(defender.action, ActionState::Guarding { .. })
            && faces_attacker(defender, attacker_pos)
        {
            defender.action = ActionState::Guarding {
                blockstun_ticks: spec.blockstun_ticks,
            };
            defender.hitstop_ticks = spec.hitstop_ticks;
            events.push(CombatEvent::AttackBlocked {
                attacker: attacker_slot,
                defender: defender_slot,
                move_id,
            });
            continue;
        }

        let damage = defender.incoming_damage(proj.damage);
        defender.hp = defender.hp.saturating_sub(damage);
        defender.hitstop_ticks = spec.hitstop_ticks;

        if let Some(echo_damage) = proj.planted_echo_damage {
            defender.pending_echo = Some(DelayedEcho {
                attacker: attacker_slot,
                ticks_left: ECHO_DETONATION_DELAY_TICKS,
                damage: echo_damage,
            });
        }
        let away = resolve_lock_on_xz(attacker_pos, defender.position, attacker_fwd);
        let reaction = spec.reaction;
        defender.action = ActionState::Hitstun {
            kind: reaction.kind,
            ticks_left: reaction.stun_ticks,
            velocity: Vec3::new(
                away.x * reaction.speed_away,
                reaction.speed_y,
                away.y * reaction.speed_away,
            ),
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

pub(super) fn tick_pending_echo(
    slot: FighterSlot,
    defender: &mut FighterState,
    attacker: &FighterState,
    events: &mut CombatEvents,
) {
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
        let chip = defender.incoming_damage(attacker.outgoing_damage(ECHO_CHIP_DAMAGE));
        defender.hp = defender.hp.saturating_sub(chip);
        defender.action = ActionState::Guarding {
            blockstun_ticks: ECHO_BLOCKSTUN_TICKS,
        };
        events.push(CombatEvent::DelayedDetonation {
            attacker: echo.attacker,
            defender: slot,
            damage: chip,
            blocked: true,
        });
    } else {
        let damage = defender.incoming_damage(echo.damage);
        defender.hp = defender.hp.saturating_sub(damage);
        defender.hitstop_ticks = 6;
        defender.action = ActionState::Hitstun {
            kind: HitstunKind::Light,
            ticks_left: 20,
            velocity: Vec3::new(0.0, 2.5, 0.0),
        };
        events.push(CombatEvent::DelayedDetonation {
            attacker: echo.attacker,
            defender: slot,
            damage,
            blocked: false,
        });
    }
}
