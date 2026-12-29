//! Projectile spawning, flight, clashes, and hit detection.

use glam::{Vec2, Vec3};

use super::impact::{Delivery, ImpactContact, PerfectUpgrade, resolve_impact};
use super::movement::rotate_toward_2d;
use crate::DT_SECONDS;
use crate::casting::CastPower;
use crate::combat::{CombatEvent, CombatEvents, sphere_hits_vertical_capsule};
use crate::config::SimConfig;
use crate::effects::apply_percent;
use crate::input::FighterSlot;
use crate::locomotion::{FighterState, resolve_lock_on_xz};
use crate::moves::MoveId;
use crate::projectiles::{
    MAX_ACTIVE_PROJECTILES, PROJECTILE_SPAWN_FORWARD, Projectile, ProjectilePool, ProjectileSpec,
};

const PROJECTILE_SPAWN_HEIGHT: f32 = 1.1;

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_projectile(
    owner: FighterSlot,
    source: MoveId,
    caster: &FighterState,
    opponent_pos: Vec3,
    spec: &'static ProjectileSpec,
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
    let outgoing_damage_percent = caster.outgoing_damage_percent();
    pool.spawn(Projectile {
        owner,
        source,
        spec,
        position: spawn_pos,
        velocity: dir * spec.speed,
        radius: spec.radius * power.radius_scale(),
        damage: apply_percent(
            power.scale_damage(spec.on_hit.damage),
            outgoing_damage_percent,
        ),
        outgoing_damage_percent,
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
        let spec = proj.spec;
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

    // Projectile vs defender capsule detection.
    for slot in slots.iter_mut() {
        let Some(proj) = *slot else {
            continue;
        };
        let (attacker_slot, attacker, defender) = match proj.owner {
            FighterSlot::P1 => (FighterSlot::P1, &mut *p1, &mut *p2),
            FighterSlot::P2 => (FighterSlot::P2, &mut *p2, &mut *p1),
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
        let _ = resolve_impact(
            ImpactContact {
                delivery: Delivery::Projectile,
                attacker_slot,
                move_id: Some(proj.source),
                impact: proj.spec.on_hit,
                power: proj.power,
                outgoing_damage_percent: proj.outgoing_damage_percent,
                prescaled_damage: Some(proj.damage),
                perfect: PerfectUpgrade::None,
            },
            attacker,
            defender,
            current_tick,
            cfg,
            events,
        );
    }
}
