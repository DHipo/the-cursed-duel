use combat_core::{DualInputFrame, LockOnMoveInput, PlayerInputFrame};
use godot::classes::Input;
use godot::global::{JoyAxis, JoyButton, Key};
use godot::prelude::*;

const JOY_DEADZONE: f32 = 0.20;

/// Lab/oscilloscope debug actions polled outside the fighter simulation input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DebugCommands {
    pub reset_just_pressed: bool,
    pub toggle_pause_just_pressed: bool,
    pub step_one_tick_just_pressed: bool,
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
}

#[derive(Debug, Clone, Copy, Default)]
struct DebugButtonSnapshot {
    reset: bool,
    pause: bool,
    step: bool,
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
        };

        let p2_move = poll_p2_movement(&input);
        let p2_now = ButtonSnapshot {
            jump: input.is_physical_key_pressed(Key::ENTER)
                || input.is_physical_key_pressed(Key::U)
                || input.is_joy_button_pressed(1, JoyButton::A),
            dash: input.is_physical_key_pressed(Key::O)
                || input.is_joy_button_pressed(1, JoyButton::B)
                || input.is_joy_button_pressed(1, JoyButton::RIGHT_SHOULDER),
        };

        let debug_now = DebugButtonSnapshot {
            reset: input.is_physical_key_pressed(Key::R),
            pause: input.is_physical_key_pressed(Key::F1),
            step: input.is_physical_key_pressed(Key::PERIOD),
        };

        let frame = PolledFrame {
            fighters: DualInputFrame {
                p1: PlayerInputFrame {
                    movement: p1_move,
                    jump_just_pressed: p1_now.jump && !self.prev_p1.jump,
                    dash_just_pressed: p1_now.dash && !self.prev_p1.dash,
                },
                p2: PlayerInputFrame {
                    movement: p2_move,
                    jump_just_pressed: p2_now.jump && !self.prev_p2.jump,
                    dash_just_pressed: p2_now.dash && !self.prev_p2.dash,
                },
            },
            debug: DebugCommands {
                reset_just_pressed: debug_now.reset && !self.prev_debug.reset,
                toggle_pause_just_pressed: debug_now.pause && !self.prev_debug.pause,
                step_one_tick_just_pressed: debug_now.step && !self.prev_debug.step,
            },
        };

        self.prev_p1 = p1_now;
        self.prev_p2 = p2_now;
        self.prev_debug = debug_now;
        frame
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
        input.is_physical_key_pressed(Key::UP) || input.is_physical_key_pressed(Key::I),
        input.is_physical_key_pressed(Key::DOWN) || input.is_physical_key_pressed(Key::K),
    );
    let kb_strafe = axis_from_keys(
        input.is_physical_key_pressed(Key::RIGHT) || input.is_physical_key_pressed(Key::L),
        input.is_physical_key_pressed(Key::LEFT) || input.is_physical_key_pressed(Key::J),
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
