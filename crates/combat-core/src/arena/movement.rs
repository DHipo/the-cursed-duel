//! Displacement that is not free locomotion: attack steps, pushboxes, and walls.

use core::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::DT_SECONDS;
use crate::combat::{ActionState, CombatEvent, CombatEvents, HitstunKind};
use crate::config::FighterPhysicsConfig;
use crate::economy::{WALL_SLAM_BONUS_DAMAGE, WALL_SLAM_SPEED_THRESHOLD};
use crate::input::FighterSlot;
use crate::locomotion::{FighterState, LocomotionState, resolve_lock_on_xz};
use crate::moves::{MoveMotion, move_spec};

pub(super) fn step_combat_motion_if_attacking(fighter: &mut FighterState, opponent_pos: Vec3) {
    let ActionState::Attacking { move_id, tick, .. } = fighter.action else {
        return;
    };
    let spec = move_spec(move_id);

    match spec.motion {
        MoveMotion::Pursuit3D {
            speed,
            stop_distance,
        } => {
            let delta = opponent_pos - fighter.position;
            let dist = delta.length();
            fighter.facing = resolve_lock_on_xz(fighter.position, opponent_pos, fighter.facing);
            if dist > stop_distance {
                let step = (speed * DT_SECONDS).min(dist - stop_distance);
                let dir = delta / dist;
                fighter.position += dir * step;
                fighter.velocity = dir * (step / DT_SECONDS);
            } else {
                fighter.velocity = Vec3::ZERO;
            }
        }
        MoveMotion::StartupStep {
            speed,
            stop_distance,
        } => {
            if spec.is_startup(tick) {
                rotate_startup_facing(fighter, opponent_pos, spec.startup_homing_deg_per_tick);
                let step = speed * DT_SECONDS;
                let dist_xz = Vec2::new(
                    opponent_pos.x - fighter.position.x,
                    opponent_pos.z - fighter.position.z,
                )
                .length();
                if dist_xz > stop_distance {
                    let clamped_step = step.min(dist_xz - stop_distance);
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
        MoveMotion::Stationary => {
            if spec.is_startup(tick) {
                rotate_startup_facing(fighter, opponent_pos, spec.startup_homing_deg_per_tick);
            }
            fighter.velocity = Vec3::ZERO;
        }
    }
}

fn rotate_startup_facing(fighter: &mut FighterState, opponent_pos: Vec3, max_deg_per_tick: f32) {
    let desired_fwd = resolve_lock_on_xz(fighter.position, opponent_pos, fighter.facing);
    let max_rad = max_deg_per_tick.to_radians();
    fighter.facing = rotate_toward_2d(fighter.facing, desired_fwd, max_rad);
}

pub(super) fn rotate_toward_2d(current: Vec2, desired: Vec2, max_angle_rad: f32) -> Vec2 {
    let cur_a = current.y.atan2(current.x);
    let des_a = desired.y.atan2(desired.x);
    let diff = (des_a - cur_a + PI).rem_euclid(TAU) - PI;
    let delta = diff.clamp(-max_angle_rad, max_angle_rad);
    Vec2::from_angle(cur_a + delta).normalize_or(desired)
}

pub(super) fn resolve_pushboxes(
    p1: &mut FighterState,
    p2: &mut FighterState,
    cfg: &FighterPhysicsConfig,
) {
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

pub(super) fn clamp_fighter_to_arena(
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
        let damage = fighter.incoming_damage(WALL_SLAM_BONUS_DAMAGE);
        fighter.hp = fighter.hp.saturating_sub(damage);
        let bounce = Vec3::new(-normal.x * 2.5, 3.0, -normal.y * 2.5);
        fighter.velocity = bounce;
        fighter.action = ActionState::Hitstun {
            kind: HitstunKind::WallSlammed,
            ticks_left: ticks_left.max(18),
            velocity: bounce,
        };
        events.push(CombatEvent::WallSlam {
            victim: slot,
            damage,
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
