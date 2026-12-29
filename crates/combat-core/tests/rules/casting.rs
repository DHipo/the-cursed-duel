use combat_core::*;

use crate::common::*;

const PRIMARY: PlayerInputFrame = PlayerInputFrame {
    technique_down: true,
    light_just_pressed: true,
    ..PlayerInputFrame::NEUTRAL
};

/// Casts P1's primary technique, pressing each `(cast_tick, key)`, and returns the power
/// it was released with plus the number of ticks spent casting.
fn cast_primary(
    arch: FighterArchetype,
    presses: &[(u16, BoostKeys)],
) -> (ArenaSimulation, CastPower, u16) {
    let mut sim = ArenaSimulation::default_duel();
    sim.set_archetypes(arch, FighterArchetype::VesselBrawler);
    let _ = sim.step(p1_only(PRIMARY));
    let mut tick = 1;
    while matches!(sim.p1().action, ActionState::Casting { .. }) {
        tick += 1;
        let boost_just_pressed = presses
            .iter()
            .find(|(t, _)| *t == tick)
            .map_or(BoostKeys::NONE, |(_, key)| *key);
        let _ = sim.step(p1_only(PlayerInputFrame {
            boost_just_pressed,
            ..PlayerInputFrame::NEUTRAL
        }));
    }
    let ActionState::Attacking { power, .. } = sim.p1().action else {
        unreachable!("cast did not release: {:?}", sim.p1().action);
    };
    (sim, power, tick)
}

const FIRST: u16 = BOOST_WINDOWS[0].start;

const SECOND: u16 = BOOST_WINDOWS[1].start;

#[test]
fn unboosted_cast_releases_at_base_power_after_the_full_cast() {
    let (_, power, ticks) = cast_primary(FighterArchetype::ArcaneZoner, &[]);
    assert_eq!(power, CastPower::Base);
    assert_eq!(ticks, CAST_TICKS + 1);
}

#[test]
fn caster_keeps_walking_while_casting() {
    let mut sim = ArenaSimulation::default_duel();
    let _ = sim.step(p1_only(PRIMARY));
    let start = sim.horizontal_distance();
    step_n(&mut sim, 10, p1_move(1.0, 0.0));
    assert!(matches!(sim.p1().action, ActionState::Casting { .. }));
    assert!(sim.horizontal_distance() < start - 0.3);
}

#[test]
fn each_fighter_boosts_with_its_own_key_sequence() {
    for arch in [
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    ] {
        let [first, second] = arch.boost_sequence();
        let (_, power, _) = cast_primary(arch, &[(FIRST, first)]);
        assert_eq!(power, CastPower::Boosted);

        let (_, power, ticks) = cast_primary(arch, &[(FIRST, first), (SECOND, second)]);
        assert_eq!(power, CastPower::Full);
        assert_eq!(ticks, SECOND, "a completed sequence releases immediately");
    }
    assert_ne!(
        FighterArchetype::VesselBrawler.boost_sequence(),
        FighterArchetype::ArcaneZoner.boost_sequence()
    );
}

#[test]
fn wrong_boost_key_locks_the_current_power() {
    let arch = FighterArchetype::ArcaneZoner;
    let [first, second] = arch.boost_sequence();
    let (_, power, _) = cast_primary(arch, &[(FIRST, second), (FIRST + 1, first)]);
    assert_eq!(power, CastPower::Base);
    let (_, power, _) = cast_primary(
        arch,
        &[(FIRST, first), (SECOND, first), (SECOND + 1, second)],
    );
    assert_eq!(power, CastPower::Boosted);
}

#[test]
fn boost_key_pressed_before_its_window_locks_the_cast() {
    let arch = FighterArchetype::ArcaneZoner;
    let [first, _] = arch.boost_sequence();
    let (_, power, _) = cast_primary(arch, &[(FIRST - 1, first), (FIRST, first)]);
    assert_eq!(power, CastPower::Base);
}

#[test]
fn getting_hit_interrupts_the_cast() {
    let mut sim = close_range_duel();
    let mut inputs = p1_only(PRIMARY);
    inputs.p2.light_just_pressed = true;
    let _ = sim.step(inputs);
    step_n(&mut sim, 12, DualInputFrame::NEUTRAL);
    assert!(matches!(sim.p1().action, ActionState::Hitstun { .. }));
    assert!(sim.projectiles().is_empty());
}

#[test]
fn full_power_scales_projectile_damage_and_size() {
    let arch = FighterArchetype::ArcaneZoner;
    let [first, second] = arch.boost_sequence();
    let (mut sim, _, _) = cast_primary(arch, &[(FIRST, first), (SECOND, second)]);
    let mut radius = 0.0;
    for _ in 0..60 {
        let _ = sim.step(DualInputFrame::NEUTRAL);
        if let Some(proj) = sim.projectiles().iter().next() {
            radius = proj.radius;
        }
    }
    assert!(radius > projectile_spec(ProjectileKind::GravityPull).radius);
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - 120);
}

#[test]
fn power_scales_melee_technique_damage() {
    let mut sim = close_range_duel();
    let [first, _] = FighterArchetype::VesselBrawler.boost_sequence();
    let _ = sim.step(p1_only(PlayerInputFrame {
        technique_down: true,
        heavy_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    step_n(&mut sim, usize::from(FIRST) - 2, DualInputFrame::NEUTRAL);
    let _ = sim.step(p1_only(PlayerInputFrame {
        boost_just_pressed: first,
        ..PlayerInputFrame::NEUTRAL
    }));
    step_n(&mut sim, 60, DualInputFrame::NEUTRAL);
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - 168);
}

#[test]
fn expected_boost_matches_last_accepted_tick_of_each_window() {
    let arch = FighterArchetype::ArcaneZoner;
    let [first, second] = arch.boost_sequence();

    let mut unboosted = ArenaSimulation::default_duel();
    unboosted.set_archetypes(arch, FighterArchetype::VesselBrawler);
    let _ = unboosted.step(p1_only(PRIMARY));
    step_n(
        &mut unboosted,
        usize::from(BOOST_WINDOWS[0].end) - 2,
        DualInputFrame::NEUTRAL,
    );
    assert_eq!(unboosted.p1().expected_boost(), Some(first));
    let _ = unboosted.step(DualInputFrame::NEUTRAL);
    assert_eq!(unboosted.p1().expected_boost(), None);

    let mut sim = ArenaSimulation::default_duel();
    sim.set_archetypes(arch, FighterArchetype::VesselBrawler);
    let _ = sim.step(p1_only(PRIMARY));
    let mut missed = false;
    while let ActionState::Casting { tick, .. } = sim.p1().action {
        let boost_just_pressed = if tick == BOOST_WINDOWS[0].end - 1 {
            assert_eq!(sim.p1().expected_boost(), Some(first));
            first
        } else if tick == BOOST_WINDOWS[1].end - 1 {
            assert_eq!(sim.p1().expected_boost(), Some(second));
            second
        } else {
            BoostKeys::NONE
        };
        let evs = sim.step(p1_only(PlayerInputFrame {
            boost_just_pressed,
            ..PlayerInputFrame::NEUTRAL
        }));
        if evs
            .iter()
            .any(|e| matches!(e, CombatEvent::BoostMissed { .. }))
        {
            missed = true;
        }
    }
    assert!(!missed);
    assert!(matches!(
        sim.p1().action,
        ActionState::Attacking {
            power: CastPower::Full,
            ..
        }
    ));
}

#[test]
fn full_power_echo_slab_scales_both_impact_and_delayed_echo_damage() {
    let mut sim = close_range_with(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let [first, second] = FighterArchetype::VesselBrawler.boost_sequence();
    let _ = sim.step(p1_only(PRIMARY));
    let mut tick = 1;
    while matches!(sim.p1().action, ActionState::Casting { .. }) {
        tick += 1;
        let boost_just_pressed = if tick == FIRST {
            first
        } else if tick == SECOND {
            second
        } else {
            BoostKeys::NONE
        };
        let _ = sim.step(p1_only(PlayerInputFrame {
            boost_just_pressed,
            ..PlayerInputFrame::NEUTRAL
        }));
    }
    step_n(&mut sim, 60, DualInputFrame::NEUTRAL);
    assert_eq!(sim.p2().hp, sim.p2().stats().max_hp - (80 + 96));
}
