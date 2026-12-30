pub(crate) mod brawler;
pub(crate) mod common;
pub(crate) mod tactician;
#[cfg(test)]
mod tests;

use crate::casting::{BoostKeys, TickWindow};
use crate::moves::{CancelRoute, MoveId, StarterRoute, TechniqueRoute, move_spec};

pub use common::{COMMON_NORMALS, DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS};

/// Asymmetric white-label fighter archetypes defining movement tuning, Perfect Hit window,
/// and signature energy techniques.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FighterArchetype {
    #[default]
    Brawler,
    ArcaneZoner,
}

/// Replaces the outgoing cancel routes of `from` for a specific fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComboOverride {
    pub from: MoveId,
    pub routes: &'static [CancelRoute],
}

/// Shared or overridden physical moves: starters and cancel-tree overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalMoves {
    /// Grounded command starters evaluated in specificity order.
    pub ground_starters: &'static [StarterRoute],
    /// Airborne command starters evaluated in specificity order.
    pub air_starters: &'static [StarterRoute],
    /// Per-fighter cancel-tree overrides replacing `move_spec(from).cancel_routes`.
    pub combo_overrides: &'static [ComboOverride],
}

/// Per-fighter dash and sidestep speed multipliers expressed as integer percentages (`100` = 1.0x).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Movement {
    pub dash_percent: u16,
    pub sidestep_percent: u16,
}

impl Movement {
    pub const DEFAULT: Self = Self {
        dash_percent: 100,
        sidestep_percent: 100,
    };

    #[must_use]
    pub const fn dash_scale(self) -> f32 {
        self.dash_percent as f32 / 100.0
    }

    #[must_use]
    pub const fn sidestep_scale(self) -> f32 {
        self.sidestep_percent as f32 / 100.0
    }
}

/// Ordered strength band for matchup warnings and balance reports; combat rules must not read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum PowerTier {
    Low,
    Modest,
    #[default]
    Standard,
    High,
    Apex,
}

/// Per-fighter baseline attributes read by rules, AI, and HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FighterStats {
    pub power: PowerTier,
    pub max_hp: u16,
    pub damage_percent: u16,
    pub speed_percent: u16,
    pub max_energy: u16,
    pub starting_energy: u16,
    pub energy_regen: u16,
}

impl FighterStats {
    pub const DEFAULT: Self = Self {
        power: PowerTier::Standard,
        max_hp: 1000,
        damage_percent: 100,
        speed_percent: 100,
        max_energy: 1000,
        starting_energy: 300,
        energy_regen: 4,
    };
}

/// Personality weights read only by the AI; combat rules must never read them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiProfile {
    /// Target horizontal spacing (meters) in neutral.
    pub preferred_distance: f32,
    /// Tendency to press attacks and close in (`0..=100`).
    pub aggression: u8,
    /// Tendency to spend energy on techniques over normal strikes (`0..=100`).
    pub technique: u8,
    /// Tendency to back off when closer than `preferred_distance` (`0..=100`).
    pub retreat: u8,
    /// Willingness to gamble on slower, high-reward moves and risky commitments (`0..=100`).
    pub risk: u8,
}

impl AiProfile {
    pub const DEFAULT: Self = Self {
        preferred_distance: 3.0,
        aggression: 50,
        technique: 50,
        retreat: 50,
        risk: 50,
    };
}

/// Everything that makes one fighter different from another. To add a fighter: a new variant,
/// its module under `fighters/`, and its entry in [`FighterArchetype::ALL`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FighterSpec {
    /// Display name for the telemetry HUD.
    pub label: &'static str,
    pub stats: FighterStats,
    pub movement: Movement,
    /// Charge ticks on which releasing `HeavySmash` lands a Perfect Hit. The rest of the full
    /// charge only breaks guards.
    pub perfect_hit_charge: TickWindow,
    /// Keys that boost a cast, in order: an easy one first, then one away from the movement keys.
    pub boost_sequence: [BoostKeys; 2],
    /// Physical starters and cancel-tree overrides (usually [`COMMON_NORMALS`]).
    pub normals: &'static NormalMoves,
    /// Grounded techniques cast from neutral or fired immediately inside a `technique_window`.
    pub techniques: &'static [TechniqueRoute],
    /// AI personality data driving option scoring and neutral spacing.
    pub ai: AiProfile,
}

impl FighterSpec {
    pub const DEFAULT: Self = Self {
        label: "",
        stats: FighterStats::DEFAULT,
        movement: Movement::DEFAULT,
        perfect_hit_charge: TickWindow { start: 20, end: 22 },
        boost_sequence: [BoostKeys::NEAR_A, BoostKeys::FAR_A],
        normals: &COMMON_NORMALS,
        techniques: &[],
        ai: AiProfile::DEFAULT,
    };

    /// Returns the outgoing cancel routes for `move_id`, applying any fighter-specific override.
    #[must_use]
    pub fn cancel_routes(&self, move_id: MoveId) -> &'static [CancelRoute] {
        self.normals
            .combo_overrides
            .iter()
            .find(|entry| entry.from == move_id)
            .map_or_else(|| move_spec(move_id).cancel_routes, |entry| entry.routes)
    }
}

/// Returns the static data of a fighter.
#[must_use]
pub const fn fighter_spec(archetype: FighterArchetype) -> &'static FighterSpec {
    match archetype {
        FighterArchetype::Brawler => &brawler::SPEC,
        FighterArchetype::ArcaneZoner => &tactician::SPEC,
    }
}

impl FighterArchetype {
    /// Every playable fighter, in selection order.
    pub const ALL: [Self; 2] = [Self::Brawler, Self::ArcaneZoner];

    /// Human-readable display label for telemetry HUD rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        fighter_spec(self).label
    }

    #[must_use]
    pub const fn is_perfect_hit_charge(self, charge_ticks: u16) -> bool {
        fighter_spec(self).perfect_hit_charge.contains(charge_ticks)
    }

    #[must_use]
    pub const fn boost_sequence(self) -> [BoostKeys; 2] {
        fighter_spec(self).boost_sequence
    }
}
