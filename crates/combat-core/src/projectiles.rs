use glam::Vec3;

use crate::casting::CastPower;
use crate::combat::HitstunKind;
use crate::input::FighterSlot;
use crate::moves::MoveId;

/// Fixed capacity of simultaneous in-flight projectiles (zero heap allocation per tick).
pub const MAX_ACTIVE_PROJECTILES: usize = 4;

/// Ticks before an implanted `EchoSlab` delayed echo detonates.
pub const ECHO_DETONATION_DELAY_TICKS: u16 = 12;

/// Unguarded damage dealt by a delayed echo detonation.
pub const ECHO_DAMAGE: u16 = 60;

/// Chip damage dealt when a delayed echo detonates on an actively guarding target.
pub const ECHO_CHIP_DAMAGE: u16 = 12;

/// Blockstun applied when a delayed echo detonates on a guarding target.
pub const ECHO_BLOCKSTUN_TICKS: u16 = 12;

/// Distinct 3D projectile archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectileKind {
    GravityPull,
    Repulsor,
    /// Flat slab that plants a delayed echo on an unguarded target.
    EchoSlab,
}

/// How an unguarded target reacts. Positive speeds push away from the caster, negative ones pull.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectileReaction {
    pub kind: HitstunKind,
    pub stun_ticks: u16,
    pub speed_away: f32,
    pub speed_y: f32,
}

/// Immutable flight and impact data of one projectile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectileSpec {
    /// Technique credited in combat events.
    pub move_id: MoveId,
    pub speed: f32,
    pub homing_deg_per_tick: f32,
    pub radius: f32,
    pub lifetime_ticks: u16,
    pub damage: u16,
    pub hitstop_ticks: u16,
    pub blockstun_ticks: u16,
    pub reaction: ProjectileReaction,
    /// Base damage of the delayed echo planted on an unguarded target, if any.
    pub planted_echo_damage: Option<u16>,
}

const GRAVITY_PULL: ProjectileSpec = ProjectileSpec {
    move_id: MoveId::GravityPullOrb,
    speed: 15.5,
    homing_deg_per_tick: 2.5,
    radius: 0.62,
    lifetime_ticks: 72,
    damage: 75,
    hitstop_ticks: 8,
    blockstun_ticks: 11,
    reaction: ProjectileReaction {
        kind: HitstunKind::Pulled,
        stun_ticks: 24,
        speed_away: -13.5,
        speed_y: 2.5,
    },
    planted_echo_damage: None,
};

const REPULSOR: ProjectileSpec = ProjectileSpec {
    move_id: MoveId::RepulsorBlast,
    speed: 25.0,
    homing_deg_per_tick: 0.0,
    radius: 0.58,
    lifetime_ticks: 55,
    damage: 145,
    hitstop_ticks: 13,
    blockstun_ticks: 15,
    reaction: ProjectileReaction {
        kind: HitstunKind::HeavyKnockback,
        stun_ticks: 34,
        speed_away: 18.5,
        speed_y: 4.0,
    },
    planted_echo_damage: None,
};

const ECHO_SLAB: ProjectileSpec = ProjectileSpec {
    move_id: MoveId::EchoSlab,
    speed: 20.0,
    homing_deg_per_tick: 0.0,
    radius: 0.50,
    lifetime_ticks: 45,
    damage: 50,
    hitstop_ticks: 7,
    blockstun_ticks: 12,
    reaction: ProjectileReaction {
        kind: HitstunKind::Light,
        stun_ticks: 18,
        speed_away: 1.5,
        speed_y: 0.0,
    },
    planted_echo_damage: Some(ECHO_DAMAGE),
};

/// Returns the static data of a projectile.
#[must_use]
pub const fn projectile_spec(kind: ProjectileKind) -> &'static ProjectileSpec {
    match kind {
        ProjectileKind::GravityPull => &GRAVITY_PULL,
        ProjectileKind::Repulsor => &REPULSOR,
        ProjectileKind::EchoSlab => &ECHO_SLAB,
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
    pub damage: u16,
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

/// Delayed second-impact energy echo planted on a target by `EchoSlab`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelayedEcho {
    pub attacker: FighterSlot,
    pub ticks_left: u16,
    pub damage: u16,
}
