use combat_core::*;

use crate::common::*;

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
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - (45 + 55 + 70 + 110));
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
    assert_eq!(sim.p1().hp, sim.p1().stats().max_hp);
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp);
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
