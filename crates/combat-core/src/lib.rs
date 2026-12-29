#![forbid(unsafe_code)]

mod arena;
mod camera;
mod config;
mod input;
mod locomotion;

use glam::Vec3;

pub use arena::ArenaSimulation;
pub use camera::CameraPose;
pub use config::{ArenaConfig, CameraConfig, ConfigError, FighterPhysicsConfig, SimConfig};
pub use input::{DualInputFrame, FighterSlot, LockOnMoveInput, PlayerInputFrame};
pub use locomotion::{
    FighterState, LOCK_ON_DEADZONE, LocomotionState, StepDirection, resolve_lock_on_xz,
    right_from_forward_xz,
};

/// Fixed simulation tick rate (60 Hz). All combat timing is expressed in integer ticks.
pub const SIMULATION_HZ: u16 = 60;

/// Fixed simulation timestep duration in seconds (`1 / 60`).
pub const DT_SECONDS: f32 = 1.0 / (SIMULATION_HZ as f32);

/// Canonical up axis for the grounded 3D arena simulation.
pub const WORLD_UP: Vec3 = Vec3::Y;

/// Deterministic discrete simulation frame counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Tick(pub u32);

impl Tick {
    /// Returns the next simulation tick, saturating at `u32::MAX` instead of wrapping or panicking.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step_n(sim: &mut ArenaSimulation, count: usize, inputs: DualInputFrame) {
        for _ in 0..count {
            sim.step(inputs);
        }
    }

    fn p1_move(forward: f32, strafe: f32) -> DualInputFrame {
        DualInputFrame {
            p1: PlayerInputFrame {
                movement: LockOnMoveInput { forward, strafe },
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        }
    }

    #[test]
    fn tick_advances_deterministically_at_60hz() {
        assert_eq!(SIMULATION_HZ, 60);
        assert_eq!(WORLD_UP, Vec3::Y);
        assert_eq!(Tick::default().next(), Tick(1));
        assert_eq!(Tick(u32::MAX).next(), Tick(u32::MAX));
    }

    #[test]
    fn config_validation_rejects_invalid_values() {
        let mut cfg = SimConfig::default_duel();
        assert!(ArenaSimulation::new(cfg).is_ok());

        cfg.arena.radius = cfg.fighter.pushbox_radius * 2.0;
        assert_eq!(
            ArenaSimulation::new(cfg).err(),
            Some(ConfigError::InvalidArenaRadius)
        );

        let mut cfg = SimConfig::default_duel();
        cfg.fighter.sidestep_ticks = 0;
        assert_eq!(
            ArenaSimulation::new(cfg).err(),
            Some(ConfigError::InvalidDurationTicks)
        );

        let mut cfg = SimConfig::default_duel();
        cfg.camera.target_focus_weight = 1.5;
        assert_eq!(
            ArenaSimulation::new(cfg).err(),
            Some(ConfigError::InvalidCameraParameter)
        );
    }

    #[test]
    fn walk_forward_closes_distance_along_lock_on_axis() {
        let mut sim = ArenaSimulation::default_duel();
        let initial_dist = sim.horizontal_distance();
        step_n(&mut sim, 15, p1_move(1.0, 0.0));
        assert!(sim.horizontal_distance() < initial_dist - 1.5);
        assert!(sim.p1().position.z < 2.0);
        assert_eq!(sim.p1().position.y, 0.0);
    }

    #[test]
    fn orbital_strafe_moves_perpendicular_to_lock_on_axis() {
        let mut sim = ArenaSimulation::default_duel();
        let initial_dist = sim.horizontal_distance();
        step_n(&mut sim, 30, p1_move(0.0, 1.0));
        assert!(sim.p1().position.x > 1.0);
        // Pure tangent orbit keeps radial distance close to initial distance (slightly increases outward).
        assert!(sim.horizontal_distance() >= initial_dist - 0.05);
        assert!(sim.horizontal_distance() <= initial_dist + 0.8);
    }

    #[test]
    fn bt3_dash_button_triggers_sidestep_with_direction_and_homing_dash_otherwise() {
        let mut step_sim = ArenaSimulation::default_duel();
        step_sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                movement: LockOnMoveInput {
                    forward: 0.0,
                    strafe: -1.0,
                },
                dash_just_pressed: true,
                jump_just_pressed: false,
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert!(matches!(
            step_sim.p1().locomotion,
            LocomotionState::Sidestep {
                dir: StepDirection::Left,
                ..
            }
        ));
        assert!(step_sim.p1().position.x < 0.0);

        let mut dash_sim = ArenaSimulation::default_duel();
        dash_sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert!(matches!(
            dash_sim.p1().locomotion,
            LocomotionState::HomingDash { .. }
        ));
        step_n(&mut dash_sim, 30, DualInputFrame::NEUTRAL);
        assert!(
            dash_sim.horizontal_distance()
                <= dash_sim.config().fighter.homing_dash_stop_distance + 0.05
        );
        assert!(matches!(
            dash_sim.p1().locomotion,
            LocomotionState::DashRecovery { .. } | LocomotionState::GroundedFree
        ));
    }

    #[test]
    fn jump_arcs_and_lands_cleanly_at_ground_level() {
        let mut sim = ArenaSimulation::default_duel();
        sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                jump_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert!(matches!(
            sim.p1().locomotion,
            LocomotionState::Airborne { .. }
        ));
        assert!(sim.p1().position.y > 0.0);

        step_n(&mut sim, 60, DualInputFrame::NEUTRAL);
        assert_eq!(sim.p1().locomotion, LocomotionState::GroundedFree);
        assert_eq!(sim.p1().position.y, 0.0);
    }

    #[test]
    fn pushbox_collision_is_symmetric_with_zero_port_priority() {
        let mut sim = ArenaSimulation::default_duel();
        let both_forward = DualInputFrame {
            p1: PlayerInputFrame {
                movement: LockOnMoveInput {
                    forward: 1.0,
                    strafe: 0.0,
                },
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame {
                movement: LockOnMoveInput {
                    forward: 1.0,
                    strafe: 0.0,
                },
                ..PlayerInputFrame::NEUTRAL
            },
        };
        step_n(&mut sim, 90, both_forward);

        let min_sep = sim.config().fighter.pushbox_radius * 2.0;
        assert!(sim.horizontal_distance() + 1e-4 >= min_sep);
        assert!((sim.p1().position.z + sim.p2().position.z).abs() < 1e-4);
        assert!((sim.p1().position.x + sim.p2().position.x).abs() < 1e-4);
    }

    #[test]
    fn fighter_and_camera_stay_inside_arena_walls() {
        let mut sim = ArenaSimulation::default_duel();
        step_n(&mut sim, 300, p1_move(-1.0, 0.0));

        let max_fighter_r = sim.config().arena.radius - sim.config().fighter.pushbox_radius;
        let max_cam_r = sim.config().arena.radius - sim.config().camera.wall_margin;
        let p1_r = glam::Vec2::new(sim.p1().position.x, sim.p1().position.z).length();
        let cam_r = glam::Vec2::new(sim.camera().eye.x, sim.camera().eye.z).length();

        assert!(p1_r <= max_fighter_r + 1e-4);
        assert!(cam_r <= max_cam_r + 1e-4);
        assert!(sim.camera().eye.y >= sim.config().camera.min_eye_height);
        assert!(sim.camera().eye.is_finite());
        assert!(sim.camera().target.is_finite());
    }

    #[test]
    fn lock_on_crossover_and_deadzone_remain_finite() {
        let mut sim = ArenaSimulation::default_duel();
        // Run diagonal strafe + forward with alternating dashes to force tight orbital wraps.
        for tick in 0..240 {
            let input = DualInputFrame {
                p1: PlayerInputFrame {
                    movement: LockOnMoveInput {
                        forward: 0.4,
                        strafe: if tick < 120 { 1.0 } else { -1.0 },
                    },
                    dash_just_pressed: tick % 40 == 0,
                    jump_just_pressed: tick % 75 == 0,
                },
                p2: PlayerInputFrame {
                    movement: LockOnMoveInput {
                        forward: -0.2,
                        strafe: 0.6,
                    },
                    dash_just_pressed: tick % 50 == 10,
                    jump_just_pressed: false,
                },
            };
            sim.step(input);
            assert!(sim.p1().position.is_finite());
            assert!(sim.p2().position.is_finite());
            assert!(sim.p1().facing.is_finite());
            assert!(sim.p2().facing.is_finite());
            assert!(sim.camera().eye.is_finite());
            assert!(sim.camera().target.is_finite());
        }

        // Verify deadzone fallback directly.
        let fallback = glam::Vec2::new(1.0, 0.0);
        let dir = resolve_lock_on_xz(Vec3::ZERO, Vec3::new(0.01, 0.0, 0.01), fallback);
        assert_eq!(dir, fallback);
    }

    #[test]
    fn reset_restores_initial_state() {
        let mut sim = ArenaSimulation::default_duel();
        let initial = sim.clone();
        step_n(&mut sim, 45, p1_move(1.0, 0.5));
        assert_ne!(sim.tick(), initial.tick());
        sim.reset();
        assert_eq!(sim, initial);
    }
}
