use combat_core::*;

use crate::common::*;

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
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - CRITICAL_FLASH_DAMAGE);
    assert_eq!(
        sim.p1().effect_ticks_left(EffectId::Zone),
        Some(effect_spec(EffectId::Zone).duration_ticks)
    );
    assert!(sim.p1().energy > sim.p1().stats().starting_energy);
}

// --- Stage 1.4 Timed Critical Flash, Combat Energy & Casting Tests ---

/// Steps a jab from close range, pressing Light again `lead` ticks before impact.
/// `None` never presses again. Returns the simulation right after the impact tick.
fn jab_with_follow_up_press(mut sim: ArenaSimulation, lead: Option<usize>) -> ArenaSimulation {
    let _ = sim.step(p1_tap_light());
    let hp_before = sim.p2().hp;
    let mut probe = sim.clone();
    let mut impact = 0;
    while probe.p2().hp == hp_before {
        impact += 1;
        assert!(impact < 30, "jab never connected");
        let _ = probe.step(DualInputFrame::NEUTRAL);
    }
    for t in 1..=impact {
        let press = lead.is_some_and(|l| t + l == impact);
        let _ = sim.step(if press {
            p1_tap_light()
        } else {
            DualInputFrame::NEUTRAL
        });
    }
    sim
}

#[test]
fn normal_hit_becomes_critical_flash_when_pressed_on_impact() {
    for lead in 0..3 {
        let sim = jab_with_follow_up_press(close_range_duel(), Some(lead));
        assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - 90, "lead={lead}");
        assert_eq!(
            sim.p1().effect_ticks_left(EffectId::Zone),
            Some(effect_spec(EffectId::Zone).duration_ticks)
        );
    }
}

#[test]
fn follow_up_press_outside_flash_window_is_a_normal_hit() {
    let sim = jab_with_follow_up_press(close_range_duel(), Some(3));
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - 45);
    assert_eq!(sim.p1().effect_ticks_left(EffectId::Zone), None);
}

#[test]
fn mashing_during_startup_forfeits_the_critical_flash() {
    let mut sim = close_range_duel();
    let max_hp = sim.p2().stats().max_hp;
    while sim.p2().hp == max_hp {
        let _ = sim.step(p1_tap_light());
    }
    assert_eq!(sim.p2().hp, max_hp - 45);
}

#[test]
fn landing_a_critical_flash_widens_the_next_window() {
    let mut sim = jab_with_follow_up_press(close_range_duel(), Some(0));
    step_n(&mut sim, 90, DualInputFrame::NEUTRAL);
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            dash_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    step_n(&mut sim, 40, DualInputFrame::NEUTRAL);
    let hp = sim.p2().hp;
    let sim = jab_with_follow_up_press(sim, Some(4));
    assert_eq!(sim.p2().hp, hp - 90);
}

#[test]
fn timed_critical_flash_press_does_not_auto_cancel_into_rush2() {
    let mut sim = jab_with_follow_up_press(close_range_duel(), Some(0));
    let mut canceled_to_rush2 = false;
    for _ in 0..45 {
        let evs = sim.step(DualInputFrame::NEUTRAL);
        if evs.iter().any(|e| {
            matches!(
                e,
                CombatEvent::MoveStarted {
                    move_id: MoveId::Rush2,
                    ..
                }
            )
        }) {
            canceled_to_rush2 = true;
        }
    }
    assert!(!canceled_to_rush2);
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - 90);
}
