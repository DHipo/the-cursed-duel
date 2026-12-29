use combat_core::{
    AiLevel, BoostKeys, DualInputFrame, FighterSlot, LockOnMoveInput, PlayerInputFrame,
    SelectControl, SelectInput,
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
    /// Rival options in character-selection screen order.
    pub const SELECT_ORDER: [Self; 6] = [
        Self::Ai(AiLevel::Easy),
        Self::Ai(AiLevel::Normal),
        Self::Ai(AiLevel::Hard),
        Self::Manual2P,
        Self::DummyStand,
        Self::DummyAutoGuard,
    ];

    /// Default rival on the character selection screen.
    pub const DEFAULT_RIVAL: Self = Self::Ai(AiLevel::Normal);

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
    pub const fn is_human(self) -> bool {
        matches!(self, Self::Manual2P)
    }

    /// Maps the rival mode to who chooses fighters on the selection screen.
    #[must_use]
    pub const fn select_control(self) -> SelectControl {
        match self {
            Self::Manual2P => SelectControl::EachPlayer,
            Self::DummyStand | Self::DummyAutoGuard | Self::Ai(_) => SelectControl::P1ChoosesBoth,
        }
    }
}

/// Directional axis entry for keyboard movement tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDir {
    Forward,
    Back,
    Left,
    Right,
}

/// Lab/oscilloscope debug actions polled outside fighter combat inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DebugCommands {
    pub reset_just_pressed: bool,
    pub toggle_pause_just_pressed: bool,
    pub step_one_tick_just_pressed: bool,
    pub cycle_p2_mode_just_pressed: bool,
    pub open_select_just_pressed: bool,
    pub toggle_lab_text_just_pressed: bool,
}

/// Rising-edge navigation inputs for the pause and match-over menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MenuCommands {
    pub up_just_pressed: bool,
    pub down_just_pressed: bool,
    pub accept_just_pressed: bool,
}

/// Rising-edge navigation inputs for the character selection screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectCommands {
    pub p1: SelectInput,
    pub p2: SelectInput,
    pub rival_prev: bool,
    pub rival_next: bool,
}

/// Complete per-tick polled input snapshot for both fighters, menus, select, and lab controls.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PolledFrame {
    pub fighters: DualInputFrame,
    pub debug: DebugCommands,
    pub menu: MenuCommands,
    pub select: SelectCommands,
    pub pads_connected: [bool; 2],
}

/// Set of fighter buttons held or pressed on one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Buttons(u16);

impl Buttons {
    pub const JUMP: Self = Self(1 << 0);
    pub const DASH: Self = Self(1 << 1);
    pub const LIGHT: Self = Self(1 << 2);
    pub const HEAVY: Self = Self(1 << 3);
    pub const GUARD: Self = Self(1 << 4);
    pub const TECHNIQUE: Self = Self(1 << 5);
    pub const NEAR_A: Self = Self(1 << 6);
    pub const NEAR_B: Self = Self(1 << 7);
    pub const FAR_A: Self = Self(1 << 8);
    pub const FAR_B: Self = Self(1 << 9);

    #[must_use]
    pub const fn has(self, button: Self) -> bool {
        self.0 & button.0 != 0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

/// Single source of truth for movement and action bindings, shared by polling, latch, and UI.
pub const P1_MOVE_KEYS: [(Key, MoveDir); 4] = [
    (Key::W, MoveDir::Forward),
    (Key::S, MoveDir::Back),
    (Key::A, MoveDir::Left),
    (Key::D, MoveDir::Right),
];

pub const P2_MOVE_KEYS: [(Key, MoveDir); 4] = [
    (Key::UP, MoveDir::Forward),
    (Key::DOWN, MoveDir::Back),
    (Key::LEFT, MoveDir::Left),
    (Key::RIGHT, MoveDir::Right),
];

pub const P1_KEYS: [(Key, Buttons); 11] = [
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

pub const P1_MOUSE: [(MouseButton, Buttons); 2] = [
    (MouseButton::LEFT, Buttons::LIGHT),
    (MouseButton::RIGHT, Buttons::HEAVY),
];

pub const P2_KEYS: [(Key, Buttons); 16] = [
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
pub const PAD_BUTTONS: [(JoyButton, Buttons); 10] = [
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

pub const PAD_TECHNIQUE_AXIS: JoyAxis = JoyAxis::TRIGGER_LEFT;

const PAUSE_KEYS: [Key; 2] = [Key::F1, Key::ESCAPE];
const MENU_UP_KEYS: [Key; 2] = [Key::W, Key::UP];
const MENU_DOWN_KEYS: [Key; 2] = [Key::S, Key::DOWN];
const MENU_ACCEPT_KEYS: [Key; 3] = [Key::J, Key::ENTER, Key::KP_ENTER];

/// Borrowed view of one side's binding tables for pure control-sheet generation.
#[derive(Debug, Clone, Copy)]
pub struct SideBindings<'a> {
    pub move_keys: &'a [(Key, MoveDir)],
    pub keys: &'a [(Key, Buttons)],
    pub mouse: &'a [(MouseButton, Buttons)],
    pub pad_buttons: &'a [(JoyButton, Buttons)],
    pub pad_technique_axis: JoyAxis,
    pub pad_connected: bool,
}

#[must_use]
pub const fn bindings_for(slot: FighterSlot, pad_connected: bool) -> SideBindings<'static> {
    match slot {
        FighterSlot::P1 => SideBindings {
            move_keys: &P1_MOVE_KEYS,
            keys: &P1_KEYS,
            mouse: &P1_MOUSE,
            pad_buttons: &PAD_BUTTONS,
            pad_technique_axis: PAD_TECHNIQUE_AXIS,
            pad_connected,
        },
        FighterSlot::P2 => SideBindings {
            move_keys: &P2_MOVE_KEYS,
            keys: &P2_KEYS,
            mouse: &[],
            pad_buttons: &PAD_BUTTONS,
            pad_technique_axis: PAD_TECHNIQUE_AXIS,
            pad_connected,
        },
    }
}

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

pub(crate) fn boost_button(key: BoostKeys) -> Option<Buttons> {
    match key {
        BoostKeys::NEAR_A => Some(Buttons::NEAR_A),
        BoostKeys::NEAR_B => Some(Buttons::NEAR_B),
        BoostKeys::FAR_A => Some(Buttons::FAR_A),
        BoostKeys::FAR_B => Some(Buttons::FAR_B),
        _ => None,
    }
}

fn key_for_button(bindings: &[(Key, Buttons)], target: Buttons) -> Option<Key> {
    bindings
        .iter()
        .find(|(_, button)| *button == target)
        .map(|(key, _)| *key)
}

#[must_use]
pub(crate) fn key_display_label(key: Key) -> &'static str {
    match key {
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::KEY_0 => "0",
        Key::KEY_1 => "1",
        Key::KEY_2 => "2",
        Key::KEY_3 => "3",
        Key::KEY_4 => "4",
        Key::KEY_5 => "5",
        Key::KEY_6 => "6",
        Key::KEY_7 => "7",
        Key::KEY_8 => "8",
        Key::KEY_9 => "9",
        Key::KP_0 => "Num0",
        Key::KP_1 => "Num1",
        Key::KP_2 => "Num2",
        Key::KP_3 => "Num3",
        Key::KP_4 => "Num4",
        Key::KP_5 => "Num5",
        Key::KP_6 => "Num6",
        Key::KP_7 => "Num7",
        Key::KP_8 => "Num8",
        Key::KP_9 => "Num9",
        Key::SPACE => "Espacio",
        Key::SHIFT => "Shift",
        Key::ENTER => "Enter",
        Key::KP_ENTER => "NumEnter",
        Key::ESCAPE => "Esc",
        Key::BACKSLASH => "\\",
        Key::UP => "↑",
        Key::DOWN => "↓",
        Key::LEFT => "←",
        Key::RIGHT => "→",
        _ => "?",
    }
}

#[must_use]
pub(crate) fn mouse_display_label(button: MouseButton) -> &'static str {
    match button {
        MouseButton::LEFT => "Clic izq.",
        MouseButton::RIGHT => "Clic der.",
        MouseButton::MIDDLE => "Clic med.",
        _ => "?",
    }
}

#[must_use]
pub(crate) fn joy_button_display_label(button: JoyButton) -> &'static str {
    match button {
        JoyButton::A => "A",
        JoyButton::B => "B",
        JoyButton::X => "X",
        JoyButton::Y => "Y",
        JoyButton::LEFT_SHOULDER => "LB",
        JoyButton::RIGHT_SHOULDER => "RB",
        JoyButton::DPAD_UP => "Cruceta arriba",
        JoyButton::DPAD_DOWN => "Cruceta abajo",
        JoyButton::DPAD_LEFT => "Cruceta izq.",
        JoyButton::DPAD_RIGHT => "Cruceta der.",
        JoyButton::START => "Start",
        _ => "?",
    }
}

#[must_use]
pub(crate) fn joy_axis_display_label(axis: JoyAxis) -> &'static str {
    match axis {
        JoyAxis::TRIGGER_LEFT => "LT",
        JoyAxis::TRIGGER_RIGHT => "RT",
        _ => "?",
    }
}

/// Keyboard key that `slot` presses for a boost, derived from the binding tables.
#[must_use]
pub fn boost_key_label(slot: FighterSlot, key: BoostKeys) -> &'static str {
    let Some(button) = boost_button(key) else {
        return "?";
    };
    let table: &[(Key, Buttons)] = match slot {
        FighterSlot::P1 => &P1_KEYS,
        FighterSlot::P2 => &P2_KEYS,
    };
    key_for_button(table, button).map_or("?", key_display_label)
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DebugButtonSnapshot {
    pub reset: bool,
    pub pause: bool,
    pub step: bool,
    pub cycle_p2: bool,
    pub open_select: bool,
    pub toggle_lab_text: bool,
}

impl DebugButtonSnapshot {
    const fn or(self, other: Self) -> Self {
        Self {
            reset: self.reset || other.reset,
            pause: self.pause || other.pause,
            step: self.step || other.step,
            cycle_p2: self.cycle_p2 || other.cycle_p2,
            open_select: self.open_select || other.open_select,
            toggle_lab_text: self.toggle_lab_text || other.toggle_lab_text,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MenuButtonSnapshot {
    pub up: bool,
    pub down: bool,
    pub accept: bool,
}

impl MenuButtonSnapshot {
    const fn or(self, other: Self) -> Self {
        Self {
            up: self.up || other.up,
            down: self.down || other.down,
            accept: self.accept || other.accept,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SelectButtonSnapshot {
    pub p1_prev: bool,
    pub p1_next: bool,
    pub p1_confirm: bool,
    pub p1_back: bool,
    pub p2_prev: bool,
    pub p2_next: bool,
    pub p2_confirm: bool,
    pub p2_back: bool,
    pub rival_prev: bool,
    pub rival_next: bool,
}

impl SelectButtonSnapshot {
    const fn or(self, other: Self) -> Self {
        Self {
            p1_prev: self.p1_prev || other.p1_prev,
            p1_next: self.p1_next || other.p1_next,
            p1_confirm: self.p1_confirm || other.p1_confirm,
            p1_back: self.p1_back || other.p1_back,
            p2_prev: self.p2_prev || other.p2_prev,
            p2_next: self.p2_next || other.p2_next,
            p2_confirm: self.p2_confirm || other.p2_confirm,
            p2_back: self.p2_back || other.p2_back,
            rival_prev: self.rival_prev || other.rival_prev,
            rival_next: self.rival_next || other.rival_next,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RawInputSnapshot {
    pub p1_move: LockOnMoveInput,
    pub p2_move: LockOnMoveInput,
    pub p1_down: Buttons,
    pub p2_down: Buttons,
    pub debug_down: DebugButtonSnapshot,
    pub menu_down: MenuButtonSnapshot,
    pub select_down: SelectButtonSnapshot,
    pub pads_connected: [bool; 2],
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
    latched_debug: DebugButtonSnapshot,
    prev_menu: MenuButtonSnapshot,
    latched_menu: MenuButtonSnapshot,
    prev_select: SelectButtonSnapshot,
    latched_select: SelectButtonSnapshot,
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
                self.latch_key(code);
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
            self.latch_pad(pad.get_device(), pad.get_button_index());
        }
    }

    pub(crate) fn latch_key(&mut self, code: Key) {
        let p1_btn = lookup(&P1_KEYS, code);
        let p2_btn = lookup(&P2_KEYS, code);
        self.latched_p1 = self.latched_p1.with(p1_btn);
        self.latched_p2 = self.latched_p2.with(p2_btn);
        self.latched_debug = self.latched_debug.or(DebugButtonSnapshot {
            reset: code == Key::F4,
            pause: PAUSE_KEYS.contains(&code),
            step: code == Key::PERIOD,
            cycle_p2: code == Key::F2,
            open_select: code == Key::F3,
            toggle_lab_text: code == Key::F5,
        });
        self.latched_menu = self.latched_menu.or(MenuButtonSnapshot {
            up: MENU_UP_KEYS.contains(&code),
            down: MENU_DOWN_KEYS.contains(&code),
            accept: MENU_ACCEPT_KEYS.contains(&code),
        });
        self.latched_select = self.latched_select.or(SelectButtonSnapshot {
            p1_prev: has_move_dir(&P1_MOVE_KEYS, MoveDir::Left, |k| k == code),
            p1_next: has_move_dir(&P1_MOVE_KEYS, MoveDir::Right, |k| k == code),
            p1_confirm: p1_btn.has(Buttons::LIGHT) || p1_btn.has(Buttons::JUMP),
            p1_back: p1_btn.has(Buttons::HEAVY) || code == Key::ESCAPE,
            p2_prev: has_move_dir(&P2_MOVE_KEYS, MoveDir::Left, |k| k == code),
            p2_next: has_move_dir(&P2_MOVE_KEYS, MoveDir::Right, |k| k == code),
            p2_confirm: p2_btn.has(Buttons::LIGHT)
                || p2_btn.has(Buttons::JUMP)
                || code == Key::KP_ENTER,
            p2_back: p2_btn.has(Buttons::HEAVY),
            rival_prev: has_move_dir(&P1_MOVE_KEYS, MoveDir::Forward, |k| k == code),
            rival_next: has_move_dir(&P1_MOVE_KEYS, MoveDir::Back, |k| k == code),
        });
    }

    pub(crate) fn latch_pad(&mut self, device: i32, button: JoyButton) {
        let mapped = lookup(&PAD_BUTTONS, button);
        match device {
            0 => {
                self.latched_p1 = self.latched_p1.with(mapped);
                self.latched_select = self.latched_select.or(SelectButtonSnapshot {
                    p1_prev: button == JoyButton::DPAD_LEFT,
                    p1_next: button == JoyButton::DPAD_RIGHT,
                    p1_confirm: button == JoyButton::A,
                    p1_back: button == JoyButton::B,
                    rival_prev: button == JoyButton::DPAD_UP,
                    rival_next: button == JoyButton::DPAD_DOWN,
                    ..SelectButtonSnapshot::default()
                });
            }
            1 => {
                self.latched_p2 = self.latched_p2.with(mapped);
                self.latched_select = self.latched_select.or(SelectButtonSnapshot {
                    p2_prev: button == JoyButton::DPAD_LEFT,
                    p2_next: button == JoyButton::DPAD_RIGHT,
                    p2_confirm: button == JoyButton::A,
                    p2_back: button == JoyButton::B,
                    ..SelectButtonSnapshot::default()
                });
            }
            _ => return,
        }
        if button == JoyButton::START {
            self.latched_debug.pause = true;
        }
        self.latched_menu = self.latched_menu.or(MenuButtonSnapshot {
            up: button == JoyButton::DPAD_UP,
            down: button == JoyButton::DPAD_DOWN,
            accept: button == JoyButton::A,
        });
    }

    pub fn poll(&mut self) -> PolledFrame {
        let input = Input::singleton();
        let connected = input.get_connected_joypads();
        let pads_connected = [connected.contains(0), connected.contains(1)];

        let p1_kb = collect(&P1_KEYS, |k| input.is_physical_key_pressed(k));
        let p2_kb = collect(&P2_KEYS, |k| input.is_physical_key_pressed(k));
        let p1_down = p1_kb
            .with(collect(&P1_MOUSE, |b| input.is_mouse_button_pressed(b)))
            .with(poll_pad(&input, 0));
        let p2_down = p2_kb.with(poll_pad(&input, 1));

        let any_pad_button = |btn: JoyButton| {
            input.is_joy_button_pressed(0, btn) || input.is_joy_button_pressed(1, btn)
        };

        let debug_down = DebugButtonSnapshot {
            reset: input.is_physical_key_pressed(Key::F4),
            pause: PAUSE_KEYS.iter().any(|&k| input.is_physical_key_pressed(k))
                || any_pad_button(JoyButton::START),
            step: input.is_physical_key_pressed(Key::PERIOD),
            cycle_p2: input.is_physical_key_pressed(Key::F2),
            open_select: input.is_physical_key_pressed(Key::F3),
            toggle_lab_text: input.is_physical_key_pressed(Key::F5),
        };
        let menu_down = MenuButtonSnapshot {
            up: MENU_UP_KEYS
                .iter()
                .any(|&k| input.is_physical_key_pressed(k))
                || any_pad_button(JoyButton::DPAD_UP),
            down: MENU_DOWN_KEYS
                .iter()
                .any(|&k| input.is_physical_key_pressed(k))
                || any_pad_button(JoyButton::DPAD_DOWN),
            accept: MENU_ACCEPT_KEYS
                .iter()
                .any(|&k| input.is_physical_key_pressed(k))
                || any_pad_button(JoyButton::A),
        };
        let key_down = |k: Key| input.is_physical_key_pressed(k);
        let select_down = SelectButtonSnapshot {
            p1_prev: has_move_dir(&P1_MOVE_KEYS, MoveDir::Left, key_down)
                || input.is_joy_button_pressed(0, JoyButton::DPAD_LEFT),
            p1_next: has_move_dir(&P1_MOVE_KEYS, MoveDir::Right, key_down)
                || input.is_joy_button_pressed(0, JoyButton::DPAD_RIGHT),
            p1_confirm: p1_kb.has(Buttons::LIGHT)
                || p1_kb.has(Buttons::JUMP)
                || input.is_joy_button_pressed(0, JoyButton::A),
            p1_back: p1_kb.has(Buttons::HEAVY)
                || key_down(Key::ESCAPE)
                || input.is_joy_button_pressed(0, JoyButton::B),
            p2_prev: has_move_dir(&P2_MOVE_KEYS, MoveDir::Left, key_down)
                || input.is_joy_button_pressed(1, JoyButton::DPAD_LEFT),
            p2_next: has_move_dir(&P2_MOVE_KEYS, MoveDir::Right, key_down)
                || input.is_joy_button_pressed(1, JoyButton::DPAD_RIGHT),
            p2_confirm: p2_kb.has(Buttons::LIGHT)
                || p2_kb.has(Buttons::JUMP)
                || key_down(Key::KP_ENTER)
                || input.is_joy_button_pressed(1, JoyButton::A),
            p2_back: p2_kb.has(Buttons::HEAVY) || input.is_joy_button_pressed(1, JoyButton::B),
            rival_prev: has_move_dir(&P1_MOVE_KEYS, MoveDir::Forward, key_down)
                || input.is_joy_button_pressed(0, JoyButton::DPAD_UP),
            rival_next: has_move_dir(&P1_MOVE_KEYS, MoveDir::Back, key_down)
                || input.is_joy_button_pressed(0, JoyButton::DPAD_DOWN),
        };

        self.poll_snapshot(RawInputSnapshot {
            p1_move: poll_movement(&input, 0, &P1_MOVE_KEYS),
            p2_move: poll_movement(&input, 1, &P2_MOVE_KEYS),
            p1_down,
            p2_down,
            debug_down,
            menu_down,
            select_down,
            pads_connected,
        })
    }

    pub(crate) fn poll_snapshot(&mut self, snapshot: RawInputSnapshot) -> PolledFrame {
        let edge = |down: bool, prev: bool, latched: bool| (down && !prev) || latched;

        let frame = PolledFrame {
            fighters: DualInputFrame {
                p1: build_player_frame(
                    snapshot.p1_move,
                    snapshot.p1_down,
                    self.prev_p1,
                    self.latched_p1,
                ),
                p2: build_player_frame(
                    snapshot.p2_move,
                    snapshot.p2_down,
                    self.prev_p2,
                    self.latched_p2,
                ),
            },
            debug: DebugCommands {
                reset_just_pressed: edge(
                    snapshot.debug_down.reset,
                    self.prev_debug.reset,
                    self.latched_debug.reset,
                ),
                toggle_pause_just_pressed: edge(
                    snapshot.debug_down.pause,
                    self.prev_debug.pause,
                    self.latched_debug.pause,
                ),
                step_one_tick_just_pressed: edge(
                    snapshot.debug_down.step,
                    self.prev_debug.step,
                    self.latched_debug.step,
                ),
                cycle_p2_mode_just_pressed: edge(
                    snapshot.debug_down.cycle_p2,
                    self.prev_debug.cycle_p2,
                    self.latched_debug.cycle_p2,
                ),
                open_select_just_pressed: edge(
                    snapshot.debug_down.open_select,
                    self.prev_debug.open_select,
                    self.latched_debug.open_select,
                ),
                toggle_lab_text_just_pressed: edge(
                    snapshot.debug_down.toggle_lab_text,
                    self.prev_debug.toggle_lab_text,
                    self.latched_debug.toggle_lab_text,
                ),
            },
            menu: MenuCommands {
                up_just_pressed: edge(
                    snapshot.menu_down.up,
                    self.prev_menu.up,
                    self.latched_menu.up,
                ),
                down_just_pressed: edge(
                    snapshot.menu_down.down,
                    self.prev_menu.down,
                    self.latched_menu.down,
                ),
                accept_just_pressed: edge(
                    snapshot.menu_down.accept,
                    self.prev_menu.accept,
                    self.latched_menu.accept,
                ),
            },
            select: SelectCommands {
                p1: SelectInput {
                    previous: edge(
                        snapshot.select_down.p1_prev,
                        self.prev_select.p1_prev,
                        self.latched_select.p1_prev,
                    ),
                    next: edge(
                        snapshot.select_down.p1_next,
                        self.prev_select.p1_next,
                        self.latched_select.p1_next,
                    ),
                    confirm: edge(
                        snapshot.select_down.p1_confirm,
                        self.prev_select.p1_confirm,
                        self.latched_select.p1_confirm,
                    ),
                    back: edge(
                        snapshot.select_down.p1_back,
                        self.prev_select.p1_back,
                        self.latched_select.p1_back,
                    ),
                },
                p2: SelectInput {
                    previous: edge(
                        snapshot.select_down.p2_prev,
                        self.prev_select.p2_prev,
                        self.latched_select.p2_prev,
                    ),
                    next: edge(
                        snapshot.select_down.p2_next,
                        self.prev_select.p2_next,
                        self.latched_select.p2_next,
                    ),
                    confirm: edge(
                        snapshot.select_down.p2_confirm,
                        self.prev_select.p2_confirm,
                        self.latched_select.p2_confirm,
                    ),
                    back: edge(
                        snapshot.select_down.p2_back,
                        self.prev_select.p2_back,
                        self.latched_select.p2_back,
                    ),
                },
                rival_prev: edge(
                    snapshot.select_down.rival_prev,
                    self.prev_select.rival_prev,
                    self.latched_select.rival_prev,
                ),
                rival_next: edge(
                    snapshot.select_down.rival_next,
                    self.prev_select.rival_next,
                    self.latched_select.rival_next,
                ),
            },
            pads_connected: snapshot.pads_connected,
        };

        self.prev_p1 = snapshot.p1_down;
        self.prev_p2 = snapshot.p2_down;
        self.latched_p1 = Buttons::default();
        self.latched_p2 = Buttons::default();
        self.prev_debug = snapshot.debug_down;
        self.latched_debug = DebugButtonSnapshot::default();
        self.prev_menu = snapshot.menu_down;
        self.latched_menu = MenuButtonSnapshot::default();
        self.prev_select = snapshot.select_down;
        self.latched_select = SelectButtonSnapshot::default();
        frame
    }
}

fn has_move_dir(move_keys: &[(Key, MoveDir)], dir: MoveDir, is_down: impl Fn(Key) -> bool) -> bool {
    move_keys.iter().any(|&(k, d)| d == dir && is_down(k))
}

fn poll_pad(input: &Gd<Input>, device: i32) -> Buttons {
    let buttons = collect(&PAD_BUTTONS, |b| input.is_joy_button_pressed(device, b));
    if input.get_joy_axis(device, PAD_TECHNIQUE_AXIS) > TRIGGER_THRESHOLD {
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

fn movement_from_table(move_keys: &[(Key, MoveDir)], is_down: impl Fn(Key) -> bool) -> (f32, f32) {
    let dir_down = |dir| move_keys.iter().any(|&(k, d)| d == dir && is_down(k));
    (
        axis_from_keys(dir_down(MoveDir::Forward), dir_down(MoveDir::Back)),
        axis_from_keys(dir_down(MoveDir::Right), dir_down(MoveDir::Left)),
    )
}

fn poll_movement(input: &Gd<Input>, device: i32, move_keys: &[(Key, MoveDir)]) -> LockOnMoveInput {
    let (kb_forward, kb_strafe) =
        movement_from_table(move_keys, |k| input.is_physical_key_pressed(k));
    let joy_forward = apply_deadzone(-input.get_joy_axis(device, JoyAxis::LEFT_Y));
    let joy_strafe = apply_deadzone(input.get_joy_axis(device, JoyAxis::LEFT_X));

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
    use super::*;

    #[test]
    fn rival_mode_maps_to_expected_select_control() {
        for mode in P2ControlMode::SELECT_ORDER {
            let expected = if mode == P2ControlMode::Manual2P {
                SelectControl::EachPlayer
            } else {
                SelectControl::P1ChoosesBoth
            };
            assert_eq!(mode.select_control(), expected, "for {mode:?}");
        }
        assert_eq!(
            P2ControlMode::DEFAULT_RIVAL,
            P2ControlMode::Ai(AiLevel::Normal)
        );
    }

    #[test]
    fn select_keys_and_gamepad_map_to_p1_p2_and_rival_on_rising_edge() {
        let mut poller = InputPoller::default();
        poller.latch_key(Key::A);
        poller.latch_key(Key::W);
        poller.latch_key(Key::J);
        poller.latch_key(Key::ESCAPE);
        poller.latch_key(Key::RIGHT);
        poller.latch_key(Key::KEY_7);
        poller.latch_key(Key::KEY_8);
        let frame = poller.poll_snapshot(RawInputSnapshot::default());
        assert!(frame.select.p1.previous);
        assert!(!frame.select.p1.next);
        assert!(frame.select.p1.confirm);
        assert!(frame.select.p1.back);
        assert!(frame.select.rival_prev);
        assert!(!frame.select.rival_next);
        assert!(frame.select.p2.next);
        assert!(frame.select.p2.confirm);
        assert!(frame.select.p2.back);

        // Space confirms for P1, K goes back, Enter confirms for P2.
        poller.latch_key(Key::SPACE);
        poller.latch_key(Key::K);
        poller.latch_key(Key::ENTER);
        let frame2 = poller.poll_snapshot(RawInputSnapshot::default());
        assert!(frame2.select.p1.confirm);
        assert!(frame2.select.p1.back);
        assert!(frame2.select.p2.confirm);

        // Gamepad 0 and 1 D-pad, A and B.
        poller.latch_pad(0, JoyButton::DPAD_RIGHT);
        poller.latch_pad(0, JoyButton::DPAD_DOWN);
        poller.latch_pad(0, JoyButton::A);
        poller.latch_pad(1, JoyButton::DPAD_LEFT);
        poller.latch_pad(1, JoyButton::B);
        let pad_frame = poller.poll_snapshot(RawInputSnapshot::default());
        assert!(pad_frame.select.p1.next);
        assert!(pad_frame.select.rival_next);
        assert!(pad_frame.select.p1.confirm);
        assert!(pad_frame.select.p2.previous);
        assert!(pad_frame.select.p2.back);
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

    #[test]
    fn boost_key_labels_match_per_player_binding_tables() {
        let expected_p1 = [
            (BoostKeys::NEAR_A, "Q"),
            (BoostKeys::NEAR_B, "X"),
            (BoostKeys::FAR_A, "T"),
            (BoostKeys::FAR_B, "G"),
        ];
        for (key, label) in expected_p1 {
            assert_eq!(boost_key_label(FighterSlot::P1, key), label);
        }

        let expected_p2 = [
            (BoostKeys::NEAR_A, "I"),
            (BoostKeys::NEAR_B, "P"),
            (BoostKeys::FAR_A, "Y"),
            (BoostKeys::FAR_B, "U"),
        ];
        for (key, label) in expected_p2 {
            assert_eq!(boost_key_label(FighterSlot::P2, key), label);
        }

        assert_eq!(boost_key_label(FighterSlot::P1, BoostKeys::NONE), "?");
    }

    #[test]
    fn only_manual_p2_mode_is_human() {
        assert!(!P2ControlMode::DummyStand.is_human());
        assert!(!P2ControlMode::DummyAutoGuard.is_human());
        assert!(!P2ControlMode::Ai(AiLevel::Easy).is_human());
        assert!(!P2ControlMode::Ai(AiLevel::Normal).is_human());
        assert!(!P2ControlMode::Ai(AiLevel::Hard).is_human());
        assert!(P2ControlMode::Manual2P.is_human());
    }

    #[test]
    fn movement_tables_drive_p1_and_p2_axes() {
        assert_eq!(
            movement_from_table(&P1_MOVE_KEYS, |k| k == Key::W),
            (1.0, 0.0)
        );
        assert_eq!(
            movement_from_table(&P1_MOVE_KEYS, |k| k == Key::S),
            (-1.0, 0.0)
        );
        assert_eq!(
            movement_from_table(&P1_MOVE_KEYS, |k| k == Key::A),
            (0.0, -1.0)
        );
        assert_eq!(
            movement_from_table(&P1_MOVE_KEYS, |k| k == Key::D),
            (0.0, 1.0)
        );
        assert_eq!(
            movement_from_table(&P2_MOVE_KEYS, |k| k == Key::UP),
            (1.0, 0.0)
        );
        assert_eq!(
            movement_from_table(&P2_MOVE_KEYS, |k| k == Key::DOWN),
            (-1.0, 0.0)
        );
        assert_eq!(
            movement_from_table(&P2_MOVE_KEYS, |k| k == Key::LEFT),
            (0.0, -1.0)
        );
        assert_eq!(
            movement_from_table(&P2_MOVE_KEYS, |k| k == Key::RIGHT),
            (0.0, 1.0)
        );
    }

    #[test]
    fn pause_and_menu_keys_latch_and_only_fire_on_rising_edge() {
        let mut poller = InputPoller::default();
        poller.latch_key(Key::ESCAPE);
        let first = poller.poll_snapshot(RawInputSnapshot {
            debug_down: DebugButtonSnapshot {
                pause: true,
                ..DebugButtonSnapshot::default()
            },
            ..RawInputSnapshot::default()
        });
        assert!(first.debug.toggle_pause_just_pressed);

        // Still held on next tick: must not re-trigger.
        let held = poller.poll_snapshot(RawInputSnapshot {
            debug_down: DebugButtonSnapshot {
                pause: true,
                ..DebugButtonSnapshot::default()
            },
            ..RawInputSnapshot::default()
        });
        assert!(!held.debug.toggle_pause_just_pressed);

        // Gamepad Start and D-pad / A latch properly.
        poller.latch_pad(0, JoyButton::START);
        poller.latch_pad(0, JoyButton::DPAD_DOWN);
        poller.latch_pad(0, JoyButton::A);
        let pad_frame = poller.poll_snapshot(RawInputSnapshot::default());
        assert!(pad_frame.debug.toggle_pause_just_pressed);
        assert!(pad_frame.menu.down_just_pressed);
        assert!(pad_frame.menu.accept_just_pressed);
    }
}
