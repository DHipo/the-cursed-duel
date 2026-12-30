use crate::input::{LockOnMoveInput, PlayerInputFrame};

/// Capacity of the fixed per-fighter ring buffer (ticks).
pub const INPUT_BUFFER_CAPACITY: usize = 16;

/// Permissive chain/cancel input window (~133 ms at 60 Hz).
pub const COMBO_BUFFER_WINDOW: u16 = 8;

/// Strict Just-Frame Z-Counter vanish window (50 ms at 60 Hz).
pub const JUST_FRAME_VANISH_WINDOW: u16 = 3;

const REL_DIR_THRESHOLD: f32 = 0.35;

/// Discretized lock-on-relative input direction used for command branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RelDir {
    #[default]
    Neutral,
    Toward,
    Away,
    Left,
    Right,
}

impl RelDir {
    /// Converts continuous lock-on movement into a dominant discrete direction.
    #[must_use]
    pub fn from_move(input: LockOnMoveInput) -> Self {
        let clean = input.sanitized();
        let abs_f = clean.forward.abs();
        let abs_s = clean.strafe.abs();
        if abs_f < REL_DIR_THRESHOLD && abs_s < REL_DIR_THRESHOLD {
            Self::Neutral
        } else if abs_f >= abs_s {
            if clean.forward > 0.0 {
                Self::Toward
            } else {
                Self::Away
            }
        } else if clean.strafe > 0.0 {
            Self::Right
        } else {
            Self::Left
        }
    }
}

/// Compact bitmask of discrete combat button rising edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ButtonMask(pub u8);

impl ButtonMask {
    pub const NONE: Self = Self(0);
    pub const LIGHT: Self = Self(1 << 0);
    pub const HEAVY: Self = Self(1 << 1);
    pub const GUARD: Self = Self(1 << 2);
    pub const DASH: Self = Self(1 << 3);
    pub const JUMP: Self = Self(1 << 4);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    #[must_use]
    pub const fn from_input(input: &PlayerInputFrame) -> Self {
        let mut mask = Self::NONE;
        if input.light_just_pressed {
            mask.insert(Self::LIGHT);
        }
        if input.heavy_just_pressed {
            mask.insert(Self::HEAVY);
        }
        if input.guard_just_pressed {
            mask.insert(Self::GUARD);
        }
        if input.dash_just_pressed {
            mask.insert(Self::DASH);
        }
        if input.jump_just_pressed {
            mask.insert(Self::JUMP);
        }
        mask
    }
}

/// Single tick entry stored inside [`InputBuffer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BufferedEntry {
    pub tick: u32,
    pub dir: RelDir,
    pub pressed: ButtonMask,
    pub consumed: ButtonMask,
    pub technique_down: bool,
}

/// Fixed-capacity ring buffer preserving button presses even during hitstop frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputBuffer {
    entries: [BufferedEntry; INPUT_BUFFER_CAPACITY],
    head: usize,
    len: usize,
    prev_heavy_down: bool,
    heavy_held_ticks: u16,
    last_heavy_release: Option<(u32, u16)>,
}

impl Default for InputBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl InputBuffer {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: [BufferedEntry {
                tick: 0,
                dir: RelDir::Neutral,
                pressed: ButtonMask::NONE,
                consumed: ButtonMask::NONE,
                technique_down: false,
            }; INPUT_BUFFER_CAPACITY],
            head: 0,
            len: 0,
            prev_heavy_down: false,
            heavy_held_ticks: 0,
            last_heavy_release: None,
        }
    }

    /// Records the current tick's input snapshot. Must be called even during hitstop.
    pub fn push(&mut self, current_tick: u32, input: PlayerInputFrame) {
        let dir = RelDir::from_move(input.movement);
        let pressed = ButtonMask::from_input(&input);

        if input.heavy_down {
            self.heavy_held_ticks = self.heavy_held_ticks.saturating_add(1);
        } else {
            if self.prev_heavy_down {
                self.last_heavy_release = Some((current_tick, self.heavy_held_ticks));
            }
            self.heavy_held_ticks = 0;
        }
        self.prev_heavy_down = input.heavy_down;

        self.entries[self.head] = BufferedEntry {
            tick: current_tick,
            dir,
            pressed,
            consumed: ButtonMask::NONE,
            technique_down: input.technique_down,
        };
        self.head = (self.head + 1) % INPUT_BUFFER_CAPACITY;
        if self.len < INPUT_BUFFER_CAPACITY {
            self.len += 1;
        }
    }

    /// Returns `true` if a matching unconsumed button press exists inside `[0, window)` ticks.
    #[must_use]
    pub fn has_unconsumed_press(
        &self,
        current_tick: u32,
        window: u16,
        btn: ButtonMask,
        dir_filter: Option<RelDir>,
    ) -> bool {
        self.find_unconsumed_idx(current_tick, window, btn, dir_filter, false)
            .is_some()
    }

    /// Consumes the newest matching unconsumed button press inside `[0, window)` ticks.
    /// Ensures a single button press cannot trigger two chained moves.
    pub fn consume_press(
        &mut self,
        current_tick: u32,
        window: u16,
        btn: ButtonMask,
        dir_filter: Option<RelDir>,
    ) -> Option<RelDir> {
        self.consume_matching(current_tick, window, btn, dir_filter, false)
    }

    /// Consumes the newest unconsumed press of `btn` inside `[0, window)` ticks that qualifies
    /// as a technique: either the modifier was held on the press tick, or it is held right now.
    pub fn consume_technique_press(
        &mut self,
        current_tick: u32,
        window: u16,
        btn: ButtonMask,
        dir_filter: Option<RelDir>,
        technique_down_now: bool,
    ) -> Option<RelDir> {
        self.consume_matching(current_tick, window, btn, dir_filter, !technique_down_now)
    }

    fn consume_matching(
        &mut self,
        current_tick: u32,
        window: u16,
        btn: ButtonMask,
        dir_filter: Option<RelDir>,
        require_technique: bool,
    ) -> Option<RelDir> {
        let idx =
            self.find_unconsumed_idx(current_tick, window, btn, dir_filter, require_technique)?;
        let entry = &mut self.entries[idx];
        entry.consumed.insert(btn);
        Some(entry.dir)
    }

    fn find_unconsumed_idx(
        &self,
        current_tick: u32,
        window: u16,
        btn: ButtonMask,
        dir_filter: Option<RelDir>,
        require_technique: bool,
    ) -> Option<usize> {
        let max_age = u32::from(window);
        for offset in 0..self.len {
            let idx = (self.head + INPUT_BUFFER_CAPACITY - 1 - offset) % INPUT_BUFFER_CAPACITY;
            let entry = &self.entries[idx];
            if current_tick.saturating_sub(entry.tick) >= max_age {
                continue;
            }
            if entry.pressed.contains(btn)
                && !entry.consumed.contains(btn)
                && dir_filter.is_none_or(|d| entry.dir == d)
                && (!require_technique || entry.technique_down)
            {
                return Some(idx);
            }
        }
        None
    }

    /// Number of consecutive ticks `Heavy` has been held down.
    #[must_use]
    pub const fn heavy_held_ticks(&self) -> u16 {
        self.heavy_held_ticks
    }

    /// Most recent `(tick, held_ticks)` when `Heavy` transitioned from down to up.
    #[must_use]
    pub const fn last_heavy_release(&self) -> Option<(u32, u16)> {
        self.last_heavy_release
    }

    /// Clears all buffered entries and charge tracking.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Freezes the expiration age of buffered inputs during a hitstop tick so combos pressed
    /// inside heavy hitstop (5-15+ ticks) never expire before control resumes.
    pub fn freeze_age_for_hitstop(&mut self) {
        for offset in 0..self.len {
            let idx = (self.head + INPUT_BUFFER_CAPACITY - 1 - offset) % INPUT_BUFFER_CAPACITY;
            self.entries[idx].tick = self.entries[idx].tick.saturating_add(1);
        }
    }
}
