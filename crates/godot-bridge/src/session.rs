//! Pure match session controller managing pause, pause menu, match-over menu, lab toggle, stepping, and inputs.

use combat_core::{
    AiBrain, FighterArchetype, FighterSlot, MatchPhase, MatchSimulation, PlayerInputFrame,
};

use crate::input_poller::{P2ControlMode, PolledFrame};
use crate::ui::lab::{LabEvent, LabModel};
use crate::ui::match_over::{MatchOverMenu, MatchOverMenuItem, MatchOverViewModel};
use crate::ui::model::{HudModel, HudTracker, NoticeKind};
use crate::ui::pause::{PauseAction, PauseMenu, PauseMenuItem};

/// Screen-level outcome returned from `MatchSession::step`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionSignal {
    Stay,
    ReturnToSelect,
}

/// Snapshot of state needed by the pause screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PauseViewModel {
    pub visible: bool,
    pub selected: PauseMenuItem,
    pub p1_archetype: FighterArchetype,
    pub p2_archetype: FighterArchetype,
    pub p2_is_human: bool,
    pub pads_connected: [bool; 2],
}

/// Pure session state driven by `GameFlow` on each 60 Hz physics tick during a fight.
pub struct MatchSession {
    game: MatchSimulation,
    p2_mode: P2ControlMode,
    p2_brain: Option<AiBrain>,
    /// Seeds the AI, so every match plays differently but can be reproduced.
    matches_started: u32,
    paused: bool,
    lab_visible: bool,
    pause_menu: PauseMenu,
    match_over_menu: MatchOverMenu,
    was_match_over: bool,
    pads_connected: [bool; 2],
    last_event: LabEvent,
    hud_tracker: HudTracker,
}

impl Default for MatchSession {
    fn default() -> Self {
        Self::new()
    }
}

impl MatchSession {
    #[must_use]
    pub fn new() -> Self {
        let all = FighterArchetype::ALL;
        let p1_arch = all[0];
        let p2_arch = all[1 % all.len()];
        Self {
            game: MatchSimulation::new(p1_arch, p2_arch),
            p2_mode: P2ControlMode::default(),
            p2_brain: None,
            matches_started: 0,
            paused: false,
            lab_visible: false,
            pause_menu: PauseMenu::new(),
            match_over_menu: MatchOverMenu::new(),
            was_match_over: false,
            pads_connected: [false; 2],
            last_event: LabEvent::Ready,
            hud_tracker: HudTracker::new(),
        }
    }

    /// Starts a fresh match with the chosen fighters and rival mode.
    pub fn start_match(
        &mut self,
        p1: FighterArchetype,
        p2: FighterArchetype,
        p2_mode: P2ControlMode,
    ) {
        self.game.set_archetypes(p1, p2);
        self.p2_mode = p2_mode;
        self.wake_p2_brain();
        self.paused = false;
        self.pause_menu.reset();
        self.match_over_menu.reset();
        self.was_match_over = false;
        self.hud_tracker.on_reset();
        self.last_event = LabEvent::MatchupChanged(p1, p2);
    }

    #[must_use]
    pub const fn game(&self) -> &MatchSimulation {
        &self.game
    }

    #[must_use]
    pub fn fighters(&self) -> (FighterArchetype, FighterArchetype) {
        let arena = self.game.arena();
        (arena.p1().archetype, arena.p2().archetype)
    }

    #[must_use]
    pub const fn p2_mode(&self) -> P2ControlMode {
        self.p2_mode
    }

    #[cfg(test)]
    #[must_use]
    pub const fn has_p2_brain(&self) -> bool {
        self.p2_brain.is_some()
    }

    #[cfg(test)]
    #[must_use]
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    #[must_use]
    pub const fn is_lab_visible(&self) -> bool {
        self.lab_visible
    }

    #[must_use]
    pub const fn is_pause_overlay_open(&self) -> bool {
        self.paused && !self.lab_visible
    }

    #[must_use]
    pub const fn is_match_over_overlay_open(&self) -> bool {
        matches!(self.game.phase(), MatchPhase::MatchOver { .. }) && !self.is_pause_overlay_open()
    }

    pub fn step(&mut self, polled: PolledFrame) -> SessionSignal {
        self.pads_connected = polled.pads_connected;

        if polled.debug.open_select_just_pressed {
            self.paused = false;
            return SessionSignal::ReturnToSelect;
        }
        if polled.debug.cycle_p2_mode_just_pressed {
            self.p2_mode = self.p2_mode.next();
            self.wake_p2_brain();
            self.hud_tracker
                .show_notice(NoticeKind::P2Mode(self.p2_mode));
            self.last_event = LabEvent::P2ModeChanged(self.p2_mode);
        }
        if polled.debug.toggle_lab_text_just_pressed {
            self.lab_visible = !self.lab_visible;
            if self.is_pause_overlay_open() {
                self.pause_menu.reset();
            }
            self.hud_tracker
                .show_notice(NoticeKind::LabVisibility(self.lab_visible));
        }

        if polled.debug.reset_just_pressed {
            self.restart_match();
            self.hud_tracker.show_notice(NoticeKind::MatchRestarted);
            if self.is_pause_overlay_open() {
                self.paused = false;
            }
            return SessionSignal::Stay;
        }

        if self.is_pause_overlay_open() {
            match self
                .pause_menu
                .handle_input(polled.menu, polled.debug.toggle_pause_just_pressed)
            {
                PauseAction::Continue => self.paused = false,
                PauseAction::RestartMatch => {
                    self.restart_match();
                    self.paused = false;
                }
                PauseAction::ChooseFighters => {
                    self.paused = false;
                    return SessionSignal::ReturnToSelect;
                }
                PauseAction::None => {}
            }
            return SessionSignal::Stay;
        }

        if self.is_match_over_overlay_open() {
            if !self.was_match_over {
                self.match_over_menu.reset();
                self.was_match_over = true;
            }
            match self.match_over_menu.handle_input(polled.menu) {
                Some(MatchOverMenuItem::Rematch) => {
                    self.restart_match();
                    return SessionSignal::Stay;
                }
                Some(MatchOverMenuItem::ChooseFighters) => {
                    return SessionSignal::ReturnToSelect;
                }
                None => {}
            }
            return SessionSignal::Stay;
        }

        if polled.debug.toggle_pause_just_pressed {
            self.paused = !self.paused;
            if self.is_pause_overlay_open() {
                self.pause_menu.reset();
            }
            return SessionSignal::Stay;
        }

        let should_step =
            !self.paused || (self.lab_visible && polled.debug.step_one_tick_just_pressed);
        if should_step {
            let mut inputs = polled.fighters;
            inputs.p2 = self.p2_input(inputs.p2);
            let events = self.game.step(inputs);
            self.hud_tracker.on_tick(&self.game, events);
            for event in events.iter() {
                self.last_event = LabEvent::Combat(event);
            }
            let now_over = matches!(self.game.phase(), MatchPhase::MatchOver { .. });
            if now_over && !self.was_match_over {
                self.match_over_menu.reset();
            }
            self.was_match_over = now_over;
        }
        SessionSignal::Stay
    }

    #[must_use]
    pub fn hud_model(&self) -> HudModel {
        let mut model =
            self.hud_tracker
                .model(&self.game, self.paused && self.lab_visible, self.p2_mode);
        if self.is_pause_overlay_open() || self.is_match_over_overlay_open() {
            model.announcement = None;
        }
        model
    }

    #[must_use]
    pub fn pause_model(&self) -> PauseViewModel {
        let arena = self.game.arena();
        PauseViewModel {
            visible: self.is_pause_overlay_open(),
            selected: self.pause_menu.selected(),
            p1_archetype: arena.p1().archetype,
            p2_archetype: arena.p2().archetype,
            p2_is_human: self.p2_mode.is_human(),
            pads_connected: self.pads_connected,
        }
    }

    #[must_use]
    pub fn match_over_model(&self) -> MatchOverViewModel {
        let winner = match self.game.phase() {
            MatchPhase::MatchOver { winner } => {
                let arena = self.game.arena();
                let archetype = match winner {
                    FighterSlot::P1 => arena.p1().archetype,
                    FighterSlot::P2 => arena.p2().archetype,
                };
                Some((winner, archetype))
            }
            _ => None,
        };
        MatchOverViewModel {
            visible: self.is_match_over_overlay_open(),
            winner,
            selected: self.match_over_menu.selected(),
        }
    }

    #[must_use]
    pub fn lab_model(&self) -> LabModel {
        LabModel::from_state(
            self.game.arena(),
            self.paused,
            self.p2_mode,
            self.last_event,
        )
    }

    fn restart_match(&mut self) {
        self.game.restart();
        self.wake_p2_brain();
        self.match_over_menu.reset();
        self.was_match_over = false;
        self.hud_tracker.on_reset();
        self.last_event = LabEvent::MatchRestarted;
    }

    fn wake_p2_brain(&mut self) {
        self.matches_started = self.matches_started.wrapping_add(1);
        self.p2_brain = match self.p2_mode {
            P2ControlMode::Ai(level) => Some(AiBrain::new(level, self.matches_started)),
            P2ControlMode::DummyStand | P2ControlMode::DummyAutoGuard | P2ControlMode::Manual2P => {
                None
            }
        };
    }

    fn p2_input(&mut self, manual: PlayerInputFrame) -> PlayerInputFrame {
        match (self.p2_mode, self.p2_brain.as_mut()) {
            (P2ControlMode::Manual2P, _) => manual,
            (P2ControlMode::DummyAutoGuard, _) => PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
            (P2ControlMode::Ai(_), Some(brain)) => {
                brain.decide_in_match(&self.game, FighterSlot::P2)
            }
            (P2ControlMode::Ai(_), None) | (P2ControlMode::DummyStand, _) => {
                PlayerInputFrame::NEUTRAL
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use combat_core::{ActionState, INTRO_TICKS, LocomotionState, MatchPhase};
    use godot::global::{JoyButton, Key};

    use super::*;
    use crate::input_poller::{
        Buttons, DebugButtonSnapshot, InputPoller, MenuButtonSnapshot, RawInputSnapshot,
    };
    use crate::ui::model::AnnouncementModel;

    fn advance_into_fighting(session: &mut MatchSession) {
        for _ in 0..INTRO_TICKS {
            session.step(PolledFrame::default());
        }
        assert!(matches!(
            session.game().phase(),
            MatchPhase::Fighting { .. }
        ));
    }

    #[test]
    fn f1_opens_pause_overlay_when_lab_off_and_shows_pause_banner_when_lab_on() {
        let mut session = MatchSession::new();
        advance_into_fighting(&mut session);

        // Lab off: F1 pauses and opens the pause overlay without showing the fight HUD PAUSA banner.
        let mut f1 = PolledFrame::default();
        f1.debug.toggle_pause_just_pressed = true;
        session.step(f1);
        assert!(session.is_paused());
        assert!(session.is_pause_overlay_open());
        assert!(!session.is_lab_visible());
        assert_ne!(
            session.hud_model().announcement,
            Some(AnnouncementModel::Paused)
        );

        // Close pause with F1 again.
        session.step(f1);
        assert!(!session.is_paused());
        assert!(!session.is_pause_overlay_open());

        // Turn lab on with F5, then press F1: paused WITHOUT pause overlay, showing PAUSA banner.
        let mut f5 = PolledFrame::default();
        f5.debug.toggle_lab_text_just_pressed = true;
        session.step(f5);
        assert!(session.is_lab_visible());

        session.step(f1);
        assert!(session.is_paused());
        assert!(!session.is_pause_overlay_open());
        assert_eq!(
            session.hud_model().announcement,
            Some(AnnouncementModel::Paused)
        );
    }

    #[test]
    fn step_only_advances_while_paused_with_lab_on() {
        let mut session = MatchSession::new();
        advance_into_fighting(&mut session);

        let mut step_frame = PolledFrame::default();
        step_frame.debug.step_one_tick_just_pressed = true;

        // While running, pressing step does NOT double-step: tick increases by 1.
        let before_run = session.game().arena().tick().0;
        session.step(step_frame);
        assert_eq!(session.game().arena().tick().0, before_run + 1);

        // While paused with lab OFF (pause menu open), step does nothing.
        let mut f1 = PolledFrame::default();
        f1.debug.toggle_pause_just_pressed = true;
        session.step(f1);
        let paused_menu_tick = session.game().arena().tick().0;
        session.step(step_frame);
        assert_eq!(session.game().arena().tick().0, paused_menu_tick);

        // Turn lab ON while paused: now step advances by exactly 1 tick and stays paused.
        let mut f5 = PolledFrame::default();
        f5.debug.toggle_lab_text_just_pressed = true;
        session.step(f5);
        assert!(session.is_paused() && session.is_lab_visible());

        let paused_lab_tick = session.game().arena().tick().0;
        session.step(PolledFrame::default());
        assert_eq!(session.game().arena().tick().0, paused_lab_tick);

        session.step(step_frame);
        assert_eq!(session.game().arena().tick().0, paused_lab_tick + 1);
        assert!(session.is_paused());
    }

    #[test]
    fn closing_pause_with_j_enter_or_pad_a_never_leaks_attack_or_jump_to_fighters() {
        // Test 1: P1 accepts "Continuar" with J (held for 3 ticks, as in real play and layout.gd).
        let mut session = MatchSession::new();
        advance_into_fighting(&mut session);
        let mut poller = InputPoller::default();

        // Pause with Esc.
        poller.latch_key(Key::ESCAPE);
        let frame = poller.poll_snapshot(RawInputSnapshot {
            debug_down: DebugButtonSnapshot {
                pause: true,
                ..DebugButtonSnapshot::default()
            },
            ..RawInputSnapshot::default()
        });
        session.step(frame);
        assert!(session.is_pause_overlay_open());

        // Release Esc.
        session.step(poller.poll_snapshot(RawInputSnapshot::default()));

        // Press and hold J for 3 ticks to accept "Continuar".
        poller.latch_key(Key::J);
        for tick in 0..3 {
            let f = poller.poll_snapshot(RawInputSnapshot {
                p1_down: Buttons::LIGHT,
                menu_down: MenuButtonSnapshot {
                    accept: true,
                    ..MenuButtonSnapshot::default()
                },
                ..RawInputSnapshot::default()
            });
            session.step(f);
            if tick == 0 {
                assert!(!session.is_paused());
            }
            assert_eq!(
                session.game().arena().p1().action,
                ActionState::Locomotion(LocomotionState::GroundedFree),
                "J leaked into P1 attack on tick {tick}"
            );
        }

        // Test 2: P2 Manual accepts "Continuar" with Enter (P2's jump key), held 3 ticks.
        let mut session_p2 = MatchSession::new();
        let mut f2 = PolledFrame::default();
        f2.debug.cycle_p2_mode_just_pressed = true;
        for _ in 0..5 {
            session_p2.step(f2);
        }
        assert!(session_p2.pause_model().p2_is_human);
        advance_into_fighting(&mut session_p2);
        let mut poller_p2 = InputPoller::default();

        poller_p2.latch_key(Key::F1);
        session_p2.step(poller_p2.poll_snapshot(RawInputSnapshot {
            debug_down: DebugButtonSnapshot {
                pause: true,
                ..DebugButtonSnapshot::default()
            },
            ..RawInputSnapshot::default()
        }));
        session_p2.step(poller_p2.poll_snapshot(RawInputSnapshot::default()));
        assert!(session_p2.is_pause_overlay_open());

        poller_p2.latch_key(Key::ENTER);
        for tick in 0..3 {
            let f = poller_p2.poll_snapshot(RawInputSnapshot {
                p2_down: Buttons::JUMP,
                menu_down: MenuButtonSnapshot {
                    accept: true,
                    ..MenuButtonSnapshot::default()
                },
                ..RawInputSnapshot::default()
            });
            session_p2.step(f);
            assert_eq!(
                session_p2.game().arena().p2().action,
                ActionState::Locomotion(LocomotionState::GroundedFree),
                "Enter leaked into P2 jump on tick {tick}"
            );
        }

        // Test 3: Gamepad A closes pause without triggering P1 jump.
        poller.latch_pad(0, JoyButton::START);
        session.step(poller.poll_snapshot(RawInputSnapshot::default()));
        assert!(session.is_pause_overlay_open());

        poller.latch_pad(0, JoyButton::A);
        for tick in 0..3 {
            let f = poller.poll_snapshot(RawInputSnapshot {
                p1_down: Buttons::JUMP,
                menu_down: MenuButtonSnapshot {
                    accept: true,
                    ..MenuButtonSnapshot::default()
                },
                ..RawInputSnapshot::default()
            });
            session.step(f);
            assert_eq!(
                session.game().arena().p1().action,
                ActionState::Locomotion(LocomotionState::GroundedFree),
                "Gamepad A leaked into P1 jump on tick {tick}"
            );
        }
    }

    #[test]
    fn pause_menu_restart_resets_match_and_unpauses() {
        let mut session = MatchSession::new();
        advance_into_fighting(&mut session);
        for _ in 0..10 {
            session.step(PolledFrame::default());
        }
        assert!(session.game().arena().tick().0 >= 10);

        let mut f1 = PolledFrame::default();
        f1.debug.toggle_pause_just_pressed = true;
        session.step(f1);

        let mut down = PolledFrame::default();
        down.menu.down_just_pressed = true;
        session.step(down);
        assert_eq!(session.pause_model().selected, PauseMenuItem::RestartMatch);

        let mut accept = PolledFrame::default();
        accept.menu.accept_just_pressed = true;
        session.step(accept);
        assert!(!session.is_paused());
        assert_eq!(session.game().arena().tick().0, 0);
        assert!(matches!(session.game().phase(), MatchPhase::Intro { .. }));
    }

    #[test]
    fn f3_and_pause_choose_fighters_return_to_select() {
        let mut session = MatchSession::new();
        advance_into_fighting(&mut session);

        let mut f3 = PolledFrame::default();
        f3.debug.open_select_just_pressed = true;
        assert_eq!(session.step(f3), SessionSignal::ReturnToSelect);

        let mut f1 = PolledFrame::default();
        f1.debug.toggle_pause_just_pressed = true;
        assert_eq!(session.step(f1), SessionSignal::Stay);

        let mut down = PolledFrame::default();
        down.menu.down_just_pressed = true;
        session.step(down);
        session.step(down);
        assert_eq!(
            session.pause_model().selected,
            PauseMenuItem::ChooseFighters
        );

        let mut accept = PolledFrame::default();
        accept.menu.accept_just_pressed = true;
        assert_eq!(session.step(accept), SessionSignal::ReturnToSelect);
        assert!(!session.is_paused());
    }

    #[test]
    fn start_match_maps_rival_mode_to_p2_brain() {
        let mut session = MatchSession::new();
        for mode in P2ControlMode::SELECT_ORDER {
            session.start_match(
                FighterArchetype::VesselBrawler,
                FighterArchetype::ArcaneZoner,
                mode,
            );
            assert_eq!(session.p2_mode(), mode);
            let expects_brain = matches!(mode, P2ControlMode::Ai(_));
            assert_eq!(session.has_p2_brain(), expects_brain, "for {mode:?}");
        }
    }
}
