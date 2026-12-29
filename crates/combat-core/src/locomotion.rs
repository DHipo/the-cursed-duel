use glam::{Vec2, Vec3};

use crate::DT_SECONDS;
use crate::config::FighterPhysicsConfig;
use crate::input::{LockOnMoveInput, PlayerInputFrame};

/// Horizontal distance below which the previous lock-on vector is preserved to prevent flips.
pub const LOCK_ON_DEADZONE: f32 = 0.05;

const DIRECTIONAL_STEP_THRESHOLD: f32 = 0.35;
const DEFAULT_FALLBACK_FORWARD: Vec2 = Vec2::new(0.0, -1.0);

/// Discrete lateral/retreat step directions triggered via the BT3 Dash/Step button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepDirection {
    Left,
    Right,
    Back,
}

/// Exhaustive locomotion state machine (illegal combinations are unrepresentable at compile time).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LocomotionState {
    GroundedFree,
    Sidestep { dir: StepDirection, ticks_left: u16 },
    HomingDash { ticks_left: u16 },
    DashRecovery { ticks_left: u16 },
    Airborne { velocity_xz: Vec2, velocity_y: f32 },
}

/// Kinematic state for one combatant in the grounded 3D arena.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FighterState {
    pub position: Vec3,
    /// Unit horizontal forward direction `(x, z)` facing the opponent.
    pub facing: Vec2,
    pub velocity: Vec3,
    pub locomotion: LocomotionState,
}

impl FighterState {
    #[must_use]
    pub const fn new(position: Vec3, facing: Vec2) -> Self {
        Self {
            position,
            facing,
            velocity: Vec3::ZERO,
            locomotion: LocomotionState::GroundedFree,
        }
    }
}

/// Computes the unit horizontal vector from `actor_pos` toward `opponent_pos`.
/// Falls back to `fallback_facing` inside [`LOCK_ON_DEADZONE`] to prevent NaN or 180-degree flips.
#[must_use]
pub fn resolve_lock_on_xz(actor_pos: Vec3, opponent_pos: Vec3, fallback_facing: Vec2) -> Vec2 {
    let delta = Vec2::new(opponent_pos.x - actor_pos.x, opponent_pos.z - actor_pos.z);
    if delta.length_squared() >= LOCK_ON_DEADZONE * LOCK_ON_DEADZONE {
        delta.normalize()
    } else {
        fallback_facing.normalize_or(DEFAULT_FALLBACK_FORWARD)
    }
}

/// Returns the right-hand orthogonal vector on the XZ plane for a unit forward `(fx, fz)`.
/// Matches `Vec3::new(fx, 0.0, fz).cross(Vec3::Y)`.
#[must_use]
pub const fn right_from_forward_xz(forward_xz: Vec2) -> Vec2 {
    Vec2::new(-forward_xz.y, forward_xz.x)
}

/// Advances one combatant by a single fixed 60 Hz tick using a frozen opponent position snapshot.
pub fn advance_fighter(
    fighter: &mut FighterState,
    opponent_snapshot_pos: Vec3,
    input: PlayerInputFrame,
    cfg: &FighterPhysicsConfig,
) {
    let move_in = input.movement.sanitized();
    let fwd_xz = resolve_lock_on_xz(fighter.position, opponent_snapshot_pos, fighter.facing);
    let right_xz = right_from_forward_xz(fwd_xz);
    fighter.facing = fwd_xz;

    match fighter.locomotion {
        LocomotionState::GroundedFree => {
            if input.dash_just_pressed {
                fighter.locomotion = select_dash_or_step(move_in, cfg);
                advance_non_free_state(
                    fighter,
                    opponent_snapshot_pos,
                    fwd_xz,
                    right_xz,
                    move_in,
                    cfg,
                );
            } else if input.jump_just_pressed {
                let initial_xz = compute_walk_velocity(move_in, fwd_xz, right_xz, cfg);
                fighter.locomotion = LocomotionState::Airborne {
                    velocity_xz: initial_xz,
                    velocity_y: cfg.jump_impulse,
                };
                step_airborne(
                    fighter,
                    initial_xz,
                    cfg.jump_impulse,
                    fwd_xz,
                    right_xz,
                    move_in,
                    cfg,
                );
            } else {
                let vel_xz = compute_walk_velocity(move_in, fwd_xz, right_xz, cfg);
                fighter.position.x += vel_xz.x * DT_SECONDS;
                fighter.position.z += vel_xz.y * DT_SECONDS;
                fighter.position.y = 0.0;
                fighter.velocity = Vec3::new(vel_xz.x, 0.0, vel_xz.y);
            }
        }
        LocomotionState::Sidestep { .. }
        | LocomotionState::HomingDash { .. }
        | LocomotionState::DashRecovery { .. }
        | LocomotionState::Airborne { .. } => {
            advance_non_free_state(
                fighter,
                opponent_snapshot_pos,
                fwd_xz,
                right_xz,
                move_in,
                cfg,
            );
        }
    }
}

fn select_dash_or_step(move_in: LockOnMoveInput, cfg: &FighterPhysicsConfig) -> LocomotionState {
    if move_in.strafe.abs() >= DIRECTIONAL_STEP_THRESHOLD
        && move_in.strafe.abs() >= move_in.forward.abs()
    {
        let dir = if move_in.strafe < 0.0 {
            StepDirection::Left
        } else {
            StepDirection::Right
        };
        LocomotionState::Sidestep {
            dir,
            ticks_left: cfg.sidestep_ticks,
        }
    } else if move_in.forward <= -DIRECTIONAL_STEP_THRESHOLD {
        LocomotionState::Sidestep {
            dir: StepDirection::Back,
            ticks_left: cfg.sidestep_ticks,
        }
    } else {
        LocomotionState::HomingDash {
            ticks_left: cfg.homing_dash_max_ticks,
        }
    }
}

fn compute_walk_velocity(
    move_in: LockOnMoveInput,
    fwd_xz: Vec2,
    right_xz: Vec2,
    cfg: &FighterPhysicsConfig,
) -> Vec2 {
    let fwd_speed = if move_in.forward >= 0.0 {
        cfg.walk_forward_speed
    } else {
        cfg.walk_backward_speed
    };
    fwd_xz * (move_in.forward * fwd_speed) + right_xz * (move_in.strafe * cfg.strafe_speed)
}

fn advance_non_free_state(
    fighter: &mut FighterState,
    opponent_snapshot_pos: Vec3,
    fwd_xz: Vec2,
    right_xz: Vec2,
    move_in: LockOnMoveInput,
    cfg: &FighterPhysicsConfig,
) {
    match fighter.locomotion {
        LocomotionState::GroundedFree => {}
        LocomotionState::Sidestep { dir, ticks_left } => {
            let dir_vec = match dir {
                StepDirection::Left => -right_xz,
                StepDirection::Right => right_xz,
                StepDirection::Back => -fwd_xz,
            };
            let vel_xz = dir_vec * cfg.sidestep_speed;
            fighter.position.x += vel_xz.x * DT_SECONDS;
            fighter.position.z += vel_xz.y * DT_SECONDS;
            fighter.position.y = 0.0;
            fighter.velocity = Vec3::new(vel_xz.x, 0.0, vel_xz.y);
            fighter.locomotion = if ticks_left <= 1 {
                LocomotionState::DashRecovery {
                    ticks_left: cfg.sidestep_recovery_ticks,
                }
            } else {
                LocomotionState::Sidestep {
                    dir,
                    ticks_left: ticks_left - 1,
                }
            };
        }
        LocomotionState::HomingDash { ticks_left } => {
            let dist_xz = Vec2::new(
                opponent_snapshot_pos.x - fighter.position.x,
                opponent_snapshot_pos.z - fighter.position.z,
            )
            .length();
            if dist_xz <= cfg.homing_dash_stop_distance {
                fighter.position.y = 0.0;
                fighter.velocity = Vec3::ZERO;
                fighter.locomotion = LocomotionState::DashRecovery {
                    ticks_left: cfg.dash_recovery_ticks,
                };
                return;
            }

            let raw_step = cfg.homing_dash_speed * DT_SECONDS;
            let max_step = (dist_xz - cfg.homing_dash_stop_distance).max(0.0);
            let step = raw_step.min(max_step);
            let vel_xz = fwd_xz * (step / DT_SECONDS);
            fighter.position.x += fwd_xz.x * step;
            fighter.position.z += fwd_xz.y * step;
            fighter.position.y = 0.0;
            fighter.velocity = Vec3::new(vel_xz.x, 0.0, vel_xz.y);

            let new_dist_xz = Vec2::new(
                opponent_snapshot_pos.x - fighter.position.x,
                opponent_snapshot_pos.z - fighter.position.z,
            )
            .length();
            fighter.locomotion =
                if new_dist_xz <= cfg.homing_dash_stop_distance + 1e-4 || ticks_left <= 1 {
                    LocomotionState::DashRecovery {
                        ticks_left: cfg.dash_recovery_ticks,
                    }
                } else {
                    LocomotionState::HomingDash {
                        ticks_left: ticks_left - 1,
                    }
                };
        }
        LocomotionState::DashRecovery { ticks_left } => {
            fighter.position.y = 0.0;
            fighter.velocity = Vec3::ZERO;
            fighter.locomotion = if ticks_left <= 1 {
                LocomotionState::GroundedFree
            } else {
                LocomotionState::DashRecovery {
                    ticks_left: ticks_left - 1,
                }
            };
        }
        LocomotionState::Airborne {
            velocity_xz,
            velocity_y,
        } => {
            step_airborne(
                fighter,
                velocity_xz,
                velocity_y,
                fwd_xz,
                right_xz,
                move_in,
                cfg,
            );
        }
    }
}

fn step_airborne(
    fighter: &mut FighterState,
    mut velocity_xz: Vec2,
    mut velocity_y: f32,
    fwd_xz: Vec2,
    right_xz: Vec2,
    move_in: LockOnMoveInput,
    cfg: &FighterPhysicsConfig,
) {
    let wish_accel = (fwd_xz * move_in.forward + right_xz * move_in.strafe) * cfg.air_drift_accel;
    velocity_xz += wish_accel * DT_SECONDS;
    let speed_sq = velocity_xz.length_squared();
    let max_speed = cfg.air_max_horizontal_speed;
    if speed_sq > max_speed * max_speed {
        velocity_xz = velocity_xz.normalize() * max_speed;
    }

    velocity_y -= cfg.gravity * DT_SECONDS;
    fighter.position.x += velocity_xz.x * DT_SECONDS;
    fighter.position.z += velocity_xz.y * DT_SECONDS;
    fighter.position.y += velocity_y * DT_SECONDS;

    if fighter.position.y <= 0.0 {
        fighter.position.y = 0.0;
        fighter.velocity = Vec3::ZERO;
        fighter.locomotion = LocomotionState::GroundedFree;
    } else {
        fighter.velocity = Vec3::new(velocity_xz.x, velocity_y, velocity_xz.y);
        fighter.locomotion = LocomotionState::Airborne {
            velocity_xz,
            velocity_y,
        };
    }
}
