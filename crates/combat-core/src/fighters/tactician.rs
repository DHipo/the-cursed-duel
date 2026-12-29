use super::common::COMMON_NORMALS;
use super::{AiProfile, FighterSpec, FighterStats, Movement, PowerTier};
use crate::casting::{BoostKeys, TickWindow};
use crate::combat::HitstunKind;
use crate::impact::{Impact, Reaction};
use crate::input_buffer::ButtonMask;
use crate::moves::{Action, MoveId, MoveSpec, at, on};
use crate::projectiles::{ProjectileShape, ProjectileSpec};

// Fighter card

pub const SPEC: FighterSpec = FighterSpec {
    label: "Arcane Tactician",
    stats: FighterStats {
        power: PowerTier::Standard,
        ..FighterStats::DEFAULT
    },
    movement: Movement {
        sidestep_percent: 112,
        ..Movement::DEFAULT
    },
    perfect_hit_charge: TickWindow { start: 21, end: 22 },
    boost_sequence: [BoostKeys::NEAR_A, BoostKeys::FAR_A],
    normals: &COMMON_NORMALS,
    techniques: &[
        on(ButtonMask::HEAVY, MoveId::RepulsorBlast),
        on(ButtonMask::LIGHT, MoveId::GravityPullOrb),
    ],
    ai: AiProfile {
        preferred_distance: 7.0,
        aggression: 70,
        technique: 92,
        retreat: 62,
        risk: 25,
    },
};

// Techniques

pub(crate) static REPULSOR_BLAST_SPEC: MoveSpec = MoveSpec {
    label: "RepulsorBlast",
    startup: 11,
    active: 2,
    recovery: 16,
    energy_cost: 280,
    turn_per_tick: 14.0,
    actions: &[at(12, Action::Shoot(&REPULSOR_PROJECTILE))],
    ..MoveSpec::DEFAULT
};

pub(crate) static GRAVITY_PULL_ORB_SPEC: MoveSpec = MoveSpec {
    label: "GravityPull",
    startup: 9,
    active: 2,
    recovery: 14,
    energy_cost: 220,
    turn_per_tick: 16.0,
    actions: &[at(10, Action::Shoot(&GRAVITY_PULL_PROJECTILE))],
    ..MoveSpec::DEFAULT
};

// Pieces

pub(crate) static REPULSOR_PROJECTILE: ProjectileSpec = ProjectileSpec {
    shape: ProjectileShape::Orb,
    speed: 25.0,
    homing_deg_per_tick: 0.0,
    radius: 0.58,
    lifetime_ticks: 55,
    on_hit: &REPULSOR_IMPACT,
};

const REPULSOR_IMPACT: Impact = Impact {
    damage: 145,
    hitstop: 13,
    blockstun: 15,
    reaction: Reaction::Stun {
        kind: HitstunKind::HeavyKnockback,
        ticks: 34,
        push: 18.5,
        lift: 4.0,
    },
    ..Impact::DEFAULT
};

pub(crate) static GRAVITY_PULL_PROJECTILE: ProjectileSpec = ProjectileSpec {
    shape: ProjectileShape::Orb,
    speed: 15.5,
    homing_deg_per_tick: 2.5,
    radius: 0.62,
    lifetime_ticks: 72,
    on_hit: &GRAVITY_PULL_IMPACT,
};

const GRAVITY_PULL_IMPACT: Impact = Impact {
    damage: 75,
    hitstop: 8,
    blockstun: 11,
    reaction: Reaction::Stun {
        kind: HitstunKind::Pulled,
        ticks: 24,
        push: -13.5,
        lift: 2.5,
    },
    ..Impact::DEFAULT
};
