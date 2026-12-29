use glam::Vec3;

use crate::input::FighterSlot;

/// Fixed capacity of simultaneous in-flight projectiles (zero heap allocation per tick).
pub const MAX_ACTIVE_PROJECTILES: usize = 4;

/// Ticks before an implanted `DivergentPalm` delayed echo detonates.
pub const ECHO_DETONATION_DELAY_TICKS: u16 = 12;

/// Unguarded damage dealt by a delayed echo detonation.
pub const ECHO_DAMAGE: u16 = 60;

/// Chip damage dealt when a delayed echo detonates on an actively guarding target.
pub const ECHO_CHIP_DAMAGE: u16 = 12;

/// Blockstun applied when a delayed echo detonates on a guarding target.
pub const ECHO_BLOCKSTUN_TICKS: u16 = 12;

/// Distinct 3D projectile archetypes for the Tactician kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectileKind {
    GravityPull,
    Repulsor,
}

impl ProjectileKind {
    #[must_use]
    pub const fn speed(self) -> f32 {
        match self {
            Self::GravityPull => 15.5,
            Self::Repulsor => 25.0,
        }
    }

    #[must_use]
    pub const fn homing_deg_per_tick(self) -> f32 {
        match self {
            Self::GravityPull => 2.5,
            Self::Repulsor => 0.0,
        }
    }

    #[must_use]
    pub const fn radius(self) -> f32 {
        match self {
            Self::GravityPull => 0.62,
            Self::Repulsor => 0.58,
        }
    }

    #[must_use]
    pub const fn lifetime_ticks(self) -> u16 {
        match self {
            Self::GravityPull => 72,
            Self::Repulsor => 55,
        }
    }

    #[must_use]
    pub const fn damage(self) -> u16 {
        match self {
            Self::GravityPull => 75,
            Self::Repulsor => 145,
        }
    }

    #[must_use]
    pub const fn hitstop_ticks(self) -> u16 {
        match self {
            Self::GravityPull => 8,
            Self::Repulsor => 13,
        }
    }

    #[must_use]
    pub const fn blockstun_ticks(self) -> u16 {
        match self {
            Self::GravityPull => 11,
            Self::Repulsor => 15,
        }
    }
}

/// Active 3D projectile simulated deterministically at 60 Hz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projectile {
    pub owner: FighterSlot,
    pub kind: ProjectileKind,
    pub position: Vec3,
    pub velocity: Vec3,
    pub radius: f32,
    pub ticks_left: u16,
}

/// Fixed-capacity projectile pool owned by `ArenaSimulation`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ProjectilePool {
    slots: [Option<Projectile>; MAX_ACTIVE_PROJECTILES],
}

impl ProjectilePool {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [None; MAX_ACTIVE_PROJECTILES],
        }
    }

    /// Inserts a projectile into the first empty slot, or replaces the oldest from the same owner.
    pub fn spawn(&mut self, projectile: Projectile) {
        if let Some(empty) = self.slots.iter_mut().find(|slot| slot.is_none()) {
            *empty = Some(projectile);
            return;
        }
        if let Some(oldest_same_owner) = self
            .slots
            .iter_mut()
            .filter(|s| s.is_some_and(|p| p.owner == projectile.owner))
            .min_by_key(|s| s.map_or(u16::MAX, |p| p.ticks_left))
        {
            *oldest_same_owner = Some(projectile);
        } else {
            self.slots[0] = Some(projectile);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Projectile> + '_ {
        self.slots.iter().copied().flatten()
    }

    pub const fn slots_mut(&mut self) -> &mut [Option<Projectile>; MAX_ACTIVE_PROJECTILES] {
        &mut self.slots
    }

    pub const fn clear(&mut self) {
        self.slots = [None; MAX_ACTIVE_PROJECTILES];
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }
}

/// Delayed second-impact energy echo planted on a target by `DivergentPalm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelayedEcho {
    pub attacker: FighterSlot,
    pub ticks_left: u16,
    pub damage: u16,
}
