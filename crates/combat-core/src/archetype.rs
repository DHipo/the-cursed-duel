use crate::moves::MoveId;

/// Maximum energy reserve per combatant.
pub const MAX_ENERGY: u16 = 1000;

/// Starting energy at match start / reset.
pub const STARTING_ENERGY: u16 = 300;

/// Energy gained per tick while actively holding Charge (`Q` / `C` / `LT`).
pub const ENERGY_CHARGE_PER_TICK: u16 = 8;

/// Energy cost for a Just-Frame or stun-cancel Vanish.
pub const VANISH_ENERGY_COST: u16 = 150;

/// Duration (ticks) of the Awakened Zone buff triggered by a Critical Flash (10 s at 60 Hz).
pub const AWAKENED_DURATION_TICKS: u16 = 600;

/// Flat damage dealt by a Just-Frame Critical Flash strike.
pub const CRITICAL_FLASH_DAMAGE: u16 = 245;

/// Hitstop freeze duration (ticks) on a Critical Flash impact.
pub const CRITICAL_FLASH_HITSTOP_TICKS: u16 = 18;

/// Energy refunded to the attacker upon landing a Critical Flash.
pub const CRITICAL_FLASH_ENERGY_REFUND: u16 = 150;

/// Minimum outward knockback speed (m/s) required to trigger an arena Wall Slam.
pub const WALL_SLAM_SPEED_THRESHOLD: f32 = 8.0;

/// Bonus damage dealt when a knocked-back fighter slams into the arena wall.
pub const WALL_SLAM_BONUS_DAMAGE: u16 = 35;

/// Signature technique button slots triggered via `Charge + Light` or `Charge + Heavy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TechniqueSlot {
    Primary,
    Secondary,
}

/// Asymmetric white-label fighter archetypes defining movement tuning, Critical Flash window,
/// and signature energy techniques.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FighterArchetype {
    #[default]
    VesselBrawler,
    ArcaneZoner,
}

impl FighterArchetype {
    /// Human-readable display label for telemetry HUD rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::VesselBrawler => "Vessel Brawler",
            Self::ArcaneZoner => "Arcane Tactician",
        }
    }

    /// Homing dash speed multiplier distinguishing rushdown vs control archetypes.
    #[must_use]
    pub const fn homing_dash_speed_scale(self) -> f32 {
        match self {
            Self::VesselBrawler => 1.10,
            Self::ArcaneZoner => 1.00,
        }
    }

    /// Sidestep speed multiplier distinguishing agile spacing archetypes.
    #[must_use]
    pub const fn sidestep_speed_scale(self) -> f32 {
        match self {
            Self::VesselBrawler => 1.00,
            Self::ArcaneZoner => 1.12,
        }
    }

    /// Just-Frame `HeavySmash` release window that triggers a Critical Flash.
    /// Regular full guard-break starts at tick 16 (`16..=19` and `23..=28` remain normal guard-break).
    #[must_use]
    pub const fn is_critical_flash_charge(self, charge_ticks: u16) -> bool {
        match self {
            Self::VesselBrawler => charge_ticks >= 20 && charge_ticks <= 22,
            Self::ArcaneZoner => charge_ticks >= 21 && charge_ticks <= 22,
        }
    }

    /// Returns `(move_id, base_energy_cost)` for a signature technique slot.
    #[must_use]
    pub const fn technique_move(self, slot: TechniqueSlot) -> (MoveId, u16) {
        match (self, slot) {
            (Self::VesselBrawler, TechniqueSlot::Primary) => (MoveId::DivergentPalm, 200),
            (Self::VesselBrawler, TechniqueSlot::Secondary) => (MoveId::ShockwaveSlam, 280),
            (Self::ArcaneZoner, TechniqueSlot::Primary) => (MoveId::GravityPullOrb, 220),
            (Self::ArcaneZoner, TechniqueSlot::Secondary) => (MoveId::RepulsorBlast, 280),
        }
    }
}

/// Applies the 20% Awakened Zone energy cost discount.
#[must_use]
pub const fn effective_energy_cost(base_cost: u16, awakened: bool) -> u16 {
    if awakened {
        (base_cost * 4) / 5
    } else {
        base_cost
    }
}

/// Applies the 25% Awakened Zone energy gain bonus.
#[must_use]
pub const fn scale_energy_gain(base_gain: u16, awakened: bool) -> u16 {
    if awakened {
        (base_gain * 5) / 4
    } else {
        base_gain
    }
}
