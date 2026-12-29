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
    assert_eq!(sim.p1().hp, DEFAULT_MAX_HP);
    assert_eq!(sim.p2().hp, DEFAULT_MAX_HP);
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
