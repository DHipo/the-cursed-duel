use combat_core::*;

use crate::common::*;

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
    assert_eq!(sim_tap.p2().hp, sim_tap.p2().stats().max_hp);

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
    assert_eq!(sim_charge.p2().hp, sim_charge.p2().stats().max_hp - 175);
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

    let energy_before = sim.p2().energy;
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
    assert_eq!(sim.p2().energy, energy_before - VANISH_ENERGY_COST);
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp);
}

// --- Stage 1.3 Energy, Perfect Hit & Asymmetric Kit Tests ---

#[test]
fn vanish_consumes_energy_and_fails_when_energy_is_insufficient() {
    let mut sim = close_range_duel();
    let energy_before = sim.p2().energy;
    // Spend P2 energy via RepulsorBlast (280) while P1 blocks -> leaves P2 below 150 energy.
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            guard_down: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame {
            technique_down: true,
            heavy_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    });
    assert_eq!(sim.p2().energy, energy_before - 280);
    // Wait for projectile block & P2 recovery while P1 holds guard.
    step_n(
        &mut sim,
        90,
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
fn blocking_a_melee_hit_rewards_the_defender_with_energy() {
    let mut sim = close_range_duel();
    let guard = PlayerInputFrame {
        guard_down: true,
        ..PlayerInputFrame::NEUTRAL
    };
    let mut before = sim.p2().energy;
    let mut inputs = p1_tap_light();
    inputs.p2 = guard;
    for _ in 0..20 {
        let evs = sim.step(inputs);
        inputs.p1 = PlayerInputFrame::NEUTRAL;
        if evs
            .iter()
            .any(|e| matches!(e, CombatEvent::AttackBlocked { .. }))
        {
            assert!(sim.p2().energy >= before + 15);
            return;
        }
        before = sim.p2().energy;
    }
    unreachable!("jab was never blocked");
}
