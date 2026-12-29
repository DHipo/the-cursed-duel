use combat_core::{
    FighterArchetype, FighterSelect, FighterSlot, Matchup, MatchupOutlook, PowerTier,
    SelectControl, SelectInput, matchup,
};

const NONE: SelectInput = SelectInput {
    previous: false,
    next: false,
    confirm: false,
    back: false,
};
const NEXT: SelectInput = SelectInput { next: true, ..NONE };
const PREVIOUS: SelectInput = SelectInput {
    previous: true,
    ..NONE
};
const CONFIRM: SelectInput = SelectInput {
    confirm: true,
    ..NONE
};
const BACK: SelectInput = SelectInput { back: true, ..NONE };

const FIRST: FighterArchetype = FighterArchetype::ALL[0];
const SECOND: FighterArchetype = FighterArchetype::ALL[1];

fn select(control: SelectControl) -> FighterSelect {
    FighterSelect::new(control, FIRST, FIRST)
}

#[test]
fn the_cursor_visits_every_fighter_and_wraps_both_ways() {
    let mut forward = select(SelectControl::EachPlayer);
    let mut backward = forward;
    for step in 1..=FighterArchetype::ALL.len() {
        forward.step(NEXT, NONE);
        backward.step(PREVIOUS, NONE);
        let len = FighterArchetype::ALL.len();
        assert_eq!(
            forward.highlighted(FighterSlot::P1),
            FighterArchetype::ALL[step % len]
        );
        assert_eq!(
            backward.highlighted(FighterSlot::P1),
            FighterArchetype::ALL[(len - step) % len]
        );
    }
    assert_eq!(forward.highlighted(FighterSlot::P2), FIRST);
}

#[test]
fn opposite_directions_together_do_not_move() {
    let mut screen = select(SelectControl::EachPlayer);
    screen.step(
        SelectInput {
            previous: true,
            ..NEXT
        },
        NONE,
    );
    assert_eq!(screen.highlighted(FighterSlot::P1), FIRST);
}

#[test]
fn each_player_chooses_only_their_own_side() {
    let mut screen = select(SelectControl::EachPlayer);
    assert!(screen.is_choosing(FighterSlot::P1) && screen.is_choosing(FighterSlot::P2));
    screen.step(CONFIRM, NEXT);
    assert!(screen.is_confirmed(FighterSlot::P1));
    assert!(!screen.is_choosing(FighterSlot::P1));
    assert_eq!(screen.picks(), None);
    // P1 is done, so its keys no longer change anything.
    screen.step(NEXT, NONE);
    assert_eq!(screen.highlighted(FighterSlot::P1), FIRST);
    screen.step(NONE, CONFIRM);
    assert_eq!(screen.picks(), Some((FIRST, SECOND)));
}

#[test]
fn p1_chooses_its_fighter_and_then_the_rival() {
    let mut screen = select(SelectControl::P1ChoosesBoth);
    assert!(!screen.is_choosing(FighterSlot::P2));
    screen.step(NEXT, CONFIRM);
    assert!(!screen.is_confirmed(FighterSlot::P2), "P2 has no say here");
    screen.step(CONFIRM, NONE);
    assert_eq!(screen.picks(), None, "one press confirms one side");
    assert!(screen.is_choosing(FighterSlot::P2));
    screen.step(NEXT, NONE);
    screen.step(CONFIRM, NONE);
    assert_eq!(screen.picks(), Some((SECOND, SECOND)));
}

#[test]
fn back_undoes_the_last_confirmation() {
    let mut screen = select(SelectControl::P1ChoosesBoth);
    screen.step(BACK, NONE);
    assert_eq!(screen, select(SelectControl::P1ChoosesBoth));
    screen.step(CONFIRM, NONE);
    screen.step(BACK, NONE);
    assert!(screen.is_choosing(FighterSlot::P1));

    let mut screen = select(SelectControl::EachPlayer);
    screen.step(CONFIRM, NONE);
    screen.step(NONE, BACK);
    assert!(screen.is_confirmed(FighterSlot::P1));
    screen.step(BACK, NONE);
    assert!(!screen.is_confirmed(FighterSlot::P1));
}

#[test]
fn changing_who_chooses_keeps_what_was_chosen() {
    let mut screen = select(SelectControl::P1ChoosesBoth);
    screen.step(CONFIRM, NONE);
    screen.set_control(SelectControl::EachPlayer);
    assert!(screen.is_confirmed(FighterSlot::P1));
    screen.step(NONE, CONFIRM);
    assert!(screen.picks().is_some());
}

#[test]
fn the_warning_grows_with_the_power_gap_and_names_the_stronger_side() {
    use PowerTier::{Apex, High, Low, Modest, Standard};
    for (weak, strong, outlook) in [
        (Low, Modest, MatchupOutlook::Favored),
        (Standard, High, MatchupOutlook::Favored),
        (Modest, High, MatchupOutlook::Lopsided),
        (Low, High, MatchupOutlook::Hopeless),
        (Low, Apex, MatchupOutlook::Hopeless),
    ] {
        for (p1, p2, side) in [
            (weak, strong, FighterSlot::P2),
            (strong, weak, FighterSlot::P1),
        ] {
            assert_eq!(
                matchup(p1, p2),
                Matchup {
                    outlook,
                    stronger: Some(side)
                }
            );
        }
        assert_eq!(matchup(weak, weak).outlook, MatchupOutlook::Even);
        assert_eq!(matchup(weak, weak).stronger, None);
    }
}
