#[cfg(test)]
mod tests;

use crate::casting::BoostKeys;
use crate::effects::{EffectSpec, Modifier};
use crate::impact::{Consequence, Target};

/// Cost paid by the caster to invoke a ritual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Price {
    /// Percentage of the caster's current HP, at least `minimum`; may knock the caster out.
    HealthPercent { percent: u8, minimum: u16 },
    /// Raw energy cost, scaled through the caster's cost modifiers.
    Energy(u16),
    /// Timed effect applied to the caster.
    Burden(&'static EffectSpec),
}

/// Immutable data of one ritual: key sequence, per-round limit, mandatory price, and consequences.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RitualSpec {
    pub label: &'static str,
    /// Single keys pressed in order while the ritual key is held (`1..=3`).
    pub keys: &'static [BoostKeys],
    pub uses_per_round: u8,
    pub price: Price,
    pub effects: &'static [Consequence],
}

/// Timed damage buff granted by [`BLOOD_PACT`].
pub static BLOOD_PACT_EFFECT: EffectSpec = EffectSpec {
    label: "Sangre",
    duration_ticks: 600,
    modifiers: &[Modifier::DamageDealt(30)],
};

/// Sacrifices 15 % of current HP (minimum 80) for +30 % damage dealt for 600 ticks.
/// Not reachable from live game input yet.
pub static BLOOD_PACT: RitualSpec = RitualSpec {
    label: "Pacto de sangre",
    keys: &[BoostKeys::NEAR_A],
    uses_per_round: 1,
    price: Price::HealthPercent {
        percent: 15,
        minimum: 80,
    },
    effects: &[Consequence::Apply(Target::Caster, &BLOOD_PACT_EFFECT)],
};

/// Validates a ritual's key sequence, use count, effect list, and price bounds.
pub fn validate_ritual(spec: &RitualSpec) -> Result<(), &'static str> {
    if spec.keys.is_empty() || spec.keys.len() > 3 {
        return Err("ritual must have 1 to 3 keys");
    }
    if spec.keys.iter().any(|key| !key.is_single()) {
        return Err("ritual keys must be non-empty single keys");
    }
    if spec.uses_per_round == 0 {
        return Err("ritual must allow at least one use per round");
    }
    if spec.effects.is_empty() {
        return Err("ritual must have at least one effect");
    }
    if let Price::HealthPercent { percent, .. } = spec.price
        && !(1..=100).contains(&percent)
    {
        return Err("ritual health percent must be in 1..=100");
    }
    Ok(())
}
