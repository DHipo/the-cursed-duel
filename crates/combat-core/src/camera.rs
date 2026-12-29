use core::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::config::SimConfig;
use crate::locomotion::{FighterState, resolve_lock_on_xz, right_from_forward_xz};
use crate::{DT_SECONDS, WORLD_UP};

const CLOSE_RANGE_LIFT_DISTANCE: f32 = 3.5;
const MAX_WALL_COMPRESSION_LIFT: f32 = 1.1;
const CHEST_FOCUS_HEIGHT: f32 = 1.1;

/// Pure mathematical pose for the over-the-shoulder lock-on camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub lock_forward_xz: Vec2,
}

impl CameraPose {
    /// Computes the exact resting camera pose at match start with zero startup jump.
    #[must_use]
    pub fn initial(p1: &FighterState, p2: &FighterState, cfg: &SimConfig) -> Self {
        let lock_forward_xz = resolve_lock_on_xz(p1.position, p2.position, p1.facing);
        let (eye, target) = compute_desired_pose(p1, p2, lock_forward_xz, cfg);
        Self {
            eye,
            target,
            up: WORLD_UP,
            lock_forward_xz,
        }
    }

    /// Advances the smoothed over-the-shoulder camera pose by one fixed 60 Hz tick.
    pub fn step(&mut self, p1: &FighterState, p2: &FighterState, cfg: &SimConfig) {
        let desired_fwd = resolve_lock_on_xz(p1.position, p2.position, self.lock_forward_xz);
        let alpha = 1.0 - (-cfg.camera.smoothing_hz * DT_SECONDS).exp();

        let current_angle = self.lock_forward_xz.y.atan2(self.lock_forward_xz.x);
        let desired_angle = desired_fwd.y.atan2(desired_fwd.x);
        let angle_diff = (desired_angle - current_angle + PI).rem_euclid(TAU) - PI;
        self.lock_forward_xz =
            Vec2::from_angle(current_angle + angle_diff * alpha).normalize_or(desired_fwd);

        let (desired_eye, desired_target) = compute_desired_pose(p1, p2, self.lock_forward_xz, cfg);

        let mut next_eye = self.eye.lerp(desired_eye, alpha);
        clamp_eye_to_arena(&mut next_eye, cfg);

        self.eye = next_eye;
        self.target = self.target.lerp(desired_target, alpha);
        self.up = WORLD_UP;
    }
}

fn compute_desired_pose(
    p1: &FighterState,
    p2: &FighterState,
    lock_forward_xz: Vec2,
    cfg: &SimConfig,
) -> (Vec3, Vec3) {
    let fwd_3d = Vec3::new(lock_forward_xz.x, 0.0, lock_forward_xz.y);
    let right_xz = right_from_forward_xz(lock_forward_xz);
    let right_3d = Vec3::new(right_xz.x, 0.0, right_xz.y);

    let dist_xz = Vec2::new(p2.position.x - p1.position.x, p2.position.z - p1.position.z).length();
    let close_factor = 1.0 - (dist_xz / CLOSE_RANGE_LIFT_DISTANCE).clamp(0.0, 1.0);
    let extra_height = close_factor * cfg.camera.close_range_extra_height;

    let mut eye = p1.position - fwd_3d * cfg.camera.back_distance
        + right_3d * cfg.camera.shoulder_offset_right
        + WORLD_UP * (cfg.camera.height_offset + extra_height);
    clamp_eye_to_arena(&mut eye, cfg);

    let p1_chest = p1.position + WORLD_UP * CHEST_FOCUS_HEIGHT;
    let p2_chest = p2.position + WORLD_UP * CHEST_FOCUS_HEIGHT;
    let target = p1_chest.lerp(p2_chest, cfg.camera.target_focus_weight);

    (eye, target)
}

fn clamp_eye_to_arena(eye: &mut Vec3, cfg: &SimConfig) {
    let max_cam_radius = (cfg.arena.radius - cfg.camera.wall_margin).max(0.5);
    let eye_xz = Vec2::new(eye.x, eye.z);
    let eye_len = eye_xz.length();
    if eye_len > max_cam_radius {
        let compression =
            ((eye_len - max_cam_radius) / cfg.camera.back_distance.max(0.1)).clamp(0.0, 1.0);
        let clamped_xz = (eye_xz / eye_len) * max_cam_radius;
        eye.x = clamped_xz.x;
        eye.z = clamped_xz.y;
        eye.y += compression * MAX_WALL_COMPRESSION_LIFT;
    }
    eye.y = eye.y.max(cfg.camera.min_eye_height);
}
