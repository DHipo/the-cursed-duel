use crate::combat::ActionState;
use crate::locomotion::{FighterState, LocomotionState};
use crate::moves::move_spec;

/// Number of ticks retained in the oscilloscope Frame Meter timeline (1 second at 60 Hz).
pub const FRAME_METER_LEN: usize = 60;

/// Single-tick categorical state painted inside the Frame Meter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FrameStateKind {
    #[default]
    Neutral,
    Movement,
    Charge,
    Startup,
    Active,
    CancelWindow,
    Recovery,
    Guard,
    Blockstun,
    Hitstun,
    Invulnerable,
    Hitstop,
}

impl FrameStateKind {
    /// Classifies a fighter's state on the current tick for Frame Meter display.
    #[must_use]
    pub fn from_fighter(fighter: &FighterState) -> Self {
        if fighter.hitstop_ticks > 0 {
            return Self::Hitstop;
        }
        match fighter.action {
            ActionState::Locomotion(LocomotionState::GroundedFree) => Self::Neutral,
            ActionState::Locomotion(_) => Self::Movement,
            ActionState::Casting { .. } | ActionState::ChargingHeavy { .. } => Self::Charge,
            ActionState::Attacking { move_id, tick, .. } => {
                if fighter.action.has_open_cancel_window() {
                    Self::CancelWindow
                } else {
                    let spec = move_spec(move_id);
                    if spec.is_active(tick) {
                        Self::Active
                    } else if spec.is_startup(tick) {
                        Self::Startup
                    } else {
                        Self::Recovery
                    }
                }
            }
            ActionState::Guarding { blockstun_ticks } => {
                if blockstun_ticks > 0 {
                    Self::Blockstun
                } else {
                    Self::Guard
                }
            }
            ActionState::Vanish { .. }
            | ActionState::Knockdown { .. }
            | ActionState::KnockedOut => Self::Invulnerable,
            ActionState::Hitstun { .. } => Self::Hitstun,
        }
    }
}

/// Fixed 60-tick circular track for one combatant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameTrack {
    cells: [FrameStateKind; FRAME_METER_LEN],
    cursor: usize,
}

impl Default for FrameTrack {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameTrack {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cells: [FrameStateKind::Neutral; FRAME_METER_LEN],
            cursor: 0,
        }
    }

    pub fn record(&mut self, state: FrameStateKind) {
        self.cells[self.cursor] = state;
        self.cursor = (self.cursor + 1) % FRAME_METER_LEN;
    }

    /// Returns all 60 cells ordered oldest (`[0]`) to newest (`[FRAME_METER_LEN - 1]`).
    #[must_use]
    pub fn ordered(&self) -> [FrameStateKind; FRAME_METER_LEN] {
        let mut out = [FrameStateKind::Neutral; FRAME_METER_LEN];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.cells[(self.cursor + i) % FRAME_METER_LEN];
        }
        out
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

/// Paired 60-tick Frame Meter tracking P1, P2, and latest P1 frame advantage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameMeter {
    pub p1: FrameTrack,
    pub p2: FrameTrack,
    /// Positive means P1 recovers earlier than P2 (`p2_busy - p1_busy`).
    pub p1_advantage: Option<i32>,
}

impl FrameMeter {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            p1: FrameTrack::new(),
            p2: FrameTrack::new(),
            p1_advantage: None,
        }
    }

    pub fn reset(&mut self) {
        self.p1.reset();
        self.p2.reset();
        self.p1_advantage = None;
    }
}
