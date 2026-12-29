use combat_core::*;

use crate::common::*;

#[test]
fn brawler_echo_slab_plants_delayed_echo_that_detonates_after_12_ticks() {
    let mut sim = close_range_with(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let energy_before = sim.p1().energy;
    let evs = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    assert!(evs.iter().any(|e| {
        matches!(
            e,
            CombatEvent::TechniqueUsed {
                move_id: MoveId::EchoSlab,
                energy_spent: 200,
                ..
            }
        )
    }));
    assert_eq!(sim.p1().energy, energy_before - 200);
    finish_cast(&mut sim);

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
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - (50 + ECHO_DAMAGE));
}

#[test]
fn brawler_shockwave_slam_armors_through_jab_and_hits_radially() {
    let mut sim = close_range_with(
        FighterArchetype::VesselBrawler,
        FighterArchetype::VesselBrawler,
    );
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            technique_down: true,
            heavy_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    finish_cast(&mut sim);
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
    assert!(sim.p1().hp > sim.p1().stats().max_hp - 45);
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
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    finish_cast(&mut sim);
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
            technique_down: true,
            heavy_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    finish_cast(&mut sim);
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
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame {
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    };
    let _ = sim.step(both_orb);
    finish_cast(&mut sim);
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
    assert_eq!(sim.p1().hp, sim.p1().stats().max_hp);
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp);
}

#[test]
fn rush_cancels_into_instant_technique_on_hit() {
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
    // Cancel Rush1 directly into EchoSlab without casting.
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    assert_eq!(current_move(sim.p1()), Some(MoveId::EchoSlab));
}

fn plain_light_technique(arch: FighterArchetype) -> MoveId {
    match fighter_spec(arch)
        .ground_techniques
        .iter()
        .find(|r| r.direction.is_none() && r.button == ButtonMask::LIGHT)
    {
        Some(route) => route.move_id,
        None => unreachable!("{arch:?} has no plain Light technique"),
    }
}

fn press_technique_route(route: TechniqueRoute) -> PlayerInputFrame {
    let (forward, strafe) = match route.direction.unwrap_or(RelDir::Neutral) {
        RelDir::Neutral => (0.0, 0.0),
        RelDir::Toward => (1.0, 0.0),
        RelDir::Away => (-1.0, 0.0),
        RelDir::Left => (0.0, -1.0),
        RelDir::Right => (0.0, 1.0),
    };
    PlayerInputFrame {
        movement: LockOnMoveInput { forward, strafe },
        technique_down: true,
        light_just_pressed: route.button.contains(ButtonMask::LIGHT),
        heavy_just_pressed: route.button.contains(ButtonMask::HEAVY),
        heavy_down: route.button.contains(ButtonMask::HEAVY),
        ..PlayerInputFrame::NEUTRAL
    }
}

#[test]
fn technique_tapped_during_hitstop_still_comes_out() {
    for arch in FighterArchetype::ALL {
        for &route in fighter_spec(arch).ground_techniques {
            let expected_move = route.move_id;
            let press = press_technique_route(route);
            let mut sim = land_rush1_into_hitstop(arch, FighterArchetype::ArcaneZoner);
            let mut events = Vec::new();
            events.extend(sim.step(p1_only(press)).iter());
            while sim.p1().hitstop_ticks > 0 {
                events.extend(sim.step(DualInputFrame::NEUTRAL).iter());
            }
            events.extend(sim.step(DualInputFrame::NEUTRAL).iter());

            let used_expected = events.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::TechniqueUsed {
                        attacker: FighterSlot::P1,
                        move_id,
                        ..
                    } if *move_id == expected_move
                )
            });
            let started_rush2 = events.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::MoveStarted {
                        attacker: FighterSlot::P1,
                        move_id: MoveId::Rush2,
                        ..
                    }
                )
            });
            assert!(
                used_expected,
                "{arch:?} {route:?}: expected TechniqueUsed({expected_move:?}), current move {:?}, events {events:?}",
                current_move(sim.p1())
            );
            assert!(
                !started_rush2,
                "{arch:?} {route:?}: Rush2 started instead of {expected_move:?}"
            );
        }
    }
}

#[test]
fn plain_press_during_hitstop_still_chains_the_rush() {
    for arch in FighterArchetype::ALL {
        let mut sim = land_rush1_into_hitstop(arch, FighterArchetype::ArcaneZoner);
        let mut events = Vec::new();
        events.extend(sim.step(p1_tap_light()).iter());
        while sim.p1().hitstop_ticks > 0 {
            events.extend(sim.step(DualInputFrame::NEUTRAL).iter());
        }
        events.extend(sim.step(DualInputFrame::NEUTRAL).iter());

        assert_eq!(
            current_move(sim.p1()),
            Some(MoveId::Rush2),
            "{arch:?}: expected plain Light during hitstop to chain into Rush2"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, CombatEvent::TechniqueUsed { .. })),
            "{arch:?}: plain Light unexpectedly triggered a technique"
        );
    }
}

#[test]
fn technique_modifier_pressed_after_the_button_still_counts() {
    for arch in FighterArchetype::ALL {
        let expected_move = plain_light_technique(arch);
        let mut sim = land_rush1_into_hitstop(arch, FighterArchetype::ArcaneZoner);
        let hold_tech = p1_only(PlayerInputFrame {
            technique_down: true,
            ..PlayerInputFrame::NEUTRAL
        });
        let mut events = Vec::new();
        events.extend(sim.step(p1_tap_light()).iter());
        while sim.p1().hitstop_ticks > 0 {
            events.extend(sim.step(hold_tech).iter());
        }
        events.extend(sim.step(hold_tech).iter());

        assert!(
            events.iter().any(|e| matches!(
                e,
                CombatEvent::TechniqueUsed {
                    attacker: FighterSlot::P1,
                    move_id,
                    ..
                } if *move_id == expected_move
            )),
            "{arch:?}: expected {expected_move:?} when technique modifier is held after Light, got {:?}",
            current_move(sim.p1())
        );
    }
}

#[test]
fn one_buffered_technique_press_is_used_once() {
    for arch in FighterArchetype::ALL {
        let expected_move = plain_light_technique(arch);
        let mut sim = land_rush1_into_hitstop(arch, FighterArchetype::ArcaneZoner);
        let tap_primary = p1_only(PlayerInputFrame {
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        });
        let mut events = Vec::new();
        events.extend(sim.step(tap_primary).iter());
        while sim.p1().hitstop_ticks > 0 {
            events.extend(sim.step(DualInputFrame::NEUTRAL).iter());
        }
        events.extend(sim.step(DualInputFrame::NEUTRAL).iter());

        let tech_count = events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    CombatEvent::TechniqueUsed {
                        attacker: FighterSlot::P1,
                        move_id,
                        ..
                    } if *move_id == expected_move
                )
            })
            .count();
        assert_eq!(
            tech_count,
            1,
            "{arch:?}: expected exactly one TechniqueUsed({expected_move:?}), current move {:?}",
            current_move(sim.p1())
        );
        assert!(
            !sim.p1().input_buffer.has_unconsumed_press(
                sim.tick().0,
                COMBO_BUFFER_WINDOW,
                ButtonMask::LIGHT,
                None,
            ),
            "{arch:?}: buffered Light press was not consumed by the technique"
        );

        let mut follow_up_events = Vec::new();
        for _ in 0..40 {
            follow_up_events.extend(sim.step(DualInputFrame::NEUTRAL).iter());
        }
        assert!(
            !follow_up_events.iter().any(|e| matches!(
                e,
                CombatEvent::TechniqueUsed {
                    attacker: FighterSlot::P1,
                    ..
                } | CombatEvent::MoveStarted {
                    attacker: FighterSlot::P1,
                    ..
                } | CombatEvent::InsufficientEnergy {
                    fighter: FighterSlot::P1,
                    ..
                }
            )),
            "{arch:?}: a single buffered technique press triggered a second action: {follow_up_events:?}"
        );
        assert_eq!(
            sim.p1().action,
            ActionState::Locomotion(LocomotionState::GroundedFree)
        );
    }
}

#[test]
fn technique_press_in_the_air_is_a_normal_air_attack() {
    let cases = [
        (
            PlayerInputFrame {
                technique_down: true,
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            MoveId::AirRush1,
        ),
        (
            PlayerInputFrame {
                technique_down: true,
                heavy_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            MoveId::AirSmashDown,
        ),
    ];

    for (air_press, expected_move) in cases {
        let mut sim = ArenaSimulation::default_duel();
        let _ = sim.step(p1_only(PlayerInputFrame {
            jump_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        }));
        assert!(matches!(
            sim.p1().action,
            ActionState::Locomotion(LocomotionState::Airborne { .. })
        ));
        let evs = sim.step(p1_only(air_press));
        assert_eq!(current_move(sim.p1()), Some(expected_move));
        assert!(evs.iter().any(|e| matches!(
            e,
            CombatEvent::MoveStarted {
                attacker: FighterSlot::P1,
                move_id,
                ..
            } if move_id == expected_move
        )));
        assert!(
            !evs.iter()
                .any(|e| matches!(e, CombatEvent::TechniqueUsed { .. }))
        );
    }
}

#[test]
fn technique_tapped_during_recovery_casts_when_free() {
    for arch in FighterArchetype::ALL {
        let expected_move = plain_light_technique(arch);
        let mut sim = ArenaSimulation::default_duel();
        sim.set_archetypes(arch, FighterArchetype::ArcaneZoner);
        // Sidestep into DashRecovery, then tap technique + Light inside COMBO_BUFFER_WINDOW.
        let _ = sim.step(p1_only(PlayerInputFrame {
            movement: LockOnMoveInput {
                forward: -1.0,
                strafe: 0.0,
            },
            dash_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        }));
        for _ in 0..20 {
            if matches!(
                sim.p1().action,
                ActionState::Locomotion(LocomotionState::DashRecovery { ticks_left })
                    if ticks_left < COMBO_BUFFER_WINDOW
            ) {
                break;
            }
            let _ = sim.step(DualInputFrame::NEUTRAL);
        }
        assert!(
            matches!(
                sim.p1().action,
                ActionState::Locomotion(LocomotionState::DashRecovery { ticks_left })
                    if ticks_left < COMBO_BUFFER_WINDOW
            ),
            "{arch:?}: failed to reach DashRecovery within COMBO_BUFFER_WINDOW"
        );

        let _ = sim.step(p1_only(PlayerInputFrame {
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        }));
        while matches!(
            sim.p1().action,
            ActionState::Locomotion(LocomotionState::DashRecovery { .. })
        ) {
            let _ = sim.step(DualInputFrame::NEUTRAL);
        }
        let evs = sim.step(DualInputFrame::NEUTRAL);

        assert!(
            matches!(
                sim.p1().action,
                ActionState::Casting { move_id, .. } if move_id == expected_move
            ),
            "{arch:?}: expected ActionState::Casting({expected_move:?}), got {:?}",
            sim.p1().action
        );
        assert!(evs.iter().any(|e| matches!(
            e,
            CombatEvent::TechniqueUsed {
                attacker: FighterSlot::P1,
                move_id,
                ..
            } if move_id == expected_move
        )));
    }
}
