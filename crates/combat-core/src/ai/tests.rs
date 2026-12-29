use super::*;
use crate::casting::{CastPower, CastProgress};
use crate::combat::{CombatEvent, CombatEvents};
use crate::effects::{EffectId, Modifier, effect_spec};
use crate::fighters::FighterArchetype;
use crate::input::DualInputFrame;
use crate::input_buffer::ButtonMask;
use crate::match_flow::MatchPhase;
use crate::moves::CancelTarget;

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
        assert!(sim.p1().hp < sim.p1().stats().max_hp, "seed {seed}");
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
            assert!(
                sim.p1().hp < sim.p1().stats().max_hp,
                "{level:?} seed {seed}"
            );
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
            let stats = fighter.stats();
            assert!(fighter.hp <= stats.max_hp, "{context}");
            assert!(fighter.energy <= stats.max_energy, "{context}");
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

const fn target_move_id(target: CancelTarget) -> MoveId {
    match target {
        CancelTarget::Move(id) | CancelTarget::ChargeableMove(id) => id,
    }
}

#[test]
fn ground_options_include_every_starter_and_technique_once() {
    let physics = FighterPhysicsConfig::default_duel();
    for fighter in FighterArchetype::ALL {
        let spec = fighter_spec(fighter);
        let list = options::list_options(
            fighter_spec(fighter),
            fighter_spec(fighter).stats.max_energy,
            ModifierTotals::new(),
            &physics,
            options::OptionContext::GroundedFree,
        );
        assert_eq!(list.dropped(), 0, "{fighter:?}");
        assert_eq!(
            list.len(),
            spec.ground_starters.len() + spec.ground_techniques.len(),
            "{fighter:?}"
        );

        for starter in spec.ground_starters {
            let move_id = target_move_id(starter.target);
            let chargeable = matches!(starter.target, CancelTarget::ChargeableMove(_));
            let matches: Vec<_> = list
                .iter()
                .filter(|opt| {
                    opt.input == options::OptionInput::Trigger(starter.trigger)
                        && opt.move_id == move_id
                })
                .collect();
            assert_eq!(
                matches.len(),
                1,
                "{fighter:?} ground starter {starter:?} count"
            );
            let opt = matches[0];
            let mspec = move_spec(move_id);
            assert_eq!(opt.energy_cost, 0);
            assert!(opt.affordable);
            assert_eq!(opt.startup_ticks, mspec.startup_ticks);
            assert_eq!(opt.is_projectile, mspec.spawns_projectile().is_some());
            assert_eq!(opt.chargeable, chargeable);
            let expected_guard_break = mspec.melee().is_some_and(|strike| {
                matches!(strike.guard_break, crate::moves::GuardBreak::Always)
                    || (chargeable
                        && matches!(strike.guard_break, crate::moves::GuardBreak::WhenCharged))
            });
            assert_eq!(opt.breaks_guard, expected_guard_break);
        }

        for &tech in spec.ground_techniques {
            let matches: Vec<_> = list
                .iter()
                .filter(|opt| {
                    opt.input == options::OptionInput::Technique(tech)
                        && opt.move_id == tech.move_id
                })
                .collect();
            assert_eq!(matches.len(), 1, "{fighter:?} technique {tech:?} count");
            let opt = matches[0];
            let mspec = move_spec(tech.move_id);
            assert_eq!(opt.energy_cost, mspec.energy_cost);
            assert!(opt.affordable);
            assert_eq!(opt.startup_ticks, mspec.startup_ticks);
            assert_eq!(opt.is_projectile, mspec.spawns_projectile().is_some());
            assert!(!opt.chargeable);
        }
    }
}

#[test]
fn air_options_include_every_air_starter_once() {
    let physics = FighterPhysicsConfig::default_duel();
    for fighter in FighterArchetype::ALL {
        let spec = fighter_spec(fighter);
        let list = options::list_options(
            fighter_spec(fighter),
            fighter_spec(fighter).stats.max_energy,
            ModifierTotals::new(),
            &physics,
            options::OptionContext::Airborne,
        );
        assert_eq!(list.dropped(), 0, "{fighter:?}");
        assert_eq!(list.len(), spec.air_starters.len(), "{fighter:?}");

        for starter in spec.air_starters {
            let move_id = target_move_id(starter.target);
            let count = list
                .iter()
                .filter(|opt| {
                    opt.input == options::OptionInput::Trigger(starter.trigger)
                        && opt.move_id == move_id
                })
                .count();
            assert_eq!(count, 1, "{fighter:?} air starter {starter:?}");
        }
    }
}

#[test]
fn attacking_options_report_only_open_cancel_routes_and_techniques_once() {
    let contacts = [
        AttackContact::Whiffed,
        AttackContact::Blocked,
        AttackContact::HitConfirmed,
    ];
    let physics = FighterPhysicsConfig::default_duel();
    for fighter in FighterArchetype::ALL {
        let spec = fighter_spec(fighter);
        for move_id in MoveId::ALL {
            let mspec = move_spec(move_id);
            let routes = spec.cancel_routes(move_id);
            for contact in contacts {
                for tick in 1..=mspec.total_ticks() {
                    let list = options::list_options(
                        fighter_spec(fighter),
                        fighter_spec(fighter).stats.max_energy,
                        ModifierTotals::new(),
                        &physics,
                        options::OptionContext::Attacking {
                            move_id,
                            tick,
                            contact,
                        },
                    );
                    assert_eq!(
                        list.dropped(),
                        0,
                        "{fighter:?} {move_id:?} tick {tick} {contact:?}"
                    );

                    let mut expected_len = 0;
                    for route in routes {
                        let target_id = target_move_id(route.target);
                        let count = list
                            .iter()
                            .filter(|opt| {
                                opt.input == options::OptionInput::Trigger(route.trigger)
                                    && opt.move_id == target_id
                            })
                            .count();
                        if route.is_open(tick, contact) {
                            expected_len += 1;
                            assert_eq!(
                                count, 1,
                                "{fighter:?} {move_id:?} tick {tick} {contact:?} open route {route:?}"
                            );
                        } else {
                            assert_eq!(
                                count, 0,
                                "{fighter:?} {move_id:?} tick {tick} {contact:?} closed route {route:?}"
                            );
                        }
                    }

                    let tech_open = mspec
                        .technique_window
                        .is_some_and(|w| w.is_open(tick, contact));
                    for &tech in spec.ground_techniques {
                        let count = list
                            .iter()
                            .filter(|opt| {
                                opt.input == options::OptionInput::Technique(tech)
                                    && opt.move_id == tech.move_id
                            })
                            .count();
                        if tech_open {
                            expected_len += 1;
                            assert_eq!(
                                count, 1,
                                "{fighter:?} {move_id:?} tick {tick} {contact:?} open tech {tech:?}"
                            );
                        } else {
                            assert_eq!(
                                count, 0,
                                "{fighter:?} {move_id:?} tick {tick} {contact:?} closed tech {tech:?}"
                            );
                        }
                    }

                    assert_eq!(
                        list.len(),
                        expected_len,
                        "{fighter:?} {move_id:?} tick {tick} {contact:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn unaffordable_techniques_are_marked_unaffordable() {
    let physics = FighterPhysicsConfig::default_duel();
    for fighter in FighterArchetype::ALL {
        let spec = fighter_spec(fighter);
        let broke = options::list_options(
            fighter_spec(fighter),
            0,
            ModifierTotals::new(),
            &physics,
            options::OptionContext::GroundedFree,
        );
        assert_eq!(
            broke.len(),
            spec.ground_starters.len() + spec.ground_techniques.len()
        );
        for opt in broke.normals() {
            assert!(
                opt.affordable,
                "{fighter:?} normal {:?} should be free",
                opt.move_id
            );
        }
        for opt in broke.techniques() {
            assert!(
                !opt.affordable,
                "{fighter:?} technique {:?} should be unaffordable at 0 energy",
                opt.move_id
            );
        }

        for &tech in spec.ground_techniques {
            let base = move_spec(tech.move_id).energy_cost;
            let zone = ModifierTotals::from_modifiers(effect_spec(EffectId::Zone).modifiers);
            let discounted = zone.energy_cost(base);

            let just_short = options::list_options(
                fighter_spec(fighter),
                base.saturating_sub(1),
                ModifierTotals::new(),
                &physics,
                options::OptionContext::GroundedFree,
            );
            let opt_short = just_short
                .techniques()
                .find(|opt| opt.move_id == tech.move_id);
            assert!(opt_short.is_some_and(|o| !o.affordable && o.energy_cost == base));

            let exact = options::list_options(
                fighter_spec(fighter),
                base,
                ModifierTotals::new(),
                &physics,
                options::OptionContext::GroundedFree,
            );
            let opt_exact = exact.techniques().find(|opt| opt.move_id == tech.move_id);
            assert!(opt_exact.is_some_and(|o| o.affordable && o.energy_cost == base));

            let awakened = options::list_options(
                fighter_spec(fighter),
                discounted,
                zone,
                &physics,
                options::OptionContext::GroundedFree,
            );
            let opt_awakened = awakened
                .techniques()
                .find(|opt| opt.move_id == tech.move_id);
            assert!(opt_awakened.is_some_and(|o| o.affordable && o.energy_cost == discounted));
        }

        let cancel_broke = options::list_options(
            fighter_spec(fighter),
            0,
            ModifierTotals::new(),
            &physics,
            options::OptionContext::Attacking {
                move_id: MoveId::Rush1,
                tick: 6,
                contact: AttackContact::HitConfirmed,
            },
        );
        assert_eq!(
            cancel_broke.techniques().count(),
            spec.ground_techniques.len()
        );
        assert!(cancel_broke.techniques().all(|opt| !opt.affordable));
    }
}

#[test]
fn forbidden_techniques_are_not_options() {
    const SILENCE: [Modifier; 1] = [Modifier::Disable(Capability::Techniques)];
    let physics = FighterPhysicsConfig::default_duel();
    for fighter in FighterArchetype::ALL {
        let spec = fighter_spec(fighter);
        for context in [
            options::OptionContext::GroundedFree,
            options::OptionContext::Attacking {
                move_id: MoveId::Rush1,
                tick: 6,
                contact: AttackContact::HitConfirmed,
            },
        ] {
            let list = options::list_options(
                spec,
                spec.stats.max_energy,
                ModifierTotals::from_modifiers(&SILENCE),
                &physics,
                context,
            );
            assert_eq!(list.techniques().count(), 0, "{fighter:?} {context:?}");
            assert!(list.normals().count() > 0, "{fighter:?} {context:?}");
        }
    }
}

#[test]
fn stepping_move_reach_is_larger_than_hitbox_alone() {
    use crate::DT_SECONDS;
    use crate::moves::MoveMotion;

    let physics = FighterPhysicsConfig::default_duel();
    let mut checked_stepping = 0_usize;
    for fighter in FighterArchetype::ALL {
        let contexts = [
            options::OptionContext::GroundedFree,
            options::OptionContext::Airborne,
            options::OptionContext::Attacking {
                move_id: MoveId::Rush1,
                tick: 6,
                contact: AttackContact::HitConfirmed,
            },
        ];
        for context in contexts {
            let list = options::list_options(
                fighter_spec(fighter),
                fighter_spec(fighter).stats.max_energy,
                ModifierTotals::new(),
                &physics,
                context,
            );
            for opt in list.iter() {
                let mspec = move_spec(opt.move_id);
                let Some(strike) = mspec.melee() else {
                    continue;
                };
                let hitbox_with_pushbox =
                    strike.hitbox_forward + strike.hitbox_radius + physics.pushbox_radius;
                match mspec.motion {
                    MoveMotion::StartupStep {
                        speed,
                        stop_distance,
                    } if speed > 0.0 && mspec.startup_ticks > 0 => {
                        checked_stepping += 1;
                        let expected = if hitbox_with_pushbox >= stop_distance {
                            hitbox_with_pushbox
                                + speed * DT_SECONDS * f32::from(mspec.startup_ticks)
                        } else {
                            hitbox_with_pushbox
                        };
                        assert!(
                            opt.reach > hitbox_with_pushbox,
                            "{:?} reach {} should exceed static reach {}",
                            opt.move_id,
                            opt.reach,
                            hitbox_with_pushbox
                        );
                        assert!(
                            (opt.reach - expected).abs() < 1e-5,
                            "{:?} reach {} != expected {}",
                            opt.move_id,
                            opt.reach,
                            expected
                        );
                    }
                    MoveMotion::Stationary => {
                        assert!((opt.reach - hitbox_with_pushbox).abs() < 1e-5);
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(
        checked_stepping > 0,
        "expected at least one stepping melee move"
    );
}

#[test]
fn no_fighter_exceeds_option_capacity_in_any_state() {
    let physics = FighterPhysicsConfig::default_duel();
    let contacts = [
        AttackContact::Whiffed,
        AttackContact::Blocked,
        AttackContact::HitConfirmed,
    ];
    for fighter in FighterArchetype::ALL {
        let spec = fighter_spec(fighter);
        assert!(
            spec.ground_starters.len() + spec.ground_techniques.len() <= options::MAX_OPTIONS,
            "{fighter:?} grounded options exceed MAX_OPTIONS"
        );
        assert!(
            spec.air_starters.len() <= options::MAX_OPTIONS,
            "{fighter:?} air options exceed MAX_OPTIONS"
        );
        for context in [
            options::OptionContext::GroundedFree,
            options::OptionContext::Airborne,
        ] {
            let list = options::list_options(
                fighter_spec(fighter),
                fighter_spec(fighter).stats.max_energy,
                ModifierTotals::new(),
                &physics,
                context,
            );
            assert_eq!(list.dropped(), 0);
            assert!(list.len() <= options::MAX_OPTIONS);
        }
        for move_id in MoveId::ALL {
            assert!(
                spec.cancel_routes(move_id).len() + spec.ground_techniques.len()
                    <= options::MAX_OPTIONS,
                "{fighter:?} {move_id:?} cancels exceed MAX_OPTIONS"
            );
            for contact in contacts {
                for tick in 1..=move_spec(move_id).total_ticks() {
                    let list = options::list_options(
                        fighter_spec(fighter),
                        fighter_spec(fighter).stats.max_energy,
                        ModifierTotals::new(),
                        &physics,
                        options::OptionContext::Attacking {
                            move_id,
                            tick,
                            contact,
                        },
                    );
                    assert_eq!(list.dropped(), 0);
                    assert!(list.len() <= options::MAX_OPTIONS);
                }
            }
        }
    }
}

/// Runs a single ground starter or melee technique from `distance` against a standing P1.
fn physical_opener_hits_at(
    archetype: FighterArchetype,
    input: options::OptionInput,
    distance: f32,
) -> bool {
    let mut sim = arena(BRAWLER, archetype);
    sim.fighter_mut(FighterSlot::P1).position = glam::Vec3::ZERO;
    sim.fighter_mut(FighterSlot::P2).position = glam::Vec3::new(0.0, 0.0, -distance);
    sim.fighter_mut(FighterSlot::P1).facing = glam::Vec2::new(0.0, -1.0);
    sim.fighter_mut(FighterSlot::P2).facing = glam::Vec2::new(0.0, 1.0);
    sim.fighter_mut(FighterSlot::P2).energy = fighter_spec(archetype).stats.max_energy;

    let mut exec = execution::ExecutionState::new();
    let mut rng = rng::XorShift32::new(1);
    let flash_tick = fighter_spec(archetype).critical_flash_charge.start;
    let first_input = exec.execute(
        scoring::ActionOrder::Press(input),
        flash_tick,
        AiLevel::Hard,
        &mut rng,
    );
    // Tap heavy without holding so chargeable moves fire immediately instead of charging.
    let first_input = PlayerInputFrame {
        heavy_down: false,
        ..first_input
    };
    for tick in 0..85 {
        let p2 = if tick == 0 {
            first_input
        } else {
            PlayerInputFrame::NEUTRAL
        };
        let events = sim.step(DualInputFrame {
            p1: PlayerInputFrame::NEUTRAL,
            p2,
        });
        if events.iter().any(|e| {
            matches!(
                e,
                CombatEvent::HitLanded {
                    attacker: FighterSlot::P2,
                    ..
                }
            )
        }) {
            return true;
        }
    }
    false
}

#[test]
fn physical_opener_reach_matches_simulation_hit_boundary() {
    let physics = FighterPhysicsConfig::default_duel();
    for fighter in FighterArchetype::ALL {
        let spec = fighter_spec(fighter);
        let list = options::list_options(
            spec,
            spec.stats.max_energy,
            ModifierTotals::new(),
            &physics,
            options::OptionContext::GroundedFree,
        );
        for opt in list.iter() {
            if opt.is_projectile || opt.is_movement {
                continue;
            }
            assert!(
                physical_opener_hits_at(fighter, opt.input, opt.reach - 0.05),
                "{fighter:?} {:?} should hit at reach - 0.05 ({})",
                opt.move_id,
                opt.reach - 0.05
            );
            assert!(
                !physical_opener_hits_at(fighter, opt.input, opt.reach + 0.15),
                "{fighter:?} {:?} should miss at reach + 0.15 ({})",
                opt.move_id,
                opt.reach + 0.15
            );
        }
    }
}

#[test]
fn melee_reach_never_steps_past_stop_distance() {
    use crate::moves::{GuardBreak, HitReaction, MeleeStrike, MoveMotion, MovePayload, MoveSpec};

    let physics = FighterPhysicsConfig::default_duel();
    let short_hitbox_large_stop = MoveSpec {
        label: "TestShort",
        startup_ticks: 10,
        active_ticks: 3,
        recovery_ticks: 10,
        startup_homing_deg_per_tick: 0.0,
        airborne_move: false,
        super_armor_startup: false,
        energy_cost: 0,
        motion: MoveMotion::StartupStep {
            speed: 8.0,
            stop_distance: 2.5,
        },
        payload: MovePayload::Melee(MeleeStrike {
            hitbox_forward: 0.6,
            hitbox_height: 1.0,
            hitbox_radius: 0.4,
            base_damage: 40,
            charged_damage: 40,
            hitstop_ticks: 5,
            charged_hitstop_ticks: 5,
            blockstun_ticks: 10,
            energy_gain_on_hit: 0,
            can_critical_flash: false,
            guard_break: GuardBreak::Never,
            reaction: HitReaction::LightFlinch {
                stun_ticks: 12,
                pushback_speed: 2.0,
            },
        }),
        cancel_routes: &[],
        technique_window: None,
    };
    let expected_static = 0.6 + 0.4 + physics.pushbox_radius;
    let reach = options::melee_reach(
        &short_hitbox_large_stop,
        physics.pushbox_radius,
        physics.pushbox_height,
    );
    assert!((reach - expected_static).abs() < 1e-5, "got {reach}");
}

fn hand_made_option() -> options::AiOption {
    options::AiOption {
        input: options::OptionInput::Trigger(crate::moves::CancelTrigger::AnyButton(
            ButtonMask::LIGHT,
        )),
        move_id: MoveId::Rush1,
        energy_cost: 0,
        affordable: true,
        startup_ticks: 5,
        windup_ticks: 5,
        damage: 50,
        is_projectile: false,
        is_movement: false,
        chargeable: false,
        breaks_guard: false,
        has_super_armor: false,
        continues_combo: false,
        reach: 2.5,
    }
}

fn neutral_situation(distance: f32) -> scoring::ScoreSituation {
    scoring::ScoreSituation {
        seen: perception::Observation::unaware(glam::Vec3::new(0.0, 0.0, distance)),
        distance,
        in_combo: false,
        blocked_in_a_row: 0,
    }
}

fn balanced_profile() -> crate::fighters::AiProfile {
    crate::fighters::AiProfile {
        preferred_distance: 3.0,
        aggression: 50,
        technique: 50,
        retreat: 50,
        risk: 50,
    }
}

#[test]
fn score_returns_zero_when_unaffordable() {
    let mut opt = hand_made_option();
    opt.affordable = false;
    assert_eq!(
        scoring::score(opt, neutral_situation(2.0), balanced_profile()),
        0
    );
    opt.affordable = true;
    assert!(scoring::score(opt, neutral_situation(2.0), balanced_profile()) > 0);
}

#[test]
fn score_returns_zero_when_melee_out_of_reach() {
    let opt = hand_made_option();
    assert_eq!(
        scoring::score(opt, neutral_situation(2.6), balanced_profile()),
        0
    );
    assert!(scoring::score(opt, neutral_situation(2.4), balanced_profile()) > 0);
}

#[test]
fn score_requires_room_for_projectile_startup_and_respects_max_range() {
    let mut proj = hand_made_option();
    proj.input = options::OptionInput::Technique(crate::moves::TechniqueRoute {
        direction: None,
        button: ButtonMask::LIGHT,
        move_id: MoveId::GravityPullOrb,
    });
    proj.is_projectile = true;
    proj.startup_ticks = 9;
    proj.windup_ticks = crate::casting::CAST_TICKS + 9;
    proj.damage = 100;
    proj.reach = 16.0;

    assert_eq!(
        scoring::score(proj, neutral_situation(1.5), balanced_profile()),
        0,
        "neutral projectile needs startup room"
    );
    assert!(
        scoring::score(proj, neutral_situation(7.0), balanced_profile()) > 0,
        "neutral projectile should be valid at safe distance"
    );
    assert_eq!(
        scoring::score(proj, neutral_situation(18.0), balanced_profile()),
        0,
        "projectile beyond max range should score 0"
    );

    let mut combo_sit = neutral_situation(1.5);
    combo_sit.in_combo = true;
    proj.windup_ticks = 9;
    assert!(
        scoring::score(proj, combo_sit, balanced_profile()) > 0,
        "instant projectile cancel inside a combo should work up close"
    );
}

#[test]
fn score_raises_guard_breakers_with_consecutive_blocks() {
    let mut breaker = hand_made_option();
    breaker.breaks_guard = true;
    let plain = hand_made_option();
    let profile = balanced_profile();

    let mut prev = 0;
    for blocks in 0..=4 {
        let mut sit = neutral_situation(2.0);
        sit.blocked_in_a_row = blocks;
        let s = scoring::score(breaker, sit, profile);
        assert!(
            s > prev,
            "guard breaker score should rise at {blocks} blocks: {s} <= {prev}"
        );
        prev = s;
    }

    let mut blocked_sit = neutral_situation(2.0);
    blocked_sit.blocked_in_a_row = 2;
    assert!(
        scoring::score(breaker, blocked_sit, profile) > scoring::score(plain, blocked_sit, profile),
        "guard breaker should beat plain move after blocked hits"
    );
}

#[test]
fn score_punishes_vulnerable_opponents_and_avoids_interruption() {
    let fast = hand_made_option();
    let mut slow_strong = hand_made_option();
    slow_strong.startup_ticks = 11;
    slow_strong.windup_ticks = 11;
    slow_strong.damage = 140;
    let profile = balanced_profile();

    let free_sit = neutral_situation(2.0);
    let mut attacking_sit = neutral_situation(2.0);
    attacking_sit.seen.opponent_attacking = true;
    let mut recovering_sit = neutral_situation(2.0);
    recovering_sit.seen.opponent_recovering = true;
    let mut casting_sit = neutral_situation(2.0);
    casting_sit.seen.opponent_casting = true;
    let mut down_sit = neutral_situation(2.0);
    down_sit.seen.opponent_down = true;

    let slow_free = scoring::score(slow_strong, free_sit, profile);
    let slow_attacking = scoring::score(slow_strong, attacking_sit, profile);
    let slow_recovering = scoring::score(slow_strong, recovering_sit, profile);
    let slow_casting = scoring::score(slow_strong, casting_sit, profile);
    let slow_down = scoring::score(slow_strong, down_sit, profile);

    assert!(
        slow_recovering > slow_free && slow_casting > slow_free && slow_down > slow_free,
        "slow strong move should rise when opponent is vulnerable: free={slow_free}, rec={slow_recovering}, cast={slow_casting}, down={slow_down}"
    );
    assert!(
        slow_attacking < slow_free,
        "slow unarmored move should fall when opponent is actively attacking: {slow_attacking} vs {slow_free}"
    );
    assert!(
        scoring::score(fast, free_sit, profile) > slow_free,
        "fast safe move should beat slow move in neutral"
    );
    assert!(
        slow_recovering > scoring::score(fast, recovering_sit, profile),
        "slow strong move should beat fast weak move on a punish"
    );

    let mut armored = slow_strong;
    armored.has_super_armor = true;
    assert!(
        scoring::score(armored, attacking_sit, profile) > slow_attacking,
        "super armor should resist interruption penalty"
    );
}

#[test]
fn score_favors_combo_continuation_without_forbidding_enders() {
    let mut cont = hand_made_option();
    cont.continues_combo = true;
    let mut ender = hand_made_option();
    ender.continues_combo = false;

    let mut combo_sit = neutral_situation(1.5);
    combo_sit.in_combo = true;
    let profile = balanced_profile();

    let cont_score = scoring::score(cont, combo_sit, profile);
    let ender_score = scoring::score(ender, combo_sit, profile);
    assert!(
        cont_score > ender_score,
        "continuation ({cont_score}) should beat ender ({ender_score})"
    );
    assert!(ender_score > 0, "ending a combo must remain possible");
}

#[test]
fn score_and_neutral_reflect_every_profile_field() {
    let mut tech = hand_made_option();
    tech.input = options::OptionInput::Technique(crate::moves::TechniqueRoute {
        direction: None,
        button: ButtonMask::HEAVY,
        move_id: MoveId::ShockwaveSlam,
    });
    let normal = hand_made_option();
    let mut slow_risky = hand_made_option();
    slow_risky.startup_ticks = 10;
    slow_risky.windup_ticks = 10;
    slow_risky.damage = 120;

    let sit = neutral_situation(2.0);

    // `technique` field effect.
    let low_tech = crate::fighters::AiProfile {
        technique: 10,
        ..balanced_profile()
    };
    let high_tech = crate::fighters::AiProfile {
        technique: 90,
        ..balanced_profile()
    };
    assert!(scoring::score(tech, sit, high_tech) > scoring::score(tech, sit, low_tech));

    // `aggression` field effect.
    let low_agg = crate::fighters::AiProfile {
        aggression: 10,
        ..balanced_profile()
    };
    let high_agg = crate::fighters::AiProfile {
        aggression: 90,
        ..balanced_profile()
    };
    assert!(scoring::score(normal, sit, high_agg) > scoring::score(normal, sit, low_agg));

    // `risk` field effect.
    let low_risk = crate::fighters::AiProfile {
        risk: 5,
        ..balanced_profile()
    };
    let high_risk = crate::fighters::AiProfile {
        risk: 95,
        ..balanced_profile()
    };
    assert!(scoring::score(slow_risky, sit, high_risk) > scoring::score(slow_risky, sit, low_risk));

    // `preferred_distance` and `retreat` field effects on neutral decisions.
    let physics = FighterPhysicsConfig::default_duel();
    let spec = fighter_spec(ZONER);
    let opts = options::list_options(
        spec,
        spec.stats.max_energy,
        ModifierTotals::new(),
        &physics,
        options::OptionContext::GroundedFree,
    );
    let spacing_profile = crate::fighters::AiProfile {
        preferred_distance: 6.5,
        aggression: 30,
        technique: 80,
        retreat: 85,
        risk: 30,
    };
    let rushdown_profile = crate::fighters::AiProfile {
        preferred_distance: 1.5,
        aggression: 85,
        technique: 20,
        retreat: 0,
        risk: 70,
    };
    let mut spacing_retreats = 0_u32;
    let mut rushdown_retreats = 0_u32;
    for seed in 1..=100_u32 {
        let mut rng_a = rng::XorShift32::new(seed);
        let mut plan_a = scoring::PlanState::new();
        let order_a = scoring::decide_free_action(
            &mut plan_a,
            scoring::FreeSituation {
                seen: perception::Observation::unaware(glam::Vec3::new(0.0, 0.0, 2.5)),
                distance: 2.5,
                profile: spacing_profile,
                is_guarding: false,
                dash_ready: true,
            },
            &opts,
            AiLevel::Hard,
            &mut rng_a,
        );
        if matches!(order_a, scoring::ActionOrder::Backstep)
            || matches!(order_a, scoring::ActionOrder::Walk { forward, .. } if forward < 0.0)
        {
            spacing_retreats += 1;
        }

        let mut rng_b = rng::XorShift32::new(seed);
        let mut plan_b = scoring::PlanState::new();
        let order_b = scoring::decide_free_action(
            &mut plan_b,
            scoring::FreeSituation {
                seen: perception::Observation::unaware(glam::Vec3::new(0.0, 0.0, 2.5)),
                distance: 2.5,
                profile: rushdown_profile,
                is_guarding: false,
                dash_ready: true,
            },
            &opts,
            AiLevel::Hard,
            &mut rng_b,
        );
        if matches!(order_b, scoring::ActionOrder::Backstep)
            || matches!(order_b, scoring::ActionOrder::Walk { forward, .. } if forward < 0.0)
        {
            rushdown_retreats += 1;
        }
    }
    assert!(
        spacing_retreats >= 15,
        "spacing profile should retreat at 2.5m, got {spacing_retreats}"
    );
    assert_eq!(
        rushdown_retreats, 0,
        "zero-retreat close profile should never retreat at 2.5m"
    );
}

#[test]
fn custom_fighter_spec_scores_and_picks_every_technique_and_longer_reach() {
    use crate::fighters::{AiProfile, FighterSpec};
    use crate::input_buffer::RelDir;
    use crate::moves::{
        CancelTrigger, StarterRoute, TechniqueRoute, validate_starter_routes,
        validate_technique_routes,
    };

    const CUSTOM_TECHNIQUES: [TechniqueRoute; 3] = [
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::HEAVY,
            move_id: MoveId::ShockwaveSlam,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::HEAVY,
            move_id: MoveId::RepulsorBlast,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::GravityPullOrb,
        },
    ];
    const LONG_REACH_STARTERS: [StarterRoute; 2] = [
        StarterRoute {
            trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
            target: CancelTarget::Move(MoveId::ShockwaveSlam),
        },
        StarterRoute {
            trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
            target: CancelTarget::Move(MoveId::Rush1),
        },
    ];
    let custom = FighterSpec {
        label: "Custom Specialist",
        ground_techniques: &CUSTOM_TECHNIQUES,
        ground_starters: &LONG_REACH_STARTERS,
        ai_profile: AiProfile {
            preferred_distance: 4.5,
            aggression: 55,
            technique: 80,
            retreat: 40,
            risk: 50,
        },
        ..*fighter_spec(BRAWLER)
    };
    assert_eq!(
        validate_technique_routes(custom.ground_techniques, custom.stats.max_energy),
        Ok(())
    );
    assert_eq!(validate_starter_routes(custom.ground_starters), Ok(()));

    let physics = FighterPhysicsConfig::default_duel();
    let custom_opts = options::list_options(
        &custom,
        custom.stats.max_energy,
        ModifierTotals::new(),
        &physics,
        options::OptionContext::GroundedFree,
    );
    let default_opts = options::list_options(
        fighter_spec(BRAWLER),
        fighter_spec(BRAWLER).stats.max_energy,
        ModifierTotals::new(),
        &physics,
        options::OptionContext::GroundedFree,
    );

    // Custom fighter's melee starter reaches 3.65m; default starters max out at 3.45m.
    assert!(custom_opts.max_melee_reach() > default_opts.max_melee_reach());
    let mid_sit = neutral_situation(3.55);
    assert!(
        custom_opts
            .normals()
            .any(|opt| scoring::score(opt, mid_sit, custom.ai_profile) > 0),
        "custom longer-reach starter should score > 0 at 3.55m"
    );
    assert!(
        default_opts.normals().all(|opt| scoring::score(
            opt,
            mid_sit,
            fighter_spec(BRAWLER).ai_profile
        ) == 0),
        "default starters should all be out of reach at 3.55m"
    );

    // Every one of the three techniques (including the directional one) is picked at some distance.
    let mut picked = [false; 3];
    for distance in [2.5_f32, 7.5_f32] {
        let sit = neutral_situation(distance);
        let mut rng = rng::XorShift32::new(42);
        for _ in 0..200 {
            if let Some(opt) = scoring::pick_option(&custom_opts, sit, custom.ai_profile, &mut rng)
            {
                for (i, &route) in CUSTOM_TECHNIQUES.iter().enumerate() {
                    if opt.input == options::OptionInput::Technique(route) {
                        picked[i] = true;
                    }
                }
            }
        }
    }
    assert_eq!(
        picked,
        [true, true, true],
        "expected every custom technique to be picked at some distance: {picked:?}"
    );
}

#[test]
fn tactician_keeps_more_distance_and_uses_more_techniques_than_brawler() {
    fn mirror_metrics(archetype: FighterArchetype) -> (f64, f64) {
        let matches = 30_u32;
        let mut dist_sum = 0.0_f64;
        let mut fighting_ticks = 0_u64;
        let mut tech_uses = 0_u64;
        for seed in 1..=matches {
            let mut game = MatchSimulation::new(archetype, archetype);
            let mut p1 = AiBrain::new(AiLevel::Normal, seed);
            let mut p2 = AiBrain::new(AiLevel::Normal, seed.wrapping_mul(7919).wrapping_add(1));
            for _ in 0..30_000 {
                if matches!(game.phase(), MatchPhase::MatchOver { .. }) {
                    break;
                }
                let fighting = matches!(game.phase(), MatchPhase::Fighting { .. });
                let inputs = DualInputFrame {
                    p1: p1.decide_in_match(&game, FighterSlot::P1),
                    p2: p2.decide_in_match(&game, FighterSlot::P2),
                };
                let events = game.step(inputs);
                if fighting {
                    dist_sum += f64::from(game.arena().horizontal_distance());
                    fighting_ticks += 1;
                    for e in events.iter() {
                        if matches!(e, CombatEvent::TechniqueUsed { .. }) {
                            tech_uses += 1;
                        }
                    }
                }
            }
        }
        (
            dist_sum / fighting_ticks.max(1) as f64,
            tech_uses as f64 / f64::from(matches),
        )
    }

    let (brawler_dist, brawler_techs) = mirror_metrics(BRAWLER);
    let (tactician_dist, tactician_techs) = mirror_metrics(ZONER);
    assert!(
        tactician_dist > brawler_dist + 0.5,
        "Tactician avg distance ({tactician_dist:.2}m) should clearly exceed Brawler ({brawler_dist:.2}m)"
    );
    assert!(
        tactician_techs > brawler_techs + 2.0,
        "Tactician techniques/match ({tactician_techs:.2}) should clearly exceed Brawler ({brawler_techs:.2})"
    );
}

#[test]
fn difficulty_order_holds_in_mirrors_for_every_fighter() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    const MATCHES: u32 = 400;
    const HALF: u32 = MATCHES / 2;
    const PAIRS: [(AiLevel, AiLevel, u32); 2] = [
        (AiLevel::Normal, AiLevel::Easy, 300),
        (AiLevel::Hard, AiLevel::Normal, 232),
    ];

    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(6);

    for (f_idx, &fighter) in FighterArchetype::ALL.iter().enumerate() {
        for (p_idx, &(strong, weak, min_wins)) in PAIRS.iter().enumerate() {
            let base_seed = ((f_idx * PAIRS.len() + p_idx + 1) as u32) * 10_000;
            let next = AtomicUsize::new(0);
            let total_wins = AtomicUsize::new(0);
            thread::scope(|scope| {
                for _ in 0..workers {
                    let next_ref = &next;
                    let wins_ref = &total_wins;
                    scope.spawn(move || {
                        let mut local_wins = 0_usize;
                        loop {
                            let i = next_ref.fetch_add(1, Ordering::Relaxed) as u32;
                            if i >= MATCHES {
                                break;
                            }
                            let swapped = i >= HALF;
                            let (levels, strong_slot) = if swapped {
                                ((weak, strong), FighterSlot::P2)
                            } else {
                                ((strong, weak), FighterSlot::P1)
                            };
                            let seed = base_seed.wrapping_add(i.wrapping_mul(2)).wrapping_add(1);
                            let mut game = MatchSimulation::new(fighter, fighter);
                            let mut b1 = AiBrain::new(levels.0, seed);
                            let mut b2 =
                                AiBrain::new(levels.1, seed.wrapping_mul(7919).wrapping_add(1));
                            for _ in 0..60_000 {
                                if let MatchPhase::MatchOver { winner } = game.phase() {
                                    if winner == strong_slot {
                                        local_wins += 1;
                                    }
                                    break;
                                }
                                let inputs = DualInputFrame {
                                    p1: b1.decide_in_match(&game, FighterSlot::P1),
                                    p2: b2.decide_in_match(&game, FighterSlot::P2),
                                };
                                let _ = game.step(inputs);
                            }
                        }
                        wins_ref.fetch_add(local_wins, Ordering::Relaxed);
                    });
                }
            });
            let got = total_wins.load(Ordering::Relaxed) as u32;
            assert!(
                got >= min_wins,
                "{fighter:?} {strong:?} vs {weak:?}: won {got}/{MATCHES} (needed >= {min_wins})"
            );
        }
    }
}
