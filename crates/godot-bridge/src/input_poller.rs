use combat_core::{
    AiLevel, BoostKeys, DualInputFrame, FighterArchetype, LockOnMoveInput, PlayerInputFrame,
};
use godot::classes::{
    Input, InputEvent, InputEventJoypadButton, InputEventKey, InputEventMouseButton,
};
use godot::global::{JoyAxis, JoyButton, Key, MouseButton};
use godot::prelude::*;

const JOY_DEADZONE: f32 = 0.20;
const TRIGGER_THRESHOLD: f32 = 0.35;

/// Runtime mode for Player 2 (keeps full P2 controls wired in parallel with dummy testing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum P2ControlMode {
    #[default]
    DummyStand,
    DummyAutoGuard,
    Ai(AiLevel),
    Manual2P,
}

impl P2ControlMode {
    /// Cycles both dummies, the three AI levels, and manual control.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::DummyStand => Self::DummyAutoGuard,
            Self::DummyAutoGuard => Self::Ai(AiLevel::Easy),
            Self::Ai(AiLevel::Easy) => Self::Ai(AiLevel::Normal),
            Self::Ai(AiLevel::Normal) => Self::Ai(AiLevel::Hard),
            Self::Ai(AiLevel::Hard) => Self::Manual2P,
            Self::Manual2P => Self::DummyStand,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DummyStand => "Dummy: Stand",
            Self::DummyAutoGuard => "Dummy: Auto-Guard",
            Self::Ai(AiLevel::Easy) => "AI: Easy",
            Self::Ai(AiLevel::Normal) => "AI: Normal",
            Self::Ai(AiLevel::Hard) => "AI: Hard",
            Self::Manual2P => "Manual 2P",
        }
    }
}

/// Matchup selector toggled via `F3`, cycling through every ordered pair of
/// [`FighterArchetype::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchupPreset {
    p1: FighterArchetype,
    p2: FighterArchetype,
}

impl Default for MatchupPreset {
    fn default() -> Self {
        let all = FighterArchetype::ALL;
        Self {
            p1: all[0],
            p2: all[1 % all.len()],
        }
    }
}

impl MatchupPreset {
    #[must_use]
    pub fn next(self) -> Self {
        let all = FighterArchetype::ALL;
        let n = all.len();
        let p1_idx = all.iter().position(|&a| a == self.p1).unwrap_or(0);
        let p2_idx = all.iter().position(|&a| a == self.p2).unwrap_or(0);
        let next = (p1_idx * n + p2_idx + 1) % (n * n);
        Self {
            p1: all[next / n],
            p2: all[next % n],
        }
    }

    #[must_use]
    pub const fn archetypes(self) -> (FighterArchetype, FighterArchetype) {
        (self.p1, self.p2)
    }

    #[must_use]
    pub fn label(self) -> String {
        format!("{} vs {}", self.p1.label(), self.p2.label())
    }
}

/// Lab/oscilloscope debug actions polled outside fighter combat inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DebugCommands {
    pub reset_just_pressed: bool,
    pub toggle_pause_just_pressed: bool,
    pub step_one_tick_just_pressed: bool,
    pub cycle_p2_mode_just_pressed: bool,
    pub cycle_matchup_just_pressed: bool,
    pub toggle_lab_text_just_pressed: bool,
}

/// Complete per-tick polled input snapshot for both fighters and lab controls.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PolledFrame {
    pub fighters: DualInputFrame,
    pub debug: DebugCommands,
}

/// Set of fighter buttons held or pressed on one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Buttons(u16);

impl Buttons {
    const JUMP: Self = Self(1 << 0);
    const DASH: Self = Self(1 << 1);
    const LIGHT: Self = Self(1 << 2);
    const HEAVY: Self = Self(1 << 3);
    const GUARD: Self = Self(1 << 4);
    const TECHNIQUE: Self = Self(1 << 5);
    const NEAR_A: Self = Self(1 << 6);
    const NEAR_B: Self = Self(1 << 7);
    const FAR_A: Self = Self(1 << 8);
    const FAR_B: Self = Self(1 << 9);

    const fn has(self, button: Self) -> bool {
        self.0 & button.0 != 0
    }

    const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

/// Single source of truth for keyboard bindings, shared by polling and the event latch.
const P1_KEYS: [(Key, Buttons); 11] = [
    (Key::SPACE, Buttons::JUMP),
    (Key::SHIFT, Buttons::DASH),
    (Key::J, Buttons::LIGHT),
    (Key::K, Buttons::HEAVY),
    (Key::L, Buttons::GUARD),
    (Key::E, Buttons::GUARD),
    (Key::C, Buttons::TECHNIQUE),
    (Key::Q, Buttons::NEAR_A),
    (Key::X, Buttons::NEAR_B),
    (Key::T, Buttons::FAR_A),
    (Key::G, Buttons::FAR_B),
];

const P1_MOUSE: [(MouseButton, Buttons); 2] = [
    (MouseButton::LEFT, Buttons::LIGHT),
    (MouseButton::RIGHT, Buttons::HEAVY),
];

const P2_KEYS: [(Key, Buttons); 16] = [
    (Key::ENTER, Buttons::JUMP),
    (Key::KP_0, Buttons::JUMP),
    (Key::BACKSLASH, Buttons::DASH),
    (Key::O, Buttons::DASH),
    (Key::KEY_7, Buttons::LIGHT),
    (Key::KP_1, Buttons::LIGHT),
    (Key::KEY_8, Buttons::HEAVY),
    (Key::KP_2, Buttons::HEAVY),
    (Key::KEY_9, Buttons::GUARD),
    (Key::KP_3, Buttons::GUARD),
    (Key::KEY_0, Buttons::TECHNIQUE),
    (Key::KP_4, Buttons::TECHNIQUE),
    (Key::I, Buttons::NEAR_A),
    (Key::P, Buttons::NEAR_B),
    (Key::Y, Buttons::FAR_A),
    (Key::U, Buttons::FAR_B),
];

/// Gamepad layout for both players (device 0 is P1, device 1 is P2). The left trigger is the
/// technique modifier; boosts use the D-pad, which also takes the thumb off the stick.
const PAD_BUTTONS: [(JoyButton, Buttons); 10] = [
    (JoyButton::A, Buttons::JUMP),
    (JoyButton::B, Buttons::DASH),
    (JoyButton::RIGHT_SHOULDER, Buttons::DASH),
    (JoyButton::X, Buttons::LIGHT),
    (JoyButton::Y, Buttons::HEAVY),
    (JoyButton::LEFT_SHOULDER, Buttons::GUARD),
    (JoyButton::DPAD_UP, Buttons::NEAR_A),
    (JoyButton::DPAD_LEFT, Buttons::NEAR_B),
    (JoyButton::DPAD_RIGHT, Buttons::FAR_A),
    (JoyButton::DPAD_DOWN, Buttons::FAR_B),
];

fn lookup<T: Copy + PartialEq>(bindings: &[(T, Buttons)], pressed: T) -> Buttons {
    bindings
        .iter()
        .filter(|(input, _)| *input == pressed)
        .fold(Buttons::default(), |acc, (_, button)| acc.with(*button))
}

fn collect<T: Copy>(bindings: &[(T, Buttons)], is_down: impl Fn(T) -> bool) -> Buttons {
    bindings
        .iter()
        .filter(|(input, _)| is_down(*input))
        .fold(Buttons::default(), |acc, (_, button)| acc.with(*button))
}

/// Keyboard key that P1 presses for a boost, for the HUD prompt.
#[must_use]
pub fn boost_key_label(key: BoostKeys) -> &'static str {
    match key {
        BoostKeys::NEAR_A => "Q",
        BoostKeys::NEAR_B => "X",
        BoostKeys::FAR_A => "T",
        BoostKeys::FAR_B => "G",
        _ => "?",
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct DebugButtonSnapshot {
    reset: bool,
    pause: bool,
    step: bool,
    cycle_p2: bool,
    cycle_matchup: bool,
    toggle_lab_text: bool,
}

/// Strongly-typed input poller (zero stringly-typed Godot InputMap actions).
/// Emits deterministic 60 Hz rising edges, and latches presses from input events so a click
/// shorter than one tick is never lost.
#[derive(Debug, Default)]
pub struct InputPoller {
    prev_p1: Buttons,
    prev_p2: Buttons,
    latched_p1: Buttons,
    latched_p2: Buttons,
    prev_debug: DebugButtonSnapshot,
}

impl InputPoller {
    /// Remembers a press until the next tick consumes it.
    pub fn latch(&mut self, event: Gd<InputEvent>) {
        if !event.is_pressed() || event.is_echo() {
            return;
        }
        let event = match event.try_cast::<InputEventKey>() {
            Ok(key) => {
                let code = key.get_physical_keycode();
                self.latched_p1 = self.latched_p1.with(lookup(&P1_KEYS, code));
                self.latched_p2 = self.latched_p2.with(lookup(&P2_KEYS, code));
                return;
            }
            Err(other) => other,
        };
        let event = match event.try_cast::<InputEventMouseButton>() {
            Ok(mouse) => {
                let button = lookup(&P1_MOUSE, mouse.get_button_index());
                self.latched_p1 = self.latched_p1.with(button);
                return;
            }
            Err(other) => other,
        };
        if let Ok(pad) = event.try_cast::<InputEventJoypadButton>() {
            let button = lookup(&PAD_BUTTONS, pad.get_button_index());
            match pad.get_device() {
                0 => self.latched_p1 = self.latched_p1.with(button),
                1 => self.latched_p2 = self.latched_p2.with(button),
                _ => {}
            }
        }
    }

    pub fn poll(&mut self) -> PolledFrame {
        let input = Input::singleton();

        let p1_down = collect(&P1_KEYS, |k| input.is_physical_key_pressed(k))
            .with(collect(&P1_MOUSE, |b| input.is_mouse_button_pressed(b)))
            .with(poll_pad(&input, 0));
        let p2_down =
            collect(&P2_KEYS, |k| input.is_physical_key_pressed(k)).with(poll_pad(&input, 1));

        let debug_now = DebugButtonSnapshot {
            reset: input.is_physical_key_pressed(Key::F4),
            pause: input.is_physical_key_pressed(Key::F1),
            step: input.is_physical_key_pressed(Key::PERIOD),
            cycle_p2: input.is_physical_key_pressed(Key::F2),
            cycle_matchup: input.is_physical_key_pressed(Key::F3),
            toggle_lab_text: input.is_physical_key_pressed(Key::F5),
        };

        let frame = PolledFrame {
            fighters: DualInputFrame {
                p1: build_player_frame(
                    poll_p1_movement(&input),
                    p1_down,
                    self.prev_p1,
                    self.latched_p1,
                ),
                p2: build_player_frame(
                    poll_p2_movement(&input),
                    p2_down,
                    self.prev_p2,
                    self.latched_p2,
                ),
            },
            debug: DebugCommands {
                reset_just_pressed: debug_now.reset && !self.prev_debug.reset,
                toggle_pause_just_pressed: debug_now.pause && !self.prev_debug.pause,
                step_one_tick_just_pressed: debug_now.step && !self.prev_debug.step,
                cycle_p2_mode_just_pressed: debug_now.cycle_p2 && !self.prev_debug.cycle_p2,
                cycle_matchup_just_pressed: debug_now.cycle_matchup
                    && !self.prev_debug.cycle_matchup,
                toggle_lab_text_just_pressed: debug_now.toggle_lab_text
                    && !self.prev_debug.toggle_lab_text,
            },
        };

        self.prev_p1 = p1_down;
        self.prev_p2 = p2_down;
        self.latched_p1 = Buttons::default();
        self.latched_p2 = Buttons::default();
        self.prev_debug = debug_now;
        frame
    }
}

fn poll_pad(input: &Gd<Input>, device: i32) -> Buttons {
    let buttons = collect(&PAD_BUTTONS, |b| input.is_joy_button_pressed(device, b));
    if input.get_joy_axis(device, JoyAxis::TRIGGER_LEFT) > TRIGGER_THRESHOLD {
        buttons.with(Buttons::TECHNIQUE)
    } else {
        buttons
    }
}

const fn build_player_frame(
    movement: LockOnMoveInput,
    down: Buttons,
    prev: Buttons,
    latched: Buttons,
) -> PlayerInputFrame {
    let pressed = down.without(prev).with(latched);
    let held = down.with(latched);

    let mut boost = BoostKeys::NONE;
    if pressed.has(Buttons::NEAR_A) {
        boost = boost.with(BoostKeys::NEAR_A);
    }
    if pressed.has(Buttons::NEAR_B) {
        boost = boost.with(BoostKeys::NEAR_B);
    }
    if pressed.has(Buttons::FAR_A) {
        boost = boost.with(BoostKeys::FAR_A);
    }
    if pressed.has(Buttons::FAR_B) {
        boost = boost.with(BoostKeys::FAR_B);
    }

    PlayerInputFrame {
        movement,
        jump_just_pressed: pressed.has(Buttons::JUMP),
        dash_just_pressed: pressed.has(Buttons::DASH),
        light_just_pressed: pressed.has(Buttons::LIGHT),
        heavy_just_pressed: pressed.has(Buttons::HEAVY),
        heavy_down: held.has(Buttons::HEAVY),
        guard_just_pressed: pressed.has(Buttons::GUARD),
        guard_down: held.has(Buttons::GUARD),
        technique_down: held.has(Buttons::TECHNIQUE),
        boost_just_pressed: boost,
    }
}

fn poll_p1_movement(input: &Gd<Input>) -> LockOnMoveInput {
    let kb_forward = axis_from_keys(
        input.is_physical_key_pressed(Key::W),
        input.is_physical_key_pressed(Key::S),
    );
    let kb_strafe = axis_from_keys(
        input.is_physical_key_pressed(Key::D),
        input.is_physical_key_pressed(Key::A),
    );
    let joy_forward = apply_deadzone(-input.get_joy_axis(0, JoyAxis::LEFT_Y));
    let joy_strafe = apply_deadzone(input.get_joy_axis(0, JoyAxis::LEFT_X));

    LockOnMoveInput {
        forward: pick_stronger(kb_forward, joy_forward),
        strafe: pick_stronger(kb_strafe, joy_strafe),
    }
    .sanitized()
}

fn poll_p2_movement(input: &Gd<Input>) -> LockOnMoveInput {
    let kb_forward = axis_from_keys(
        input.is_physical_key_pressed(Key::UP),
        input.is_physical_key_pressed(Key::DOWN),
    );
    let kb_strafe = axis_from_keys(
        input.is_physical_key_pressed(Key::RIGHT),
        input.is_physical_key_pressed(Key::LEFT),
    );
    let joy_forward = apply_deadzone(-input.get_joy_axis(1, JoyAxis::LEFT_Y));
    let joy_strafe = apply_deadzone(input.get_joy_axis(1, JoyAxis::LEFT_X));

    LockOnMoveInput {
        forward: pick_stronger(kb_forward, joy_forward),
        strafe: pick_stronger(kb_strafe, joy_strafe),
    }
    .sanitized()
}

const fn axis_from_keys(positive: bool, negative: bool) -> f32 {
    match (positive, negative) {
        (true, false) => 1.0,
        (false, true) => -1.0,
        _ => 0.0,
    }
}

fn apply_deadzone(value: f32) -> f32 {
    if !value.is_finite() || value.abs() < JOY_DEADZONE {
        0.0
    } else {
        value.clamp(-1.0, 1.0)
    }
}

fn pick_stronger(a: f32, b: f32) -> f32 {
    if a.abs() >= b.abs() { a } else { b }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn matchup_preset_cycles_through_every_ordered_pair_and_returns_to_start() {
        let start = MatchupPreset::default();
        assert_eq!(
            start.archetypes(),
            (
                FighterArchetype::VesselBrawler,
                FighterArchetype::ArcaneZoner
            )
        );
        let all = FighterArchetype::ALL;
        let expected_pairs: HashSet<_> = all
            .iter()
            .flat_map(|&p1| all.iter().map(move |&p2| (p1, p2)))
            .collect();

        let mut visited = HashSet::new();
        let mut current = start;
        for _ in 0..expected_pairs.len() {
            let (p1, p2) = current.archetypes();
            assert_eq!(current.label(), format!("{} vs {}", p1.label(), p2.label()));
            assert!(
                visited.insert((p1, p2)),
                "duplicate matchup visited: {:?}",
                (p1, p2)
            );
            current = current.next();
        }
        assert_eq!(visited, expected_pairs);
        assert_eq!(current, start);
    }

    #[test]
    fn p2_mode_cycles_through_dummies_ai_levels_and_manual() {
        let expected = [
            P2ControlMode::DummyAutoGuard,
            P2ControlMode::Ai(AiLevel::Easy),
            P2ControlMode::Ai(AiLevel::Normal),
            P2ControlMode::Ai(AiLevel::Hard),
            P2ControlMode::Manual2P,
            P2ControlMode::DummyStand,
        ];
        let mut mode = P2ControlMode::DummyStand;
        for next in expected {
            mode = mode.next();
            assert_eq!(mode, next);
        }
    }

    fn frame(down: Buttons, prev: Buttons, latched: Buttons) -> PlayerInputFrame {
        build_player_frame(LockOnMoveInput::NEUTRAL, down, prev, latched)
    }

    #[test]
    fn click_released_before_the_tick_still_counts_as_a_press() {
        let none = Buttons::default();
        assert!(frame(none, none, Buttons::LIGHT).light_just_pressed);
        assert!(!frame(none, none, none).light_just_pressed);
    }

    #[test]
    fn holding_a_button_only_presses_it_once() {
        let heavy = Buttons::HEAVY;
        let held = frame(heavy, heavy, Buttons::default());
        assert!(held.heavy_down);
        assert!(!held.heavy_just_pressed);
    }

    #[test]
    fn boost_keys_pressed_together_reach_the_core_as_one_wrong_combination() {
        let both = Buttons::NEAR_A.with(Buttons::FAR_A);
        let none = Buttons::default();
        assert_eq!(
            frame(both, none, none).boost_just_pressed,
            BoostKeys::NEAR_A.with(BoostKeys::FAR_A)
        );
    }
}
