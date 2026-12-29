use super::*;
use crate::archetype::MAX_ENERGY;
use crate::casting::CastProgress;
use crate::combat::{CombatEvent, CombatEvents};
use crate::input::DualInputFrame;
use crate::match_flow::MatchPhase;
use crate::moves::DEFAULT_MAX_HP;

const LEVELS: [AiLevel; 3] = [AiLevel::Easy, AiLevel::Normal, AiLevel::Hard];
const BRAWLER: FighterArchetype = FighterArchetype::VesselBrawler;
const ZONER: FighterArchetype = FighterArchetype::ArcaneZoner;
const MATCHUPS: [(FighterArchetype, FighterArchetype); 4] = [
    (BRAWLER, ZONER),
    (ZONER, BRAWLER),
    (BRAWLER, BRAWLER),
    (ZONER, ZONER),
];

fn arena(p1: FighterArchetype, p2: FighterArchetype) -> ArenaSimulation {
    let mut sim = ArenaSimulation::default_duel();
    sim.set_archetypes(p1, p2);
    sim
}

/// Runs the AI as P2 against a scripted P1.
fn step_against(
    sim: &mut ArenaSimulation,
    brain: &mut AiBrain,
    p1: PlayerInputFrame,
) -> (PlayerInputFrame, CombatEvents) {
    let p2 = brain.decide(sim, FighterSlot::P2);
    (p2, sim.step(DualInputFrame { p1, p2 }))
}

fn inputs_against_standing_target(seed: u32) -> Vec<PlayerInputFrame> {
    let mut sim = arena(BRAWLER, ZONER);
    let mut brain = AiBrain::new(AiLevel::Normal, seed);
    (0..900)
        .map(|_| step_against(&mut sim, &mut brain, PlayerInputFrame::NEUTRAL).0)
        .collect()
}

#[test]
fn same_seed_produces_the_same_inputs() {
    assert_eq!(
        inputs_against_standing_target(7),
        inputs_against_standing_target(7)
    );
}

#[test]
fn different_seeds_diverge() {
    assert_ne!(
        inputs_against_standing_target(7),
        inputs_against_standing_target(8)
    );
    // Seed 0 would freeze a xorshift generator.
    assert_ne!(
        inputs_against_standing_target(0),
        inputs_against_standing_target(1)
    );
}

/// P1 throws an orb from across the arena at an AI without energy, so it can only guard.
fn long_range_orb(
    level: AiLevel,
    seed: u32,
    mut on_tick: impl FnMut(&ArenaSimulation, PlayerInputFrame, &CombatEvents),
) {
    let mut sim = arena(ZONER, BRAWLER);
    sim.fighter_mut(FighterSlot::P1).position.z = 9.0;
    let p2 = sim.fighter_mut(FighterSlot::P2);
    p2.position.z = -9.0;
    p2.energy = 0;
    let mut brain = AiBrain::new(level, seed);
    for tick in 0..140 {
        let p1 = PlayerInputFrame {
            technique_down: true,
            light_just_pressed: tick == 0,
            ..PlayerInputFrame::NEUTRAL
        };
        let before = sim.clone();
        let (input, events) = step_against(&mut sim, &mut brain, p1);
        on_tick(&before, input, &events);
    }
}

#[test]
fn ai_reacts_only_after_its_reaction_delay() {
    for level in LEVELS {
        let mut guards = 0;
        for seed in 1..=50 {
            let mut ticks_since_thrown = 0;
            let mut guarded = false;
            long_range_orb(level, seed, |sim, input, _| {
                if input.guard_just_pressed && !guarded {
                    guarded = true;
                    guards += 1;
                    assert!(
                        ticks_since_thrown >= level.reaction_ticks(),
                        "{level:?} seed {seed} guarded after {ticks_since_thrown} ticks"
                    );
                }
                if ticks_since_thrown > 0 || !sim.projectiles().is_empty() {
                    ticks_since_thrown += 1;
                }
            });
        }
        assert!(guards > 0, "{level:?} never guarded");
    }
}

#[test]
fn ai_walks_or_dashes_in_when_far_away() {
    let mut sim = arena(ZONER, BRAWLER);
    let mut brain = AiBrain::new(AiLevel::Normal, 3);
    let reached = (0..240).any(|_| {
        let _ = step_against(&mut sim, &mut brain, PlayerInputFrame::NEUTRAL);
        sim.horizontal_distance() < 2.5
    });
    assert!(reached, "the AI never closed the distance");
}

#[test]
fn ai_presses_are_single_tick_edges() {
    for seed in 1..=20 {
        let frames = inputs_against_standing_target(seed);
        for pair in frames.windows(2) {
            let held = ButtonMask::from_input(&pair[0]).0 & ButtonMask::from_input(&pair[1]).0;
            assert_eq!(held, 0, "seed {seed}");
            assert!(pair[0].boost_just_pressed.is_empty() || pair[1].boost_just_pressed.is_empty());
        }
    }
}

#[test]
fn ai_chains_a_rush_combo_on_a_standing_target() {
    let mut chained = 0;
    for seed in 1..=20 {
        let mut sim = arena(ZONER, BRAWLER);
        let mut brain = AiBrain::new(AiLevel::Hard, seed);
        let mut landed = [false; 2];
        for _ in 0..600 {
            let _ = step_against(&mut sim, &mut brain, PlayerInputFrame::NEUTRAL);
            if let ActionState::Attacking {
                move_id,
                contact: AttackContact::HitConfirmed,
                ..
            } = sim.p2().action
            {
                landed[0] |= move_id == MoveId::Rush1;
                landed[1] |= move_id == MoveId::Rush2;
            }
        }
        assert!(sim.p1().hp < DEFAULT_MAX_HP, "seed {seed}");
        if landed == [true, true] {
            chained += 1;
        }
    }
    assert!(
        chained >= 12,
        "only {chained} of 20 fights had a Rush combo"
    );
}

#[test]
fn ai_breaks_a_permanent_guard() {
    for level in LEVELS {
        for seed in 1..=20 {
            let mut sim = arena(ZONER, BRAWLER);
            let mut brain = AiBrain::new(level, seed);
            for _ in 0..1200 {
                let guard = PlayerInputFrame {
                    guard_down: true,
                    ..PlayerInputFrame::NEUTRAL
                };
                let _ = step_against(&mut sim, &mut brain, guard);
            }
            assert!(sim.p1().hp < DEFAULT_MAX_HP, "{level:?} seed {seed}");
        }
    }
}

#[test]
fn ai_guards_against_projectiles_it_had_time_to_see() {
    let level = AiLevel::Hard;
    let (mut guarded, mut hit) = (0, 0);
    for seed in 1..=50 {
        let mut ticks_visible = 0;
        long_range_orb(level, seed, |sim, _, events| {
            // Orbs that connect sooner were dashed into before the AI could notice them.
            let had_time = ticks_visible > level.reaction_ticks();
            for event in events.iter() {
                match event {
                    CombatEvent::AttackBlocked { .. } if had_time => guarded += 1,
                    CombatEvent::HitLanded {
                        attacker: FighterSlot::P1,
                        ..
                    } if had_time => hit += 1,
                    _ => {}
                }
            }
            if !sim.projectiles().is_empty() {
                ticks_visible += 1;
            }
        });
    }
    assert!(guarded >= 10, "only {guarded} orbs were seen in time");
    assert!(guarded >= hit * 4, "{guarded} guarded, {hit} hit");
}

fn full_power_casts(level: AiLevel) -> usize {
    (1..=50)
        .filter(|&seed| {
            let mut sim = arena(ZONER, BRAWLER);
            sim.fighter_mut(FighterSlot::P2).action = ActionState::Casting {
                move_id: MoveId::EchoSlab,
                tick: 1,
                progress: CastProgress::default(),
            };
            let mut brain = AiBrain::new(level, seed);
            while matches!(sim.p2().action, ActionState::Casting { .. }) {
                let _ = step_against(&mut sim, &mut brain, PlayerInputFrame::NEUTRAL);
            }
            matches!(
                sim.p2().action,
                ActionState::Attacking {
                    power: CastPower::Full,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn hard_ai_completes_boosts_more_often_than_easy() {
    let (easy, hard) = (
        full_power_casts(AiLevel::Easy),
        full_power_casts(AiLevel::Hard),
    );
    assert!(hard > easy + 5, "hard {hard}, easy {easy}");
    assert!(easy > 0, "even an easy AI boosts sometimes");
}

/// Plays a whole match, checking every tick. `None` means it never finished.
fn play_match(
    (p1, p2): (FighterArchetype, FighterArchetype),
    (level1, level2): (AiLevel, AiLevel),
    seed: u32,
) -> Option<FighterSlot> {
    let mut game = MatchSimulation::new(p1, p2);
    let mut brain1 = AiBrain::new(level1, seed);
    let mut brain2 = AiBrain::new(level2, seed.wrapping_mul(7919));
    for tick in 0..60_000 {
        if let MatchPhase::MatchOver { winner } = game.phase() {
            return Some(winner);
        }
        let inputs = DualInputFrame {
            p1: brain1.decide_in_match(&game, FighterSlot::P1),
            p2: brain2.decide_in_match(&game, FighterSlot::P2),
        };
        let _ = game.step(inputs);

        let sim = game.arena();
        let limit = sim.config().arena.radius - sim.config().fighter.pushbox_radius;
        for slot in [FighterSlot::P1, FighterSlot::P2] {
            let fighter = sim.fighter(slot);
            let context = format!("{p1:?} vs {p2:?} seed {seed} tick {tick} {slot:?}");
            assert!(fighter.position.is_finite(), "{context}");
            assert!(fighter.velocity.is_finite(), "{context}");
            assert!(fighter.position.y >= 0.0, "{context}");
            let radius = fighter.position.x.hypot(fighter.position.z);
            assert!(radius <= limit + 1e-3, "{context}: {radius}");
            assert!(fighter.hp <= DEFAULT_MAX_HP, "{context}");
            assert!(fighter.energy <= MAX_ENERGY, "{context}");
        }
    }
    None
}

#[test]
fn hard_beats_easy_most_of_the_time() {
    let mut hard_wins = 0;
    for seed in 1..=100_u32 {
        let matchup = MATCHUPS[seed as usize / 2 % MATCHUPS.len()];
        let (levels, hard_slot) = if seed % 2 == 0 {
            ((AiLevel::Hard, AiLevel::Easy), FighterSlot::P1)
        } else {
            ((AiLevel::Easy, AiLevel::Hard), FighterSlot::P2)
        };
        if play_match(matchup, levels, seed) == Some(hard_slot) {
            hard_wins += 1;
        }
    }
    assert!(hard_wins >= 70, "hard won {hard_wins} of 100");
}

#[test]
fn ai_cancels_strings_into_techniques() {
    let mut cancels = 0_usize;
    for fighter in FighterArchetype::ALL {
        for seed in 1..=25_u32 {
            let mut sim = arena(ZONER, fighter);
            let mut brain = AiBrain::new(AiLevel::Normal, seed);
            for _ in 0..900 {
                let was_attacking = matches!(sim.p2().action, ActionState::Attacking { .. });
                let (_, events) = step_against(&mut sim, &mut brain, PlayerInputFrame::NEUTRAL);
                if was_attacking
                    && events.iter().any(|e| {
                        matches!(
                            e,
                            CombatEvent::TechniqueUsed {
                                attacker: FighterSlot::P2,
                                ..
                            }
                        )
                    })
                {
                    cancels += 1;
                }
            }
        }
    }
    assert!(
        cancels >= 15,
        "expected Normal AI to cancel strings into techniques, got {cancels}"
    );
}

#[test]
fn ai_matches_always_finish_with_valid_state() {
    for matchup in MATCHUPS {
        for seed in 1..=100 {
            let level = LEVELS[seed as usize % LEVELS.len()];
            let winner = play_match(matchup, (level, AiLevel::Normal), seed);
            assert!(winner.is_some(), "{matchup:?} seed {seed} never finished");
        }
    }
}
