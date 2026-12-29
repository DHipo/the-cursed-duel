use glam::Vec2;

use crate::casting::BoostKeys;

/// Identifies one of the two combatants in a 1v1 duel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FighterSlot {
    P1,
    P2,
}

impl FighterSlot {
    /// Returns the opposing combatant slot.
    #[must_use]
    pub const fn opponent(self) -> Self {
        match self {
            Self::P1 => Self::P2,
            Self::P2 => Self::P1,
        }
    }
}

/// Directional movement input expressed relative to the actor -> opponent lock-on axis.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LockOnMoveInput {
    /// `+1.0` moves toward opponent, `-1.0` moves away.
    pub forward: f32,
    /// `+1.0` orbits right, `-1.0` orbits left.
    pub strafe: f32,
}

impl LockOnMoveInput {
    pub const NEUTRAL: Self = Self {
        forward: 0.0,
        strafe: 0.0,
    };

    /// Sanitizes non-finite inputs, clamps to `[-1, 1]`, and normalizes diagonals to unit length.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let f = if self.forward.is_finite() {
            self.forward.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let s = if self.strafe.is_finite() {
            self.strafe.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let v = Vec2::new(s, f);
        let len_sq = v.length_squared();
        let clamped = if len_sq > 1.0 { v / len_sq.sqrt() } else { v };
        Self {
            forward: clamped.y,
            strafe: clamped.x,
        }
    }
}

/// Per-tick input snapshot for a single combatant.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerInputFrame {
    pub movement: LockOnMoveInput,
    pub jump_just_pressed: bool,
    pub dash_just_pressed: bool,
    pub light_just_pressed: bool,
    pub heavy_just_pressed: bool,
    pub heavy_down: bool,
    pub guard_just_pressed: bool,
    pub guard_down: bool,
    /// Held modifier that turns Light/Heavy into techniques.
    pub technique_down: bool,
    pub boost_just_pressed: BoostKeys,
}

impl PlayerInputFrame {
    pub const NEUTRAL: Self = Self {
        movement: LockOnMoveInput::NEUTRAL,
        jump_just_pressed: false,
        dash_just_pressed: false,
        light_just_pressed: false,
        heavy_just_pressed: false,
        heavy_down: false,
        guard_just_pressed: false,
        guard_down: false,
        technique_down: false,
        boost_just_pressed: BoostKeys::NONE,
    };
}

/// Synchronized input pair sampled for a single 60 Hz simulation tick.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DualInputFrame {
    pub p1: PlayerInputFrame,
    pub p2: PlayerInputFrame,
}

impl DualInputFrame {
    pub const NEUTRAL: Self = Self {
        p1: PlayerInputFrame::NEUTRAL,
        p2: PlayerInputFrame::NEUTRAL,
    };
}
