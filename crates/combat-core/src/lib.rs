#![forbid(unsafe_code)]

use glam::Vec3;

/// Fixed simulation tick rate (60 Hz). All combat timing is expressed in integer ticks.
pub const SIMULATION_HZ: u16 = 60;

/// Canonical up axis for the grounded 3D arena simulation.
pub const WORLD_UP: Vec3 = Vec3::Y;

/// Deterministic discrete simulation frame counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Tick(pub u32);

impl Tick {
    /// Returns the next simulation tick, saturating at `u32::MAX` instead of wrapping or panicking.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_advances_deterministically_at_60hz() {
        assert_eq!(SIMULATION_HZ, 60);
        assert_eq!(WORLD_UP, Vec3::Y);
        assert_eq!(Tick::default().next(), Tick(1));
        assert_eq!(Tick(u32::MAX).next(), Tick(u32::MAX));
    }
}
