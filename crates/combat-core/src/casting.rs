use crate::fighters::FighterArchetype;

/// Ticks spent casting a technique from neutral (600 ms) before its own startup begins.
pub const CAST_TICKS: u16 = 36;

/// Inclusive range of ticks in which a timed press counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickWindow {
    pub start: u16,
    pub end: u16,
}

impl TickWindow {
    #[must_use]
    pub const fn contains(self, tick: u16) -> bool {
        tick >= self.start && tick <= self.end
    }
}

/// Windows for the first and second boost keys.
pub const BOOST_WINDOWS: [TickWindow; 2] = [
    TickWindow { start: 6, end: 19 },
    TickWindow { start: 21, end: 35 },
];

/// Device-agnostic boost keys pressed on one tick. "Near" keys sit beside the movement keys;
/// "far" keys force the hand off them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BoostKeys(u8);

impl BoostKeys {
    pub const NONE: Self = Self(0);
    pub const NEAR_A: Self = Self(1 << 0);
    pub const NEAR_B: Self = Self(1 << 1);
    pub const FAR_A: Self = Self(1 << 2);
    pub const FAR_B: Self = Self(1 << 3);

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` when exactly one boost key is set.
    #[must_use]
    pub const fn is_single(self) -> bool {
        self.0.count_ones() == 1
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Power a technique is released with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CastPower {
    #[default]
    Base,
    Boosted,
    Full,
}

impl CastPower {
    #[must_use]
    pub const fn scale_damage(self, damage: u16) -> u16 {
        let percent = match self {
            Self::Base => 100,
            Self::Boosted => 125,
            Self::Full => 160,
        };
        (damage as u32 * percent / 100) as u16
    }

    #[must_use]
    pub const fn radius_scale(self) -> f32 {
        match self {
            Self::Base => 1.0,
            Self::Boosted => 1.15,
            Self::Full => 1.35,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Base => "Base",
            Self::Boosted => "Boosted",
            Self::Full => "FULL",
        }
    }
}

/// Boost progress of a cast. One wrong or mistimed key locks the power reached so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CastProgress {
    pub power: CastPower,
    pub locked: bool,
}

impl CastProgress {
    /// The key that would raise the power on this cast tick, if any.
    #[must_use]
    pub fn expected_key(self, archetype: FighterArchetype, tick: u16) -> Option<BoostKeys> {
        if self.locked {
            return None;
        }
        let stage = match self.power {
            CastPower::Base => 0,
            CastPower::Boosted => 1,
            CastPower::Full => return None,
        };
        BOOST_WINDOWS[stage]
            .contains(tick)
            .then(|| archetype.boost_sequence()[stage])
    }

    /// Applies the boost keys pressed on this cast tick.
    #[must_use]
    pub fn after_press(self, archetype: FighterArchetype, tick: u16, pressed: BoostKeys) -> Self {
        if pressed.is_empty() || self.locked {
            return self;
        }
        if self.expected_key(archetype, tick) != Some(pressed) {
            return Self {
                locked: true,
                ..self
            };
        }
        Self {
            power: match self.power {
                CastPower::Base => CastPower::Boosted,
                CastPower::Boosted | CastPower::Full => CastPower::Full,
            },
            locked: false,
        }
    }
}
