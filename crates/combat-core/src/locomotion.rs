use glam::{Vec2, Vec3};

use crate::DT_SECONDS;
use crate::archetype::{FighterArchetype, STARTING_ENERGY, fighter_spec};
use crate::casting::BoostKeys;
use crate::combat::{ActionState, ActiveHitbox};
use crate::config::FighterPhysicsConfig;
use crate::input::{LockOnMoveInput, PlayerInputFrame};
use crate::input_buffer::InputBuffer;
use crate::moves::{DEFAULT_MAX_HP, move_spec};
use crate::projectiles::DelayedEcho;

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

/// Complete deterministic state for one combatant in the grounded 3D arena.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FighterState {
    pub archetype: FighterArchetype,
    pub position: Vec3,
    /// Unit horizontal forward direction `(x, z)` facing the opponent.
    pub facing: Vec2,
    pub velocity: Vec3,
    pub action: ActionState,
    pub hp: u16,
    pub energy: u16,
    pub awakened_ticks: u16,
    /// Critical Flashes landed during the current Awakened Zone; each one widens the next window.
    pub flash_stacks: u8,
    pub pending_echo: Option<DelayedEcho>,
    pub hitstop_ticks: u16,
    pub vanish_cooldown_ticks: u16,
    pub input_buffer: InputBuffer,
}

impl FighterState {
    #[must_use]
    pub const fn new(position: Vec3, facing: Vec2) -> Self {
        Self::with_archetype(FighterArchetype::VesselBrawler, position, facing)
    }

    #[must_use]
    pub const fn with_archetype(archetype: FighterArchetype, position: Vec3, facing: Vec2) -> Self {
        Self {
            archetype,
            position,
            facing,
            velocity: Vec3::ZERO,
            action: ActionState::Locomotion(LocomotionState::GroundedFree),
            hp: DEFAULT_MAX_HP,
            energy: STARTING_ENERGY,
            awakened_ticks: 0,
            flash_stacks: 0,
            pending_echo: None,
            hitstop_ticks: 0,
            vanish_cooldown_ticks: 0,
            input_buffer: InputBuffer::new(),
        }
    }

    /// Convenience accessor returning `Some(loco)` when not committed to a combat action.
    #[must_use]
    pub const fn locomotion(&self) -> Option<LocomotionState> {
        self.action.as_locomotion()
    }

    /// Returns the world-space active hitbox sphere when the current move is in active frames.
    #[must_use]
    pub fn active_hitbox(&self) -> Option<ActiveHitbox> {
        let ActionState::Attacking {
            move_id,
            tick,
            power,
            ..
        } = self.action
        else {
            return None;
        };
        let spec = move_spec(move_id);
        if !spec.is_active(tick) {
            return None;
        }
        let strike = spec.melee()?;
        let fwd = self.facing.normalize_or(DEFAULT_FALLBACK_FORWARD);
        let center = Vec3::new(
            self.position.x + fwd.x * strike.hitbox_forward,
            self.position.y + strike.hitbox_height,
            self.position.z + fwd.y * strike.hitbox_forward,
        );
        Some(ActiveHitbox {
            center,
            radius: strike.hitbox_radius * power.radius_scale(),
        })
    }

    /// Returns `true` when at least one cancel route for this fighter's active move is open.
    #[must_use]
    pub fn has_open_cancel_window(&self) -> bool {
        let ActionState::Attacking {
            move_id,
            tick,
            contact,
            ..
        } = self.action
        else {
            return false;
        };
        fighter_spec(self.archetype)
            .cancel_routes(move_id)
            .iter()
            .any(|route| route.is_open(tick, contact))
    }

    /// Boost key the current cast will accept on the next tick, if any.
    #[must_use]
    pub fn expected_boost(&self) -> Option<BoostKeys> {
        let ActionState::Casting { tick, progress, .. } = self.action else {
            return None;
        };
        progress.expected_key(self.archetype, tick.saturating_add(1))
    }

    /// Returns `true` once the fighter has no health left, even while still falling from the hit.
    #[must_use]
    pub const fn is_knocked_out(&self) -> bool {
        self.hp == 0
    }

    /// Returns `true` while the fighter cannot be struck by incoming hitboxes.
    #[must_use]
    pub const fn is_invulnerable(&self) -> bool {
        self.action.is_invulnerable()
    }

    /// Remaining committed ticks before returning to neutral control.
    #[must_use]
    pub const fn busy_ticks_remaining(&self) -> u16 {
        self.action.busy_ticks_remaining()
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

/// Advances a fighter currently inside `ActionState::Locomotion(loco)` by one fixed 60 Hz tick.
pub(crate) fn advance_locomotion_state(
    fighter: &mut FighterState,
    loco: LocomotionState,
    opponent_snapshot_pos: Vec3,
    input: PlayerInputFrame,
    cfg: &FighterPhysicsConfig,
) {
    let move_in = input.movement.sanitized();
    let fwd_xz = resolve_lock_on_xz(fighter.position, opponent_snapshot_pos, fighter.facing);
    let right_xz = right_from_forward_xz(fwd_xz);
    fighter.facing = fwd_xz;

    let next_loco = match loco {
        LocomotionState::GroundedFree => {
            if input.dash_just_pressed {
                let initial = select_dash_or_step(move_in, cfg);
                advance_non_free_state(
                    fighter,
                    initial,
                    opponent_snapshot_pos,
                    fwd_xz,
                    right_xz,
                    move_in,
                    cfg,
                )
            } else if input.jump_just_pressed {
                let initial_xz = compute_walk_velocity(move_in, fwd_xz, right_xz, cfg);
                step_airborne(
                    fighter,
                    initial_xz,
                    cfg.jump_impulse,
                    fwd_xz,
                    right_xz,
                    move_in,
                    cfg,
                )
            } else {
                let vel_xz = compute_walk_velocity(move_in, fwd_xz, right_xz, cfg);
                fighter.position.x += vel_xz.x * DT_SECONDS;
                fighter.position.z += vel_xz.y * DT_SECONDS;
                fighter.position.y = 0.0;
                fighter.velocity = Vec3::new(vel_xz.x, 0.0, vel_xz.y);
                LocomotionState::GroundedFree
            }
        }
        other => advance_non_free_state(
            fighter,
            other,
            opponent_snapshot_pos,
            fwd_xz,
            right_xz,
            move_in,
            cfg,
        ),
    };

    fighter.action = ActionState::Locomotion(next_loco);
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
    loco: LocomotionState,
    opponent_snapshot_pos: Vec3,
    fwd_xz: Vec2,
    right_xz: Vec2,
    move_in: LockOnMoveInput,
    cfg: &FighterPhysicsConfig,
) -> LocomotionState {
    match loco {
        LocomotionState::GroundedFree => LocomotionState::GroundedFree,
        LocomotionState::Sidestep { dir, ticks_left } => {
            let dir_vec = match dir {
                StepDirection::Left => -right_xz,
                StepDirection::Right => right_xz,
                StepDirection::Back => -fwd_xz,
            };
            let vel_xz = dir_vec
                * (cfg.sidestep_speed * fighter_spec(fighter.archetype).sidestep_speed_scale);
            fighter.position.x += vel_xz.x * DT_SECONDS;
            fighter.position.z += vel_xz.y * DT_SECONDS;
            fighter.position.y = 0.0;
            fighter.velocity = Vec3::new(vel_xz.x, 0.0, vel_xz.y);
            if ticks_left <= 1 {
                LocomotionState::DashRecovery {
                    ticks_left: cfg.sidestep_recovery_ticks,
                }
            } else {
                LocomotionState::Sidestep {
                    dir,
                    ticks_left: ticks_left - 1,
                }
            }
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
                return LocomotionState::DashRecovery {
                    ticks_left: cfg.dash_recovery_ticks,
                };
            }

            let dash_speed =
                cfg.homing_dash_speed * fighter_spec(fighter.archetype).homing_dash_speed_scale;
            let raw_step = dash_speed * DT_SECONDS;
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
            if new_dist_xz <= cfg.homing_dash_stop_distance + 1e-4 || ticks_left <= 1 {
                LocomotionState::DashRecovery {
                    ticks_left: cfg.dash_recovery_ticks,
                }
            } else {
                LocomotionState::HomingDash {
                    ticks_left: ticks_left - 1,
                }
            }
        }
        LocomotionState::DashRecovery { ticks_left } => {
            fighter.position.y = 0.0;
            fighter.velocity = Vec3::ZERO;
            if ticks_left <= 1 {
                LocomotionState::GroundedFree
            } else {
                LocomotionState::DashRecovery {
                    ticks_left: ticks_left - 1,
                }
            }
        }
        LocomotionState::Airborne {
            velocity_xz,
            velocity_y,
        } => step_airborne(
            fighter,
            velocity_xz,
            velocity_y,
            fwd_xz,
            right_xz,
            move_in,
            cfg,
        ),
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
) -> LocomotionState {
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
        LocomotionState::GroundedFree
    } else {
        fighter.velocity = Vec3::new(velocity_xz.x, velocity_y, velocity_xz.y);
        LocomotionState::Airborne {
            velocity_xz,
            velocity_y,
        }
    }
}
