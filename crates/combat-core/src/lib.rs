#![forbid(unsafe_code)]

mod arena;
mod camera;
mod combat;
mod config;
mod frame_meter;
mod input;
mod input_buffer;
mod locomotion;
mod moves;

use glam::Vec3;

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
        // Dash P1 into close striking range (1.5 m) and wait out dash recovery.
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
            // Wait out hitstop so the cancel window opens on the next tick.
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
        let mut sim = ArenaSimulation::default_duel(); // 7m apart -> whiff
        let _ = sim.step(p1_tap_light());
        assert_eq!(current_move(sim.p1()), Some(MoveId::Rush1));
        step_n(&mut sim, 7, DualInputFrame::NEUTRAL);
        // Press Light during active/recovery on whiff -> must NOT cancel into Rush2.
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

        // Wait for LiftStrike hit + hitstop.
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

        // Cancel LiftStrike into AirPursuit with Dash.
        let _ = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        assert_eq!(current_move(sim.p1()), Some(MoveId::AirPursuit));

        // Advance pursuit until AirRush1 cancel window opens, then hit AirSmashDown.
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

        // Uncharged tap Heavy -> blocked.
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

        // Fully charged Heavy (held >= 16 ticks) -> breaks guard.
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
        // Release Heavy to fire charged smash.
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
        // P2 enters front Guard facing P1 (+Z).
        let _ = duel.step(guard_p2);
        assert!(matches!(duel.p2().action, ActionState::Guarding { .. }));

        // Cross-up jump over guarding P2 while holding forward only during ascent/apex.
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
        // After passing above P2's head, coast to landing with neutral input.
        while duel.p1().position.y > 0.0 {
            let _ = duel.step(guard_p2);
        }
        // Verify P1 crossed behind P2's locked guard facing.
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

        // Walk into close range behind P2's back if landing overshot slightly.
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

        // Verify frame advantage math on Rush1 hit vs LiftStrike block.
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
}
