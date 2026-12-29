use combat_core::{DualInputFrame, FighterArchetype, LockOnMoveInput, PlayerInputFrame};
use godot::classes::Input;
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
    Manual2P,
}

impl P2ControlMode {
    /// Cycles `DummyStand -> DummyAutoGuard -> Manual2P -> DummyStand`.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::DummyStand => Self::DummyAutoGuard,
            Self::DummyAutoGuard => Self::Manual2P,
            Self::Manual2P => Self::DummyStand,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DummyStand => "Dummy: Stand",
            Self::DummyAutoGuard => "Dummy: Auto-Guard",
            Self::Manual2P => "Manual 2P",
        }
    }
}

/// Pre-Stage 2 matchup selector toggled via `F3` so both asymmetric kits can be tested on P1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchupPreset {
    #[default]
    BrawlerVsZoner,
    ZonerVsBrawler,
    BrawlerMirror,
    ZonerMirror,
}

impl MatchupPreset {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::BrawlerVsZoner => Self::ZonerVsBrawler,
            Self::ZonerVsBrawler => Self::BrawlerMirror,
            Self::BrawlerMirror => Self::ZonerMirror,
            Self::ZonerMirror => Self::BrawlerVsZoner,
        }
    }

    #[must_use]
    pub const fn archetypes(self) -> (FighterArchetype, FighterArchetype) {
        match self {
            Self::BrawlerVsZoner => (
                FighterArchetype::VesselBrawler,
                FighterArchetype::ArcaneZoner,
            ),
            Self::ZonerVsBrawler => (
                FighterArchetype::ArcaneZoner,
                FighterArchetype::VesselBrawler,
            ),
            Self::BrawlerMirror => (
                FighterArchetype::VesselBrawler,
                FighterArchetype::VesselBrawler,
            ),
            Self::ZonerMirror => (FighterArchetype::ArcaneZoner, FighterArchetype::ArcaneZoner),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::BrawlerVsZoner => "Brawler vs Tactician",
            Self::ZonerVsBrawler => "Tactician vs Brawler",
            Self::BrawlerMirror => "Brawler Mirror",
            Self::ZonerMirror => "Tactician Mirror",
        }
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
}

/// Complete per-tick polled input snapshot for both fighters and lab controls.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PolledFrame {
    pub fighters: DualInputFrame,
    pub debug: DebugCommands,
}

#[derive(Debug, Clone, Copy, Default)]
struct ButtonSnapshot {
    jump: bool,
    dash: bool,
    light: bool,
    heavy: bool,
    guard: bool,
    charge: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct DebugButtonSnapshot {
    reset: bool,
    pause: bool,
    step: bool,
    cycle_p2: bool,
    cycle_matchup: bool,
}

/// Strongly-typed input poller (zero stringly-typed Godot InputMap actions).
/// Tracks previous tick states to emit deterministic 60 Hz rising-edge `just_pressed` flags.
#[derive(Debug, Default)]
pub struct InputPoller {
    prev_p1: ButtonSnapshot,
    prev_p2: ButtonSnapshot,
    prev_debug: DebugButtonSnapshot,
}

impl InputPoller {
    pub fn poll(&mut self) -> PolledFrame {
        let input = Input::singleton();

        let p1_move = poll_p1_movement(&input);
        let p1_now = ButtonSnapshot {
            jump: input.is_physical_key_pressed(Key::SPACE)
                || input.is_joy_button_pressed(0, JoyButton::A),
            dash: input.is_physical_key_pressed(Key::SHIFT)
                || input.is_joy_button_pressed(0, JoyButton::B)
                || input.is_joy_button_pressed(0, JoyButton::RIGHT_SHOULDER),
            light: input.is_physical_key_pressed(Key::J)
                || input.is_mouse_button_pressed(MouseButton::LEFT)
                || input.is_joy_button_pressed(0, JoyButton::X),
            heavy: input.is_physical_key_pressed(Key::K)
                || input.is_mouse_button_pressed(MouseButton::RIGHT)
                || input.is_joy_button_pressed(0, JoyButton::Y),
            guard: input.is_physical_key_pressed(Key::L)
                || input.is_physical_key_pressed(Key::E)
                || input.is_joy_button_pressed(0, JoyButton::LEFT_SHOULDER),
            charge: input.is_physical_key_pressed(Key::Q)
                || input.is_physical_key_pressed(Key::C)
                || input.get_joy_axis(0, JoyAxis::TRIGGER_LEFT) > TRIGGER_THRESHOLD,
        };

        let p2_move = poll_p2_movement(&input);
        let p2_now = ButtonSnapshot {
            jump: input.is_physical_key_pressed(Key::ENTER)
                || input.is_physical_key_pressed(Key::KP_0)
                || input.is_joy_button_pressed(1, JoyButton::A),
            dash: input.is_physical_key_pressed(Key::BACKSLASH)
                || input.is_physical_key_pressed(Key::O)
                || input.is_joy_button_pressed(1, JoyButton::B)
                || input.is_joy_button_pressed(1, JoyButton::RIGHT_SHOULDER),
            light: input.is_physical_key_pressed(Key::KEY_7)
                || input.is_physical_key_pressed(Key::KP_1)
                || input.is_joy_button_pressed(1, JoyButton::X),
            heavy: input.is_physical_key_pressed(Key::KEY_8)
                || input.is_physical_key_pressed(Key::KP_2)
                || input.is_joy_button_pressed(1, JoyButton::Y),
            guard: input.is_physical_key_pressed(Key::KEY_9)
                || input.is_physical_key_pressed(Key::KP_3)
                || input.is_joy_button_pressed(1, JoyButton::LEFT_SHOULDER),
            charge: input.is_physical_key_pressed(Key::KEY_0)
                || input.is_physical_key_pressed(Key::KP_4)
                || input.get_joy_axis(1, JoyAxis::TRIGGER_LEFT) > TRIGGER_THRESHOLD,
        };

        let debug_now = DebugButtonSnapshot {
            reset: input.is_physical_key_pressed(Key::R),
            pause: input.is_physical_key_pressed(Key::F1),
            step: input.is_physical_key_pressed(Key::PERIOD),
            cycle_p2: input.is_physical_key_pressed(Key::F2),
            cycle_matchup: input.is_physical_key_pressed(Key::F3),
        };

        let frame = PolledFrame {
            fighters: DualInputFrame {
                p1: build_player_frame(p1_move, p1_now, self.prev_p1),
                p2: build_player_frame(p2_move, p2_now, self.prev_p2),
            },
            debug: DebugCommands {
                reset_just_pressed: debug_now.reset && !self.prev_debug.reset,
                toggle_pause_just_pressed: debug_now.pause && !self.prev_debug.pause,
                step_one_tick_just_pressed: debug_now.step && !self.prev_debug.step,
                cycle_p2_mode_just_pressed: debug_now.cycle_p2 && !self.prev_debug.cycle_p2,
                cycle_matchup_just_pressed: debug_now.cycle_matchup
                    && !self.prev_debug.cycle_matchup,
            },
        };

        self.prev_p1 = p1_now;
        self.prev_p2 = p2_now;
        self.prev_debug = debug_now;
        frame
    }
}

const fn build_player_frame(
    movement: LockOnMoveInput,
    now: ButtonSnapshot,
    prev: ButtonSnapshot,
) -> PlayerInputFrame {
    PlayerInputFrame {
        movement,
        jump_just_pressed: now.jump && !prev.jump,
        dash_just_pressed: now.dash && !prev.dash,
        light_just_pressed: now.light && !prev.light,
        heavy_just_pressed: now.heavy && !prev.heavy,
        heavy_down: now.heavy,
        guard_just_pressed: now.guard && !prev.guard,
        guard_down: now.guard,
        charge_down: now.charge,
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
