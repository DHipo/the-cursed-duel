/// Ticks between passive energy regeneration pulses.
pub const ENERGY_REGEN_INTERVAL_TICKS: u32 = 16;

/// Energy granted to a defender for blocking a melee hit.
pub const BLOCK_ENERGY_GAIN: u16 = 15;

/// Energy cost for a Just-Frame or stun-cancel Vanish.
pub const VANISH_ENERGY_COST: u16 = 150;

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
