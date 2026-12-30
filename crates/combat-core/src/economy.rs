use crate::effects::MOMENTUM;
use crate::impact::{Consequence, Target};

/// Ticks between passive energy regeneration pulses.
pub const ENERGY_REGEN_INTERVAL_TICKS: u32 = 16;

/// Energy granted to a defender for blocking a melee hit.
pub const BLOCK_ENERGY_GAIN: u16 = 15;

/// Energy cost for a Just-Frame or stun-cancel Vanish.
pub const VANISH_ENERGY_COST: u16 = 150;

/// Damage of a Perfect Hit released from a charged `HeavySmash`, and the ceiling for timed ones.
pub const PERFECT_HIT_DAMAGE: u16 = 245;

/// Ticks up to and including impact in which a follow-up press turns a normal hit critical (50 ms).
pub const PERFECT_HIT_BASE_WINDOW: u16 = 3;

/// Extra window ticks granted by each Perfect Hit landed during the current Momentum.
pub const PERFECT_HIT_WINDOW_STEP: u16 = 2;

/// Widest possible Perfect Hit window (~116 ms).
pub const PERFECT_HIT_MAX_WINDOW: u16 = 7;

/// Hitstop freeze duration (ticks) on a Perfect Hit impact.
pub const PERFECT_HIT_HITSTOP_TICKS: u16 = 18;

/// Energy refunded to the attacker upon landing a Perfect Hit.
pub const PERFECT_HIT_ENERGY_REFUND: u16 = 150;

/// Consequences granted to the attacker upon landing a Perfect Hit.
pub const PERFECT_HIT_CONSEQUENCES: &[Consequence] = &[
    Consequence::Apply(Target::Caster, &MOMENTUM),
    Consequence::Energy(Target::Caster, PERFECT_HIT_ENERGY_REFUND as i16),
];

/// Minimum outward knockback speed (m/s) required to trigger an arena Wall Slam.
pub const WALL_SLAM_SPEED_THRESHOLD: f32 = 8.0;

/// Bonus damage dealt when a knocked-back fighter slams into the arena wall.
pub const WALL_SLAM_BONUS_DAMAGE: u16 = 35;

/// Perfect Hit window after landing `stacks` of them in the current Momentum.
#[must_use]
pub const fn perfect_hit_window(stacks: u8) -> u16 {
    let window = PERFECT_HIT_BASE_WINDOW + stacks as u16 * PERFECT_HIT_WINDOW_STEP;
    if window > PERFECT_HIT_MAX_WINDOW {
        PERFECT_HIT_MAX_WINDOW
    } else {
        window
    }
}

/// Damage of a normal hit upgraded to a timed Perfect Hit: double, up to the charged ceiling.
#[must_use]
pub const fn timed_perfect_damage(normal_damage: u16) -> u16 {
    let doubled = normal_damage.saturating_mul(2);
    if doubled > PERFECT_HIT_DAMAGE {
        PERFECT_HIT_DAMAGE
    } else {
        doubled
    }
}
