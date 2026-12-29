pub(crate) mod brawler;
pub(crate) mod common;
pub(crate) mod tactician;
#[cfg(test)]
mod tests;

use crate::casting::{BoostKeys, TickWindow};
use crate::moves::{CancelRoute, MoveId, StarterRoute, TechniqueRoute, move_spec};

pub use common::{DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS};

/// Asymmetric white-label fighter archetypes defining movement tuning, Critical Flash window,
/// and signature energy techniques.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FighterArchetype {
    #[default]
    VesselBrawler,
    ArcaneZoner,
}

/// Replaces the outgoing cancel routes of `from` for a specific fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComboOverride {
    pub from: MoveId,
    pub routes: &'static [CancelRoute],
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

/// Everything that makes one fighter different from another. To add a fighter: a new variant,
/// its module under `fighters/`, and its entry in [`FighterArchetype::ALL`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FighterSpec {
    /// Display name for the telemetry HUD.
    pub label: &'static str,
    pub stats: FighterStats,
    pub homing_dash_speed_scale: f32,
    pub sidestep_speed_scale: f32,
    /// Charge ticks on which releasing `HeavySmash` lands a Critical Flash. The rest of the full
    /// charge only breaks guards.
    pub critical_flash_charge: TickWindow,
    /// Keys that boost a cast, in order: an easy one first, then one away from the movement keys.
    pub boost_sequence: [BoostKeys; 2],
    /// Grounded techniques cast from neutral or fired immediately inside a `technique_window`.
    pub ground_techniques: &'static [TechniqueRoute],
    /// Grounded command starters evaluated in specificity order.
    pub ground_starters: &'static [StarterRoute],
    /// Airborne command starters evaluated in specificity order.
    pub air_starters: &'static [StarterRoute],
    /// Per-fighter cancel-tree overrides replacing `move_spec(from).cancel_routes`.
    pub combo_overrides: &'static [ComboOverride],
    /// AI personality data driving option scoring and neutral spacing.
    pub ai_profile: AiProfile,
}

impl FighterSpec {
    /// Returns the outgoing cancel routes for `move_id`, applying any fighter-specific override.
    #[must_use]
    pub fn cancel_routes(&self, move_id: MoveId) -> &'static [CancelRoute] {
        self.combo_overrides
            .iter()
            .find(|entry| entry.from == move_id)
            .map_or_else(|| move_spec(move_id).cancel_routes, |entry| entry.routes)
    }
}

/// Returns the static data of a fighter.
#[must_use]
pub const fn fighter_spec(archetype: FighterArchetype) -> &'static FighterSpec {
    match archetype {
        FighterArchetype::VesselBrawler => &brawler::SPEC,
        FighterArchetype::ArcaneZoner => &tactician::SPEC,
    }
}

impl FighterArchetype {
    /// Every playable fighter, in selection order.
    pub const ALL: [Self; 2] = [Self::VesselBrawler, Self::ArcaneZoner];

    /// Human-readable display label for telemetry HUD rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        fighter_spec(self).label
    }

    #[must_use]
    pub const fn is_critical_flash_charge(self, charge_ticks: u16) -> bool {
        fighter_spec(self)
            .critical_flash_charge
            .contains(charge_ticks)
    }

    #[must_use]
    pub const fn boost_sequence(self) -> [BoostKeys; 2] {
        fighter_spec(self).boost_sequence
    }
}
