use crate::casting::{BoostKeys, TickWindow};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::moves::{CancelRoute, CancelTarget, CancelTrigger, MoveId, StarterRoute, move_spec};

/// Maximum energy reserve per combatant.
pub const MAX_ENERGY: u16 = 1000;

/// Starting energy at match start / reset.
pub const STARTING_ENERGY: u16 = 300;

/// Ticks between passive energy regeneration pulses.
pub const ENERGY_REGEN_INTERVAL_TICKS: u32 = 16;

/// Energy granted by each passive regeneration pulse (15 per second).
pub const ENERGY_REGEN_AMOUNT: u16 = 4;

/// Energy granted to a defender for blocking a melee hit.
pub const BLOCK_ENERGY_GAIN: u16 = 15;

/// Energy cost for a Just-Frame or stun-cancel Vanish.
pub const VANISH_ENERGY_COST: u16 = 150;

/// Duration (ticks) of the Awakened Zone buff triggered by a Critical Flash (10 s at 60 Hz).
pub const AWAKENED_DURATION_TICKS: u16 = 600;

/// Damage of a Critical Flash released from a charged `HeavySmash`, and the ceiling for timed ones.
pub const CRITICAL_FLASH_DAMAGE: u16 = 245;

/// Ticks up to and including impact in which a follow-up press turns a normal hit critical (50 ms).
pub const CRITICAL_FLASH_BASE_WINDOW: u16 = 3;

/// Extra window ticks granted by each Critical Flash landed during the current Awakened Zone.
pub const CRITICAL_FLASH_WINDOW_STEP: u16 = 2;

/// Widest possible Critical Flash window (~116 ms).
pub const CRITICAL_FLASH_MAX_WINDOW: u16 = 7;

/// Hitstop freeze duration (ticks) on a Critical Flash impact.
pub const CRITICAL_FLASH_HITSTOP_TICKS: u16 = 18;

/// Energy refunded to the attacker upon landing a Critical Flash.
pub const CRITICAL_FLASH_ENERGY_REFUND: u16 = 150;

/// Minimum outward knockback speed (m/s) required to trigger an arena Wall Slam.
pub const WALL_SLAM_SPEED_THRESHOLD: f32 = 8.0;

/// Bonus damage dealt when a knocked-back fighter slams into the arena wall.
pub const WALL_SLAM_BONUS_DAMAGE: u16 = 35;

/// Signature technique slots triggered via `Technique + Light` or `Technique + Heavy`.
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

/// One signature technique and what it costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TechniqueSpec {
    pub move_id: MoveId,
    pub energy_cost: u16,
}

/// Replaces the outgoing cancel routes of `from` for a specific fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComboOverride {
    pub from: MoveId,
    pub routes: &'static [CancelRoute],
}

/// Default grounded starter routes shared by BT3-style fighters.
pub const DEFAULT_GROUND_STARTERS: [StarterRoute; 6] = [
    StarterRoute {
        trigger: CancelTrigger::Technique(ButtonMask::HEAVY),
        target: CancelTarget::CastTechnique(TechniqueSlot::Secondary),
    },
    StarterRoute {
        trigger: CancelTrigger::Technique(ButtonMask::LIGHT),
        target: CancelTarget::CastTechnique(TechniqueSlot::Primary),
    },
    StarterRoute {
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    StarterRoute {
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        target: CancelTarget::Move(MoveId::SweepKick),
    },
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
    },
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        target: CancelTarget::Move(MoveId::Rush1),
    },
];

/// Default airborne starter routes shared by BT3-style fighters.
pub const DEFAULT_AIR_STARTERS: [StarterRoute; 2] = [
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        target: CancelTarget::Move(MoveId::AirSmashDown),
    },
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        target: CancelTarget::Move(MoveId::AirRush1),
    },
];

/// Everything that makes one fighter different from another. To add a fighter: a new variant,
/// one of these, and its entry in [`FighterArchetype::ALL`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FighterSpec {
    /// Display name for the telemetry HUD.
    pub label: &'static str,
    pub homing_dash_speed_scale: f32,
    pub sidestep_speed_scale: f32,
    /// Charge ticks on which releasing `HeavySmash` lands a Critical Flash. The rest of the full
    /// charge only breaks guards.
    pub critical_flash_charge: TickWindow,
    /// Keys that boost a cast, in order: an easy one first, then one away from the movement keys.
    pub boost_sequence: [BoostKeys; 2],
    pub primary: TechniqueSpec,
    pub secondary: TechniqueSpec,
    /// Grounded command starters evaluated in specificity order.
    pub ground_starters: &'static [StarterRoute],
    /// Airborne command starters evaluated in specificity order.
    pub air_starters: &'static [StarterRoute],
    /// Per-fighter cancel-tree overrides replacing `move_spec(from).cancel_routes`.
    pub combo_overrides: &'static [ComboOverride],
    /// How often an AI playing this fighter casts when a technique is available.
    pub technique_bias_percent: u32,
    /// How often an AI playing this fighter backs off instead of attacking at close range.
    pub retreat_percent: u32,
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

const VESSEL_BRAWLER: FighterSpec = FighterSpec {
    label: "Vessel Brawler",
    homing_dash_speed_scale: 1.10,
    sidestep_speed_scale: 1.00,
    critical_flash_charge: TickWindow { start: 20, end: 22 },
    boost_sequence: [BoostKeys::NEAR_B, BoostKeys::FAR_B],
    primary: TechniqueSpec {
        move_id: MoveId::EchoSlab,
        energy_cost: 200,
    },
    secondary: TechniqueSpec {
        move_id: MoveId::ShockwaveSlam,
        energy_cost: 280,
    },
    ground_starters: &DEFAULT_GROUND_STARTERS,
    air_starters: &DEFAULT_AIR_STARTERS,
    combo_overrides: &[],
    technique_bias_percent: 25,
    retreat_percent: 5,
};

const ARCANE_ZONER: FighterSpec = FighterSpec {
    label: "Arcane Tactician",
    homing_dash_speed_scale: 1.00,
    sidestep_speed_scale: 1.12,
    critical_flash_charge: TickWindow { start: 21, end: 22 },
    boost_sequence: [BoostKeys::NEAR_A, BoostKeys::FAR_A],
    primary: TechniqueSpec {
        move_id: MoveId::GravityPullOrb,
        energy_cost: 220,
    },
    secondary: TechniqueSpec {
        move_id: MoveId::RepulsorBlast,
        energy_cost: 280,
    },
    ground_starters: &DEFAULT_GROUND_STARTERS,
    air_starters: &DEFAULT_AIR_STARTERS,
    combo_overrides: &[],
    technique_bias_percent: 60,
    retreat_percent: 20,
};

/// Returns the static data of a fighter.
#[must_use]
pub const fn fighter_spec(archetype: FighterArchetype) -> &'static FighterSpec {
    match archetype {
        FighterArchetype::VesselBrawler => &VESSEL_BRAWLER,
        FighterArchetype::ArcaneZoner => &ARCANE_ZONER,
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

    /// Returns `(move_id, base_energy_cost)` for a signature technique slot.
    #[must_use]
    pub const fn technique_move(self, slot: TechniqueSlot) -> (MoveId, u16) {
        let spec = fighter_spec(self);
        let technique = match slot {
            TechniqueSlot::Primary => spec.primary,
            TechniqueSlot::Secondary => spec.secondary,
        };
        (technique.move_id, technique.energy_cost)
    }
}

/// Critical Flash window after landing `stacks` flashes in the current Awakened Zone.
#[must_use]
pub const fn critical_flash_window(stacks: u8) -> u16 {
    let window = CRITICAL_FLASH_BASE_WINDOW + stacks as u16 * CRITICAL_FLASH_WINDOW_STEP;
    if window > CRITICAL_FLASH_MAX_WINDOW {
        CRITICAL_FLASH_MAX_WINDOW
    } else {
        window
    }
}

/// Damage of a normal hit upgraded to a timed Critical Flash: double, up to the charged ceiling.
#[must_use]
pub const fn timed_flash_damage(normal_damage: u16) -> u16 {
    let doubled = normal_damage.saturating_mul(2);
    if doubled > CRITICAL_FLASH_DAMAGE {
        CRITICAL_FLASH_DAMAGE
    } else {
        doubled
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

#[cfg(test)]
mod tests;
