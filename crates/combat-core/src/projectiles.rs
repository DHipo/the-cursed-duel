use glam::Vec3;

use crate::casting::CastPower;
use crate::impact::Impact;
use crate::input::FighterSlot;
use crate::moves::MoveId;

/// Fixed capacity of simultaneous in-flight projectiles (zero heap allocation per tick).
pub const MAX_ACTIVE_PROJECTILES: usize = 4;

/// Forward offset (meters) ahead of the caster where projectiles spawn.
pub(crate) const PROJECTILE_SPAWN_FORWARD: f32 = 1.1;

/// Placeholder visual hint for drawing projectiles; combat rules never read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectileShape {
    Orb,
    Slab,
}

/// Immutable flight and impact data of one projectile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectileSpec {
    pub shape: ProjectileShape,
    pub speed: f32,
    pub homing_deg_per_tick: f32,
    pub radius: f32,
    pub lifetime_ticks: u16,
    pub on_hit: &'static Impact,
}

/// Active 3D projectile simulated deterministically at 60 Hz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projectile {
    pub owner: FighterSlot,
    /// Technique that fired this projectile, credited in combat events.
    pub source: MoveId,
    pub spec: &'static ProjectileSpec,
    pub position: Vec3,
    pub velocity: Vec3,
    pub radius: f32,
    pub damage: u16,
    /// Outgoing damage percentage snapshotted from the caster when thrown.
    pub outgoing_damage_percent: i32,
    pub power: CastPower,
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
