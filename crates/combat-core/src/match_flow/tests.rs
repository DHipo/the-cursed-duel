use super::*;
use crate::combat::ActionState;
use crate::fighters::brawler::ECHO_DETONATION;
use crate::impact::PlantedImpact;
use crate::input::PlayerInputFrame;

const LIGHT: PlayerInputFrame = PlayerInputFrame {
    light_just_pressed: true,
    ..PlayerInputFrame::NEUTRAL
};

fn both(input: PlayerInputFrame) -> DualInputFrame {
    DualInputFrame {
        p1: input,
        p2: input,
    }
}

fn step_n(game: &mut MatchSimulation, count: u16, inputs: DualInputFrame) {
    for _ in 0..count {
        let _ = game.step(inputs);
    }
}

fn new_match() -> MatchSimulation {
    MatchSimulation::new(FighterArchetype::Brawler, FighterArchetype::ArcaneZoner)
}

fn fighting() -> MatchSimulation {
    let mut game = new_match();
    step_n(&mut game, INTRO_TICKS, DualInputFrame::NEUTRAL);
    assert!(matches!(game.phase(), MatchPhase::Fighting { .. }));
    game
}

/// Leaves a fighter one tick away from being knocked out by a delayed echo.
fn doom(game: &mut MatchSimulation, victim: FighterSlot) {
    let fighter = game.arena.fighter_mut(victim);
    fighter.hp = 1;
    fighter.planted.plant(PlantedImpact {
        attacker: victim.opponent(),
        ticks_left: 1,
        impact: &ECHO_DETONATION,
        damage: ECHO_DETONATION.damage,
    });
}

fn win_round(game: &mut MatchSimulation, winner: FighterSlot) {
    doom(game, winner.opponent());
    let _ = game.step(DualInputFrame::NEUTRAL);
    assert!(matches!(game.phase(), MatchPhase::RoundOver { .. }));
    step_n(game, ROUND_OVER_TICKS, DualInputFrame::NEUTRAL);
}

#[test]
fn inputs_are_ignored_during_the_intro() {
    let mut game = new_match();
    let before = game.arena().clone();
    step_n(&mut game, INTRO_TICKS - 1, both(LIGHT));
    assert_eq!(game.arena(), &before);
    assert_eq!(game.phase(), MatchPhase::Intro { ticks_left: 1 });

    // The press on the last intro tick must not leak into the round either.
    let _ = game.step(both(LIGHT));
    step_n(&mut game, 10, DualInputFrame::NEUTRAL);
    assert!(game.arena().p1().locomotion().is_some());
}

#[test]
fn knock_out_awards_the_round_and_starts_the_next_one_fresh() {
    let mut game = fighting();
    doom(&mut game, FighterSlot::P2);
    let _ = game.step(DualInputFrame::NEUTRAL);
    assert_eq!(
        game.phase(),
        MatchPhase::RoundOver {
            outcome: RoundOutcome::Winner(FighterSlot::P1),
            end: RoundEnd::KnockOut,
            ticks_left: ROUND_OVER_TICKS,
        }
    );
    assert_eq!(game.wins(FighterSlot::P1), 1);
    assert_eq!(game.wins(FighterSlot::P2), 0);

    step_n(&mut game, ROUND_OVER_TICKS, DualInputFrame::NEUTRAL);
    assert_eq!(
        game.phase(),
        MatchPhase::Intro {
            ticks_left: INTRO_TICKS
        }
    );
    step_n(&mut game, INTRO_TICKS, DualInputFrame::NEUTRAL);
    assert_eq!(
        game.phase(),
        MatchPhase::Fighting {
            ticks_left: ROUND_TICKS
        }
    );
    assert_eq!(game.round_number(), 2);
    for slot in [FighterSlot::P1, FighterSlot::P2] {
        let fighter = game.arena().fighter(slot);
        let stats = fighter.stats();
        assert_eq!(fighter.hp, stats.max_hp);
        assert_eq!(fighter.energy, stats.starting_energy);
    }
    assert!(game.arena().projectiles().is_empty());
}

#[test]
fn second_round_win_ends_the_match() {
    let mut game = fighting();
    win_round(&mut game, FighterSlot::P2);
    step_n(&mut game, INTRO_TICKS, DualInputFrame::NEUTRAL);
    win_round(&mut game, FighterSlot::P2);

    let over = MatchPhase::MatchOver {
        winner: FighterSlot::P2,
    };
    assert_eq!(game.phase(), over);
    step_n(&mut game, 600, both(LIGHT));
    assert_eq!(game.phase(), over);
    assert_eq!(game.wins(FighterSlot::P2), ROUNDS_TO_WIN);
    assert_eq!(game.wins(FighterSlot::P1), 0);
}

#[test]
fn simultaneous_knock_out_is_a_draw_and_replays_the_round() {
    let mut game = fighting();
    doom(&mut game, FighterSlot::P1);
    doom(&mut game, FighterSlot::P2);
    let _ = game.step(DualInputFrame::NEUTRAL);
    assert_eq!(
        game.phase(),
        MatchPhase::RoundOver {
            outcome: RoundOutcome::Draw,
            end: RoundEnd::KnockOut,
            ticks_left: ROUND_OVER_TICKS,
        }
    );
    step_n(&mut game, ROUND_OVER_TICKS, DualInputFrame::NEUTRAL);
    assert_eq!(game.round_number(), 1);
    assert_eq!(game.wins(FighterSlot::P1), 0);
    assert_eq!(game.wins(FighterSlot::P2), 0);
}

fn outcome_on_time_up(p1_hp: u16, p2_hp: u16) -> MatchPhase {
    let mut game = fighting();
    game.arena.fighter_mut(FighterSlot::P1).hp = p1_hp;
    game.arena.fighter_mut(FighterSlot::P2).hp = p2_hp;
    step_n(&mut game, ROUND_TICKS - 1, DualInputFrame::NEUTRAL);
    assert_eq!(game.phase(), MatchPhase::Fighting { ticks_left: 1 });
    let _ = game.step(DualInputFrame::NEUTRAL);
    game.phase()
}

#[test]
fn time_up_goes_to_the_healthier_fighter() {
    for (p1_hp, p2_hp, winner) in [(500, 499, FighterSlot::P1), (1, 1000, FighterSlot::P2)] {
        assert_eq!(
            outcome_on_time_up(p1_hp, p2_hp),
            MatchPhase::RoundOver {
                outcome: RoundOutcome::Winner(winner),
                end: RoundEnd::TimeUp,
                ticks_left: ROUND_OVER_TICKS,
            }
        );
    }
}

#[test]
fn time_up_with_equal_health_is_a_draw() {
    assert_eq!(
        outcome_on_time_up(700, 700),
        MatchPhase::RoundOver {
            outcome: RoundOutcome::Draw,
            end: RoundEnd::TimeUp,
            ticks_left: ROUND_OVER_TICKS,
        }
    );
}

#[test]
fn knock_out_on_the_last_tick_beats_the_clock() {
    let mut game = fighting();
    step_n(&mut game, ROUND_TICKS - 1, DualInputFrame::NEUTRAL);
    doom(&mut game, FighterSlot::P1);
    let _ = game.step(DualInputFrame::NEUTRAL);
    assert!(matches!(
        game.phase(),
        MatchPhase::RoundOver {
            outcome: RoundOutcome::Winner(FighterSlot::P2),
            end: RoundEnd::KnockOut,
            ..
        }
    ));
}

#[test]
fn hits_after_the_knock_out_cannot_change_the_outcome() {
    let mut game = fighting();
    doom(&mut game, FighterSlot::P2);
    let _ = game.step(DualInputFrame::NEUTRAL);
    doom(&mut game, FighterSlot::P1);
    let _ = game.step(DualInputFrame::NEUTRAL);
    assert!(game.arena().p1().is_knocked_out());
    assert!(matches!(
        game.phase(),
        MatchPhase::RoundOver {
            outcome: RoundOutcome::Winner(FighterSlot::P1),
            ..
        }
    ));
    step_n(&mut game, ROUND_OVER_TICKS, DualInputFrame::NEUTRAL);
    assert_eq!(game.wins(FighterSlot::P1), 1);
    assert_eq!(game.wins(FighterSlot::P2), 0);
}

#[test]
fn button_held_across_rounds_does_not_attack_on_its_own() {
    let mut game = fighting();
    let held_heavy = both(PlayerInputFrame {
        heavy_down: true,
        ..PlayerInputFrame::NEUTRAL
    });
    doom(&mut game, FighterSlot::P2);
    let _ = game.step(both(PlayerInputFrame {
        heavy_just_pressed: true,
        heavy_down: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    step_n(&mut game, ROUND_OVER_TICKS + INTRO_TICKS + 30, held_heavy);
    assert_eq!(game.round_number(), 2);
    for slot in [FighterSlot::P1, FighterSlot::P2] {
        assert!(matches!(
            game.arena().fighter(slot).action,
            ActionState::Locomotion(_)
        ));
    }
}

#[test]
fn restart_begins_a_new_match_from_zero() {
    let mut game = fighting();
    win_round(&mut game, FighterSlot::P1);
    game.restart();
    assert_eq!(game, new_match());
}

#[test]
fn changing_fighters_also_restarts_the_match() {
    let mut game = fighting();
    win_round(&mut game, FighterSlot::P1);
    game.set_archetypes(FighterArchetype::ArcaneZoner, FighterArchetype::ArcaneZoner);
    assert_eq!(
        game,
        MatchSimulation::new(FighterArchetype::ArcaneZoner, FighterArchetype::ArcaneZoner)
    );
}
