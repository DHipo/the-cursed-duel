#![forbid(unsafe_code)]

mod archetype;
mod arena;
mod camera;
mod combat;
mod config;
mod frame_meter;
mod input;
mod input_buffer;
mod locomotion;
mod moves;
mod projectiles;

use glam::Vec3;

pub use archetype::{
    AWAKENED_DURATION_TICKS, CRITICAL_FLASH_DAMAGE, CRITICAL_FLASH_ENERGY_REFUND,
    CRITICAL_FLASH_HITSTOP_TICKS, ENERGY_CHARGE_PER_TICK, FighterArchetype, MAX_ENERGY,
    STARTING_ENERGY, TechniqueSlot, VANISH_ENERGY_COST, WALL_SLAM_BONUS_DAMAGE,
    WALL_SLAM_SPEED_THRESHOLD, effective_energy_cost, scale_energy_gain,
};
pub use arena::ArenaSimulation;
pub use camera::CameraPose;
pub use combat::{
    ActionState, ActiveHitbox, AttackContact, CombatEvent, CombatEvents, HitstunKind,
    sphere_hits_vertical_capsule,
};
pub use config::{ArenaConfig, CameraConfig, ConfigError, FighterPhysicsConfig, SimConfig};
pub use frame_meter::{FRAME_METER_LEN, FrameMeter, FrameStateKind, FrameTrack};
pub use input::{DualInputFrame, FighterSlot, LockOnMoveInput, PlayerInputFrame};
pub use input_buffer::{
    BufferedEntry, ButtonMask, COMBO_BUFFER_WINDOW, INPUT_BUFFER_CAPACITY, InputBuffer,
    JUST_FRAME_VANISH_WINDOW, RelDir,
};
pub use locomotion::{
    FighterState, LOCK_ON_DEADZONE, LocomotionState, StepDirection, resolve_lock_on_xz,
    right_from_forward_xz,
};
pub use moves::{
    CancelCondition, CancelRoute, CancelTrigger, DEFAULT_MAX_HP, HEAVY_FULL_CHARGE_TICKS,
    HEAVY_MAX_HOLD_TICKS, HitReaction, MoveId, MoveSpec, VANISH_COOLDOWN_TICKS,
    VANISH_DURATION_TICKS, move_spec,
};
pub use projectiles::{
    DelayedEcho, ECHO_BLOCKSTUN_TICKS, ECHO_CHIP_DAMAGE, ECHO_DAMAGE, ECHO_DETONATION_DELAY_TICKS,
    MAX_ACTIVE_PROJECTILES, Projectile, ProjectileKind, ProjectilePool,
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
            let _ = sim.step(inputs);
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

    fn close_range_duel() -> ArenaSimulation {
        let mut sim = ArenaSimulation::default_duel();
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        step_n(&mut sim, 40, DualInputFrame::NEUTRAL);
        sim
    }

    fn close_range_with(p1_arch: FighterArchetype, p2_arch: FighterArchetype) -> ArenaSimulation {
        let mut sim = ArenaSimulation::default_duel();
        sim.set_archetypes(p1_arch, p2_arch);
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        step_n(&mut sim, 40, DualInputFrame::NEUTRAL);
        sim
    }

    fn p1_tap_light() -> DualInputFrame {
        DualInputFrame {
            p1: PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        }
    }

    fn current_move(state: &FighterState) -> Option<MoveId> {
        match state.action {
            ActionState::Attacking { move_id, .. } | ActionState::ChargingHeavy { move_id, .. } => {
                Some(move_id)
            }
            _ => None,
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
        assert!(sim.horizontal_distance() >= initial_dist - 0.05);
        assert!(sim.horizontal_distance() <= initial_dist + 0.8);
    }

    #[test]
    fn bt3_dash_button_triggers_sidestep_with_direction_and_homing_dash_otherwise() {
        let mut step_sim = ArenaSimulation::default_duel();
        let _ = step_sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                movement: LockOnMoveInput {
                    forward: 0.0,
                    strafe: -1.0,
                },
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert!(matches!(
            step_sim.p1().locomotion(),
            Some(LocomotionState::Sidestep {
                dir: StepDirection::Left,
                ..
            })
        ));
        assert!(step_sim.p1().position.x < 0.0);

        let mut dash_sim = ArenaSimulation::default_duel();
        let _ = dash_sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert!(matches!(
            dash_sim.p1().locomotion(),
            Some(LocomotionState::HomingDash { .. })
        ));
        step_n(&mut dash_sim, 30, DualInputFrame::NEUTRAL);
        assert!(
            dash_sim.horizontal_distance()
                <= dash_sim.config().fighter.homing_dash_stop_distance + 0.05
        );
        assert!(matches!(
            dash_sim.p1().locomotion(),
            Some(LocomotionState::DashRecovery { .. } | LocomotionState::GroundedFree)
        ));
    }

    #[test]
    fn jump_arcs_and_lands_cleanly_at_ground_level() {
        let mut sim = ArenaSimulation::default_duel();
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                jump_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert!(matches!(
            sim.p1().locomotion(),
            Some(LocomotionState::Airborne { .. })
        ));
        assert!(sim.p1().position.y > 0.0);

        step_n(&mut sim, 60, DualInputFrame::NEUTRAL);
        assert_eq!(sim.p1().locomotion(), Some(LocomotionState::GroundedFree));
        assert_eq!(sim.p1().position.y, 0.0);
    }

    #[test]
    fn pushbox_collision_is_symmetric_with_zero_port_priority() {
        let mut sim = ArenaSimulation::default_duel();
        sim.set_archetypes(
            FighterArchetype::VesselBrawler,
            FighterArchetype::VesselBrawler,
        );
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
        for tick in 0..240 {
            let input = DualInputFrame {
                p1: PlayerInputFrame {
                    movement: LockOnMoveInput {
                        forward: 0.4,
                        strafe: if tick < 120 { 1.0 } else { -1.0 },
                    },
                    dash_just_pressed: tick % 40 == 0,
                    jump_just_pressed: tick % 75 == 0,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame {
                    movement: LockOnMoveInput {
                        forward: -0.2,
                        strafe: 0.6,
                    },
                    dash_just_pressed: tick % 50 == 10,
                    ..PlayerInputFrame::NEUTRAL
                },
            };
            let _ = sim.step(input);
            assert!(sim.p1().position.is_finite());
            assert!(sim.p2().position.is_finite());
            assert!(sim.p1().facing.is_finite());
            assert!(sim.p2().facing.is_finite());
            assert!(sim.camera().eye.is_finite());
            assert!(sim.camera().target.is_finite());
        }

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

    // --- Stage 1.2 Deterministic Combat Tests ---

    #[test]
    fn input_buffer_captures_press_and_consumes_once() {
        let mut buf = InputBuffer::new();
        buf.push(
            10,
            PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        );
        assert!(buf.has_unconsumed_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None));
        assert_eq!(
            buf.consume_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None),
            Some(RelDir::Neutral)
        );
        assert!(!buf.has_unconsumed_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None));
        assert_eq!(
            buf.consume_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None),
            None
        );
    }

    #[test]
    fn input_buffer_survives_hitstop_freeze() {
        let mut buf = InputBuffer::new();
        buf.push(
            10,
            PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        );
        for t in 11..=25 {
            buf.push(t, PlayerInputFrame::NEUTRAL);
            buf.freeze_age_for_hitstop();
        }
        assert!(buf.has_unconsumed_press(26, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None));
    }

    #[test]
    fn rush_chain_cancels_on_hit_into_finisher_knockback() {
        let mut sim = close_range_duel();
        let mut landed_moves: Vec<MoveId> = Vec::new();

        for expected_next in [
            MoveId::Rush1,
            MoveId::Rush2,
            MoveId::Rush3,
            MoveId::RushFinisher,
        ] {
            let mut hit_this_step = false;
            let events = sim.step(p1_tap_light());
            for ev in events.iter() {
                if let CombatEvent::HitLanded { move_id, .. } = ev {
                    landed_moves.push(move_id);
                    hit_this_step = true;
                }
            }
            assert_eq!(current_move(sim.p1()), Some(expected_next));

            if !hit_this_step {
                for _ in 0..30 {
                    let evs = sim.step(DualInputFrame::NEUTRAL);
                    if let Some(CombatEvent::HitLanded { move_id, .. }) = evs
                        .iter()
                        .find(|e| matches!(e, CombatEvent::HitLanded { .. }))
                    {
                        landed_moves.push(move_id);
                        hit_this_step = true;
                        break;
                    }
                }
            }
            assert!(hit_this_step, "expected {expected_next:?} to connect");
            while sim.p1().hitstop_ticks > 0 {
                let _ = sim.step(DualInputFrame::NEUTRAL);
            }
        }

        assert_eq!(
            landed_moves,
            vec![
                MoveId::Rush1,
                MoveId::Rush2,
                MoveId::Rush3,
                MoveId::RushFinisher
            ]
        );
        assert_eq!(sim.p2().hp, DEFAULT_MAX_HP - (45 + 55 + 70 + 110));
        assert!(matches!(
            sim.p2().action,
            ActionState::Hitstun {
                kind: HitstunKind::HeavyKnockback,
                ..
            }
        ));
    }

    #[test]
    fn whiffed_rush_rejects_on_hit_cancel_forcing_recovery() {
        let mut sim = ArenaSimulation::default_duel();
        let _ = sim.step(p1_tap_light());
        assert_eq!(current_move(sim.p1()), Some(MoveId::Rush1));
        step_n(&mut sim, 7, DualInputFrame::NEUTRAL);
        let _ = sim.step(p1_tap_light());
        assert_eq!(current_move(sim.p1()), Some(MoveId::Rush1));
    }

    #[test]
    fn lift_strike_launches_and_cancels_into_air_pursuit_and_air_slam() {
        let mut sim = close_range_duel();
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                movement: LockOnMoveInput {
                    forward: 1.0,
                    strafe: 0.0,
                },
                heavy_just_pressed: true,
                heavy_down: false,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert_eq!(current_move(sim.p1()), Some(MoveId::LiftStrike));

        let mut launched = false;
        for _ in 0..25 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::HitLanded {
                        move_id: MoveId::LiftStrike,
                        ..
                    }
                )
            }) {
                launched = true;
                break;
            }
        }
        assert!(launched);
        while sim.p1().hitstop_ticks > 0 {
            let _ = sim.step(DualInputFrame::NEUTRAL);
        }

        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert_eq!(current_move(sim.p1()), Some(MoveId::AirPursuit));

        step_n(&mut sim, 7, DualInputFrame::NEUTRAL);
        assert!(sim.p1().position.y > 0.2);
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                heavy_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert_eq!(current_move(sim.p1()), Some(MoveId::AirSmashDown));
    }

    #[test]
    fn uncharged_heavy_is_blocked_while_charged_heavy_breaks_guard() {
        let guard_p2 = DualInputFrame {
            p1: PlayerInputFrame::NEUTRAL,
            p2: PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
        };

        let mut sim_tap = close_range_duel();
        let _ = sim_tap.step(DualInputFrame {
            p1: PlayerInputFrame {
                heavy_just_pressed: true,
                heavy_down: false,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
        });
        let mut blocked = false;
        for _ in 0..25 {
            let evs = sim_tap.step(guard_p2);
            if evs
                .iter()
                .any(|e| matches!(e, CombatEvent::AttackBlocked { .. }))
            {
                blocked = true;
                break;
            }
        }
        assert!(blocked);
        assert_eq!(sim_tap.p2().hp, DEFAULT_MAX_HP);

        let mut sim_charge = close_range_duel();
        let _ = sim_charge.step(DualInputFrame {
            p1: PlayerInputFrame {
                heavy_just_pressed: true,
                heavy_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
        });
        step_n(
            &mut sim_charge,
            usize::from(HEAVY_FULL_CHARGE_TICKS),
            DualInputFrame {
                p1: PlayerInputFrame {
                    heavy_down: true,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame {
                    guard_down: true,
                    ..PlayerInputFrame::NEUTRAL
                },
            },
        );
        let mut guard_broken = false;
        for _ in 0..25 {
            let evs = sim_charge.step(guard_p2);
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::HitLanded {
                        guard_broken: true,
                        ..
                    }
                )
            }) {
                guard_broken = true;
                break;
            }
        }
        assert!(guard_broken);
        assert_eq!(sim_charge.p2().hp, DEFAULT_MAX_HP - 175);
    }

    #[test]
    fn back_attack_bypasses_front_guard() {
        let guard_p2 = DualInputFrame {
            p1: PlayerInputFrame::NEUTRAL,
            p2: PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
        };
        let mut duel = close_range_duel();
        let _ = duel.step(guard_p2);
        assert!(matches!(duel.p2().action, ActionState::Guarding { .. }));

        let _ = duel.step(DualInputFrame {
            p1: PlayerInputFrame {
                movement: LockOnMoveInput {
                    forward: 1.0,
                    strafe: 0.0,
                },
                jump_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: guard_p2.p2,
        });
        step_n(
            &mut duel,
            18,
            DualInputFrame {
                p1: PlayerInputFrame {
                    movement: LockOnMoveInput {
                        forward: 1.0,
                        strafe: 0.0,
                    },
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: guard_p2.p2,
            },
        );
        while duel.p1().position.y > 0.0 {
            let _ = duel.step(guard_p2);
        }
        let to_p1 = glam::Vec2::new(
            duel.p1().position.x - duel.p2().position.x,
            duel.p1().position.z - duel.p2().position.z,
        )
        .normalize();
        assert!(
            to_p1.dot(duel.p2().facing) < -0.25,
            "expected P1 behind P2 guard, dot={}",
            to_p1.dot(duel.p2().facing)
        );

        while duel.horizontal_distance() > 1.35 {
            let _ = duel.step(DualInputFrame {
                p1: PlayerInputFrame {
                    movement: LockOnMoveInput {
                        forward: 1.0,
                        strafe: 0.0,
                    },
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: guard_p2.p2,
            });
        }
        let _ = duel.step(DualInputFrame {
            p1: PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: guard_p2.p2,
        });
        let mut hit_back = false;
        for _ in 0..15 {
            let evs = duel.step(guard_p2);
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::HitLanded {
                        attacker: FighterSlot::P1,
                        guard_broken: true,
                        ..
                    }
                )
            }) {
                hit_back = true;
                break;
            }
        }
        assert!(hit_back);
    }

    #[test]
    fn just_frame_guard_triggers_vanish_and_respects_cooldown() {
        let mut sim = close_range_duel();
        let _ = sim.step(p1_tap_light());
        step_n(&mut sim, 4, DualInputFrame::NEUTRAL);

        let mut vanished = false;
        for _ in 0..3 {
            let evs = sim.step(DualInputFrame {
                p1: PlayerInputFrame::NEUTRAL,
                p2: PlayerInputFrame {
                    guard_just_pressed: !vanished,
                    ..PlayerInputFrame::NEUTRAL
                },
            });
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::Vanished {
                        defender: FighterSlot::P2,
                        behind: FighterSlot::P1
                    }
                )
            }) {
                vanished = true;
                break;
            }
        }
        assert!(vanished);
        assert!(sim.p2().vanish_cooldown_ticks > 0);
        assert_eq!(sim.p2().energy, STARTING_ENERGY - VANISH_ENERGY_COST);
        assert_eq!(sim.p2().hp, DEFAULT_MAX_HP);
    }

    #[test]
    fn simultaneous_strikes_trigger_symmetric_clash_with_zero_damage() {
        let mut sim = close_range_duel();
        let both_light = DualInputFrame {
            p1: PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        };
        let _ = sim.step(both_light);

        let mut clashed = false;
        for _ in 0..10 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if evs.contains(&CombatEvent::Clashed) {
                clashed = true;
                break;
            }
        }
        assert!(clashed);
        assert_eq!(sim.p1().hp, DEFAULT_MAX_HP);
        assert_eq!(sim.p2().hp, DEFAULT_MAX_HP);
    }

    #[test]
    fn frame_meter_records_startup_active_recovery_and_advantage() {
        let mut sim = close_range_duel();
        let _ = sim.step(p1_tap_light());
        let mut saw_startup = false;
        let mut saw_hitstop = false;
        for _ in 0..25 {
            let _ = sim.step(DualInputFrame::NEUTRAL);
            let track = sim.frame_meter().p1.ordered();
            let newest = track[FRAME_METER_LEN - 1];
            if newest == FrameStateKind::Startup {
                saw_startup = true;
            }
            if newest == FrameStateKind::Hitstop {
                saw_hitstop = true;
            }
        }
        assert!(saw_startup);
        assert!(saw_hitstop);

        let mut adv_sim = close_range_duel();
        let _ = adv_sim.step(p1_tap_light());
        for _ in 0..12 {
            let evs = adv_sim.step(DualInputFrame::NEUTRAL);
            if evs
                .iter()
                .any(|e| matches!(e, CombatEvent::HitLanded { .. }))
            {
                break;
            }
        }
        let adv = adv_sim.frame_meter().p1_advantage;
        assert!(
            matches!(adv, Some(v) if v > 0),
            "Rush1 should be plus on hit, got {adv:?}"
        );
    }

    // --- Stage 1.3 Energy, Critical Flash & Asymmetric Kit Tests ---

    #[test]
    fn energy_charging_accumulates_and_caps_at_max_energy() {
        let mut sim = ArenaSimulation::default_duel();
        let hold_charge = DualInputFrame {
            p1: PlayerInputFrame {
                charge_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        };
        step_n(&mut sim, 10, hold_charge);
        assert!(matches!(
            sim.p1().action,
            ActionState::ChargingEnergy { .. }
        ));
        assert_eq!(
            sim.p1().energy,
            STARTING_ENERGY + ENERGY_CHARGE_PER_TICK * 10
        );
        step_n(&mut sim, 200, hold_charge);
        assert_eq!(sim.p1().energy, MAX_ENERGY);
    }

    #[test]
    fn vanish_consumes_energy_and_fails_when_energy_is_insufficient() {
        let mut sim = close_range_duel();
        // Spend P2 energy via RepulsorBlast (280) while P1 blocks -> leaves P2 with 20 < 150 CE.
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame {
                charge_down: true,
                heavy_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        });
        assert_eq!(sim.p2().energy, STARTING_ENERGY - 280);
        // Wait for projectile block & P2 recovery while P1 holds guard.
        step_n(
            &mut sim,
            45,
            DualInputFrame {
                p1: PlayerInputFrame {
                    guard_down: true,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame::NEUTRAL,
            },
        );

        // Release guard so P1 returns to neutral GroundedFree before attacking.
        step_n(&mut sim, 2, DualInputFrame::NEUTRAL);

        let _ = sim.step(p1_tap_light());
        step_n(&mut sim, 4, DualInputFrame::NEUTRAL);
        let mut took_hit = false;
        let mut vanished = false;
        for _ in 0..4 {
            let evs = sim.step(DualInputFrame {
                p1: PlayerInputFrame::NEUTRAL,
                p2: PlayerInputFrame {
                    guard_just_pressed: true,
                    ..PlayerInputFrame::NEUTRAL
                },
            });
            if evs
                .iter()
                .any(|e| matches!(e, CombatEvent::Vanished { .. }))
            {
                vanished = true;
            }
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::HitLanded {
                        defender: FighterSlot::P2,
                        ..
                    }
                )
            }) {
                took_hit = true;
                break;
            }
        }
        assert!(!vanished);
        assert!(
            took_hit,
            "dist={}, p1={:?}, p2={:?}, p2_ce={}",
            sim.horizontal_distance(),
            sim.p1().action,
            sim.p2().action,
            sim.p2().energy
        );
    }

    #[test]
    fn critical_flash_triggers_in_just_frame_window_and_activates_awakened_zone() {
        let mut sim = close_range_duel();
        // Enter ChargingHeavy (charge_ticks = 1), hold 19 more ticks -> charge_ticks = 20 (inside 20..=22).
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                heavy_just_pressed: true,
                heavy_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        step_n(
            &mut sim,
            19,
            DualInputFrame {
                p1: PlayerInputFrame {
                    heavy_down: true,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame::NEUTRAL,
            },
        );
        // Release Heavy on tick 20 -> Critical Flash!
        let mut flashed = false;
        for _ in 0..25 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::CriticalFlash {
                        attacker: FighterSlot::P1,
                        damage: CRITICAL_FLASH_DAMAGE,
                        ..
                    }
                )
            }) {
                flashed = true;
                break;
            }
        }
        assert!(flashed);
        assert_eq!(sim.p2().hp, DEFAULT_MAX_HP - CRITICAL_FLASH_DAMAGE);
        assert_eq!(sim.p1().awakened_ticks, AWAKENED_DURATION_TICKS);
        assert!(sim.p1().energy > STARTING_ENERGY);
    }

    #[test]
    fn awakened_zone_discounts_technique_cost_and_boosts_energy_gain() {
        assert_eq!(effective_energy_cost(200, false), 200);
        assert_eq!(effective_energy_cost(200, true), 160);
        assert_eq!(scale_energy_gain(40, false), 40);
        assert_eq!(scale_energy_gain(40, true), 50);
    }

    #[test]
    fn brawler_divergent_palm_plants_delayed_echo_that_detonates_after_12_ticks() {
        let mut sim = close_range_with(
            FighterArchetype::VesselBrawler,
            FighterArchetype::ArcaneZoner,
        );
        let evs = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                charge_down: true,
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert!(evs.iter().any(|e| {
            matches!(
                e,
                CombatEvent::TechniqueUsed {
                    move_id: MoveId::DivergentPalm,
                    energy_spent: 200,
                    ..
                }
            )
        }));
        assert_eq!(sim.p1().energy, STARTING_ENERGY - 200);

        let mut detonated = false;
        for _ in 0..45 {
            let step_evs = sim.step(DualInputFrame::NEUTRAL);
            if step_evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::DelayedDetonation {
                        attacker: FighterSlot::P1,
                        defender: FighterSlot::P2,
                        damage: ECHO_DAMAGE,
                        blocked: false,
                    }
                )
            }) {
                detonated = true;
                break;
            }
        }
        assert!(detonated);
        assert_eq!(sim.p2().hp, DEFAULT_MAX_HP - (50 + ECHO_DAMAGE));
    }

    #[test]
    fn brawler_shockwave_slam_armors_through_jab_and_hits_radially() {
        let mut sim = close_range_with(
            FighterArchetype::VesselBrawler,
            FighterArchetype::VesselBrawler,
        );
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                charge_down: true,
                heavy_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert_eq!(current_move(sim.p1()), Some(MoveId::ShockwaveSlam));

        // P2 jabs P1 during ShockwaveSlam startup armor window.
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame::NEUTRAL,
            p2: PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        });
        let mut p1_still_armored = false;
        let mut slam_hit = false;
        for _ in 0..25 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::HitLanded {
                        attacker: FighterSlot::P2,
                        defender: FighterSlot::P1,
                        ..
                    }
                )
            }) {
                assert_eq!(current_move(sim.p1()), Some(MoveId::ShockwaveSlam));
                p1_still_armored = true;
            }
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::HitLanded {
                        attacker: FighterSlot::P1,
                        move_id: MoveId::ShockwaveSlam,
                        ..
                    }
                )
            }) {
                slam_hit = true;
                break;
            }
        }
        assert!(p1_still_armored);
        assert!(slam_hit);
        assert!(sim.p1().hp > DEFAULT_MAX_HP - 45);
    }

    #[test]
    fn zoner_gravity_pull_orb_spawns_projectile_and_pulls_distant_target_closer() {
        let mut sim = ArenaSimulation::default_duel();
        sim.set_archetypes(
            FighterArchetype::ArcaneZoner,
            FighterArchetype::VesselBrawler,
        );
        let initial_dist = sim.horizontal_distance();
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                charge_down: true,
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert_eq!(current_move(sim.p1()), Some(MoveId::GravityPullOrb));

        let mut spawned = false;
        let mut pulled_hit = false;
        for _ in 0..60 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if !sim.projectiles().is_empty() {
                spawned = true;
            }
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::HitLanded {
                        move_id: MoveId::GravityPullOrb,
                        ..
                    }
                )
            }) {
                pulled_hit = true;
            }
        }
        assert!(spawned);
        assert!(pulled_hit);
        assert!(sim.horizontal_distance() < initial_dist - 1.5);
    }

    #[test]
    fn zoner_repulsor_blast_knocks_back_and_triggers_arena_wall_slam() {
        let mut sim = ArenaSimulation::default_duel();
        sim.set_archetypes(
            FighterArchetype::ArcaneZoner,
            FighterArchetype::VesselBrawler,
        );
        // Back P2 up near the arena wall first.
        step_n(
            &mut sim,
            180,
            DualInputFrame {
                p1: PlayerInputFrame::NEUTRAL,
                p2: PlayerInputFrame {
                    movement: LockOnMoveInput {
                        forward: -1.0,
                        strafe: 0.0,
                    },
                    ..PlayerInputFrame::NEUTRAL
                },
            },
        );
        // Close P1 slightly with walk so projectile reaches wall-adjacent P2 fast.
        step_n(&mut sim, 60, p1_move(1.0, 0.0));
        // Fire RepulsorBlast.
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                charge_down: true,
                heavy_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        let mut wall_slammed = false;
        for _ in 0..90 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if evs.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::WallSlam {
                        victim: FighterSlot::P2,
                        damage: WALL_SLAM_BONUS_DAMAGE
                    }
                )
            }) {
                wall_slammed = true;
                break;
            }
        }
        assert!(wall_slammed);
    }

    #[test]
    fn opposing_projectiles_clash_and_annihilate_in_midair() {
        let mut sim = ArenaSimulation::default_duel();
        sim.set_archetypes(FighterArchetype::ArcaneZoner, FighterArchetype::ArcaneZoner);
        let both_orb = DualInputFrame {
            p1: PlayerInputFrame {
                charge_down: true,
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame {
                charge_down: true,
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        };
        let _ = sim.step(both_orb);
        let mut clashed = false;
        for _ in 0..45 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if evs.contains(&CombatEvent::Clashed) {
                clashed = true;
                break;
            }
        }
        assert!(clashed);
        assert!(sim.projectiles().is_empty());
        assert_eq!(sim.p1().hp, DEFAULT_MAX_HP);
        assert_eq!(sim.p2().hp, DEFAULT_MAX_HP);
    }

    #[test]
    fn rush_cancels_into_bt3_charge_plus_button_technique_on_hit() {
        let mut sim = close_range_with(
            FighterArchetype::VesselBrawler,
            FighterArchetype::ArcaneZoner,
        );
        let _ = sim.step(p1_tap_light());
        // Wait until Rush1 hits and exits hitstop.
        for _ in 0..12 {
            let evs = sim.step(DualInputFrame::NEUTRAL);
            if evs
                .iter()
                .any(|e| matches!(e, CombatEvent::HitLanded { .. }))
            {
                break;
            }
        }
        while sim.p1().hitstop_ticks > 0 {
            let _ = sim.step(DualInputFrame::NEUTRAL);
        }
        // Cancel Rush1 directly into DivergentPalm via Charge + Light!
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                charge_down: true,
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert_eq!(current_move(sim.p1()), Some(MoveId::DivergentPalm));
    }
}
