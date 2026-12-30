//! Pure top-level screen state machine (`Select` <-> `Fight`) with zero Godot dependencies.

use combat_core::{FighterArchetype, FighterSelect};

use crate::input_poller::{P2ControlMode, PolledFrame};
use crate::session::{MatchSession, SessionSignal};
use crate::ui::menu::MenuCursor;
use crate::ui::select::SelectViewModel;

/// Active top-level screen of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Select,
    Fight,
}

/// Pure application flow coordinating character selection and match sessions.
pub struct GameFlow {
    screen: Screen,
    select: FighterSelect,
    rival_menu: MenuCursor<P2ControlMode>,
    pads_connected: [bool; 2],
    session: MatchSession,
}

impl Default for GameFlow {
    fn default() -> Self {
        Self::new()
    }
}

impl GameFlow {
    #[must_use]
    pub fn new() -> Self {
        let all = FighterArchetype::ALL;
        let p1 = all[0];
        let p2 = all[1 % all.len()];
        let rival = P2ControlMode::DEFAULT_RIVAL;
        Self {
            screen: Screen::Select,
            select: FighterSelect::new(rival.select_control(), p1, p2),
            rival_menu: MenuCursor::with_selected(&P2ControlMode::SELECT_ORDER, rival),
            pads_connected: [false; 2],
            session: MatchSession::new(),
        }
    }

    #[must_use]
    pub const fn screen(&self) -> Screen {
        self.screen
    }

    #[must_use]
    pub const fn session(&self) -> &MatchSession {
        &self.session
    }

    #[must_use]
    pub fn select_model(&self) -> SelectViewModel {
        SelectViewModel::from_state(
            &self.select,
            self.rival_menu.selected(),
            self.pads_connected,
        )
    }

    pub fn step(&mut self, polled: PolledFrame) {
        self.pads_connected = polled.pads_connected;
        match self.screen {
            Screen::Select => {
                let prev_rival = self.rival_menu.selected();
                self.rival_menu
                    .step_move(polled.select.rival_prev, polled.select.rival_next);
                let rival = self.rival_menu.selected();
                if rival != prev_rival {
                    self.select.set_control(rival.select_control());
                }
                self.select.step(polled.select.p1, polled.select.p2);
                if let Some((p1, p2)) = self.select.picks() {
                    self.session.start_match(p1, p2, rival);
                    self.screen = Screen::Fight;
                }
            }
            Screen::Fight => {
                if self.session.step(polled) == SessionSignal::ReturnToSelect {
                    self.return_to_select();
                }
            }
        }
    }

    fn return_to_select(&mut self) {
        let (p1, p2) = self.session.fighters();
        let rival = self.session.p2_mode();
        self.rival_menu.select(rival);
        self.select = FighterSelect::new(rival.select_control(), p1, p2);
        self.screen = Screen::Select;
    }
}

#[cfg(test)]
mod tests {
    use combat_core::{
        ActionState, AiLevel, FighterSlot, INTRO_TICKS, LocomotionState, MatchPhase, SelectControl,
        SelectInput,
    };
    use godot::global::{JoyButton, Key};

    use super::*;
    use crate::input_poller::{Buttons, InputPoller, RawInputSnapshot, SelectButtonSnapshot};
    use crate::ui::match_over::MatchOverMenuItem;
    use crate::ui::pause::PauseMenuItem;

    fn select_frame(p1: SelectInput, p2: SelectInput) -> PolledFrame {
        let mut f = PolledFrame::default();
        f.select.p1 = p1;
        f.select.p2 = p2;
        f
    }

    #[test]
    fn game_starts_on_select_and_does_not_advance_simulation() {
        let mut flow = GameFlow::new();
        assert_eq!(flow.screen(), Screen::Select);
        let model = flow.select_model();
        assert_eq!(model.rival, P2ControlMode::Ai(AiLevel::Normal));
        assert_eq!(model.control, SelectControl::P1ChoosesBoth);
        assert!(flow.session().game().arena().tick().0 == 0);

        for _ in 0..120 {
            flow.step(PolledFrame::default());
        }
        assert_eq!(flow.screen(), Screen::Select);
        assert_eq!(flow.session().game().arena().tick().0, 0);
    }

    #[test]
    fn confirming_both_sides_starts_fight_and_returning_keeps_choices_and_rival() {
        let mut flow = GameFlow::new();
        let all = FighterArchetype::ALL;
        assert_eq!(flow.select_model().p1.name, all[0].label());
        assert_eq!(flow.select_model().p2.name, all[1 % all.len()].label());

        // Move P1 to second fighter, confirm P1, confirm P2 (mirror of second fighter).
        flow.step(select_frame(
            SelectInput {
                next: true,
                ..SelectInput::default()
            },
            SelectInput::default(),
        ));
        flow.step(select_frame(
            SelectInput {
                confirm: true,
                ..SelectInput::default()
            },
            SelectInput::default(),
        ));
        assert_eq!(flow.screen(), Screen::Select);

        flow.step(select_frame(
            SelectInput {
                confirm: true,
                ..SelectInput::default()
            },
            SelectInput::default(),
        ));
        assert_eq!(flow.screen(), Screen::Fight);
        assert_eq!(flow.session().fighters(), (all[1], all[1]));
        assert_eq!(flow.session().p2_mode(), P2ControlMode::Ai(AiLevel::Normal));
        assert!(flow.session().has_p2_brain());

        // Cycle rival in fight with F2, then come back with F3.
        let mut f2 = PolledFrame::default();
        f2.debug.cycle_p2_mode_just_pressed = true;
        flow.step(f2);
        let updated_rival = flow.session().p2_mode();
        assert_eq!(updated_rival, P2ControlMode::Ai(AiLevel::Hard));

        let mut f3 = PolledFrame::default();
        f3.debug.open_select_just_pressed = true;
        flow.step(f3);
        assert_eq!(flow.screen(), Screen::Select);
        let back_model = flow.select_model();
        assert_eq!(back_model.p1.name, all[1].label());
        assert_eq!(back_model.p2.name, all[1].label());
        assert_eq!(back_model.rival, updated_rival);
        assert_eq!(back_model.control, SelectControl::P1ChoosesBoth);
    }

    #[test]
    fn rival_mode_cycles_through_all_six_and_maps_to_control_mode_and_brain() {
        let mut flow = GameFlow::new();
        assert_eq!(
            flow.select_model().rival,
            P2ControlMode::Ai(AiLevel::Normal)
        );

        // Step down through the remaining rivals and verify control mode + brain on fight start.
        for expected in [
            P2ControlMode::Ai(AiLevel::Hard),
            P2ControlMode::Manual2P,
            P2ControlMode::DummyStand,
            P2ControlMode::DummyAutoGuard,
            P2ControlMode::Ai(AiLevel::Easy),
            P2ControlMode::Ai(AiLevel::Normal),
        ] {
            let mut next_rival = PolledFrame::default();
            next_rival.select.rival_next = true;
            flow.step(next_rival);
            let m = flow.select_model();
            assert_eq!(m.rival, expected);
            assert_eq!(m.control, expected.select_control());

            // Confirm both sides (using P2 when Manual2P, P1 twice otherwise).
            if expected == P2ControlMode::Manual2P {
                flow.step(select_frame(
                    SelectInput {
                        confirm: true,
                        ..SelectInput::default()
                    },
                    SelectInput {
                        confirm: true,
                        ..SelectInput::default()
                    },
                ));
            } else {
                flow.step(select_frame(
                    SelectInput {
                        confirm: true,
                        ..SelectInput::default()
                    },
                    SelectInput::default(),
                ));
                flow.step(select_frame(
                    SelectInput {
                        confirm: true,
                        ..SelectInput::default()
                    },
                    SelectInput::default(),
                ));
            }
            assert_eq!(flow.screen(), Screen::Fight);
            assert_eq!(flow.session().p2_mode(), expected);
            assert_eq!(
                flow.session().has_p2_brain(),
                matches!(expected, P2ControlMode::Ai(_))
            );

            // Return to select via pause menu -> "Elegir personajes".
            let mut f1 = PolledFrame::default();
            f1.debug.toggle_pause_just_pressed = true;
            flow.step(f1);
            let mut down = PolledFrame::default();
            down.menu.down_just_pressed = true;
            flow.step(down);
            flow.step(down);
            assert_eq!(
                flow.session().pause_model().selected,
                PauseMenuItem::ChooseFighters
            );
            let mut accept = PolledFrame::default();
            accept.menu.accept_just_pressed = true;
            flow.step(accept);
            assert_eq!(flow.screen(), Screen::Select);
            assert_eq!(flow.select_model().rival, expected);
        }
    }

    #[test]
    fn confirming_press_held_across_transition_never_leaks_into_fight() {
        let mut flow = GameFlow::new();
        let mut poller = InputPoller::default();

        // Confirm P1 with J.
        poller.latch_key(Key::J);
        flow.step(poller.poll_snapshot(RawInputSnapshot {
            p1_down: Buttons::LIGHT,
            select_down: SelectButtonSnapshot {
                p1_confirm: true,
                ..SelectButtonSnapshot::default()
            },
            ..RawInputSnapshot::default()
        }));
        // Release J.
        flow.step(poller.poll_snapshot(RawInputSnapshot::default()));
        assert_eq!(flow.screen(), Screen::Select);

        // Press and hold J for 3 ticks to confirm P2 and enter fight.
        poller.latch_key(Key::J);
        for tick in 0..3 {
            let f = poller.poll_snapshot(RawInputSnapshot {
                p1_down: Buttons::LIGHT,
                select_down: SelectButtonSnapshot {
                    p1_confirm: true,
                    ..SelectButtonSnapshot::default()
                },
                ..RawInputSnapshot::default()
            });
            flow.step(f);
            assert_eq!(flow.screen(), Screen::Fight);
            if tick == 0 {
                // Confirming tick did not advance the simulation at all.
                assert_eq!(flow.session().game().arena().tick().0, 0);
                assert!(matches!(
                    flow.session().game().phase(),
                    MatchPhase::Intro {
                        ticks_left: INTRO_TICKS
                    }
                ));
            }
            assert_eq!(
                flow.session().game().arena().p1().action,
                ActionState::Locomotion(LocomotionState::GroundedFree),
                "confirming J leaked into P1 action on tick {tick}"
            );
        }

        // Also verify Space and Pad A confirming in Manual2P mode.
        let mut f3 = PolledFrame::default();
        f3.debug.open_select_just_pressed = true;
        flow.step(f3);
        let mut next_rival = PolledFrame::default();
        next_rival.select.rival_next = true;
        flow.step(next_rival); // Hard
        flow.step(next_rival); // Manual2P
        assert_eq!(flow.select_model().rival, P2ControlMode::Manual2P);

        let mut poller2 = InputPoller::default();
        poller2.latch_key(Key::SPACE);
        poller2.latch_pad(1, JoyButton::A);
        for tick in 0..3 {
            let f = poller2.poll_snapshot(RawInputSnapshot {
                p1_down: Buttons::JUMP,
                p2_down: Buttons::JUMP,
                select_down: SelectButtonSnapshot {
                    p1_confirm: true,
                    p2_confirm: true,
                    ..SelectButtonSnapshot::default()
                },
                ..RawInputSnapshot::default()
            });
            flow.step(f);
            assert_eq!(flow.screen(), Screen::Fight);
            assert_eq!(
                flow.session().game().arena().p1().action,
                ActionState::Locomotion(LocomotionState::GroundedFree),
                "confirming Space leaked on tick {tick}"
            );
            assert_eq!(
                flow.session().game().arena().p2().action,
                ActionState::Locomotion(LocomotionState::GroundedFree),
                "confirming Pad A leaked on tick {tick}"
            );
        }
    }

    #[test]
    fn match_over_menu_offers_rematch_and_choose_fighters() {
        let mut flow = GameFlow::new();
        // Switch rival to DummyStand so P1 can win cleanly, then start match.
        let mut next_rival = PolledFrame::default();
        next_rival.select.rival_next = true;
        flow.step(next_rival); // Hard
        flow.step(next_rival); // Manual2P
        flow.step(next_rival); // DummyStand
        assert_eq!(flow.select_model().rival, P2ControlMode::DummyStand);

        flow.step(select_frame(
            SelectInput {
                confirm: true,
                ..SelectInput::default()
            },
            SelectInput::default(),
        ));
        flow.step(select_frame(
            SelectInput {
                confirm: true,
                ..SelectInput::default()
            },
            SelectInput::default(),
        ));
        assert_eq!(flow.screen(), Screen::Fight);

        // Drive P1 to walk in and jab P2 through two rounds until MatchOver.
        for tick in 0..6000 {
            if matches!(flow.session().game().phase(), MatchPhase::MatchOver { .. }) {
                break;
            }
            let mut f = PolledFrame::default();
            f.fighters.p1.movement.forward = 1.0;
            f.fighters.p1.light_just_pressed = tick % 12 == 0;
            flow.step(f);
        }
        assert!(matches!(
            flow.session().game().phase(),
            MatchPhase::MatchOver {
                winner: FighterSlot::P1
            }
        ));
        let mo = flow.session().match_over_model();
        assert!(mo.visible);
        assert_eq!(mo.selected, MatchOverMenuItem::Rematch);
        assert_eq!(flow.session().hud_model().announcement, None);

        // Choosing "Revancha" restarts the match and hides match-over menu.
        let mut accept = PolledFrame::default();
        accept.menu.accept_just_pressed = true;
        flow.step(accept);
        assert_eq!(flow.screen(), Screen::Fight);
        assert!(!flow.session().match_over_model().visible);
        assert!(matches!(
            flow.session().game().phase(),
            MatchPhase::Intro { .. }
        ));

        // Win again, then choose "Elegir personajes" -> returns to Select.
        for tick in 0..6000 {
            if matches!(flow.session().game().phase(), MatchPhase::MatchOver { .. }) {
                break;
            }
            let mut f = PolledFrame::default();
            f.fighters.p1.movement.forward = 1.0;
            f.fighters.p1.light_just_pressed = tick % 12 == 0;
            flow.step(f);
        }
        assert!(flow.session().match_over_model().visible);
        let mut down = PolledFrame::default();
        down.menu.down_just_pressed = true;
        flow.step(down);
        assert_eq!(
            flow.session().match_over_model().selected,
            MatchOverMenuItem::ChooseFighters
        );
        flow.step(accept);
        assert_eq!(flow.screen(), Screen::Select);
    }
}
