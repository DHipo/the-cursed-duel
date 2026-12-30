use super::common::{COMMON_NORMALS, step};
use super::{AiProfile, FighterSpec, FighterStats, Movement, PowerTier};
use crate::casting::{BoostKeys, TickWindow};
use crate::combat::HitstunKind;
use crate::impact::{Consequence, Impact, Reaction};
use crate::input_buffer::ButtonMask;
use crate::moves::{Action, Area, MoveId, MoveSpec, at, on};
use crate::projectiles::{ProjectileShape, ProjectileSpec};

// Fighter card

pub const SPEC: FighterSpec = FighterSpec {
    label: "Brawler",
    stats: FighterStats {
        power: PowerTier::Standard,
        ..FighterStats::DEFAULT
    },
    movement: Movement {
        dash_percent: 110,
        ..Movement::DEFAULT
    },
    perfect_hit_charge: TickWindow { start: 20, end: 22 },
    boost_sequence: [BoostKeys::NEAR_B, BoostKeys::FAR_B],
    normals: &COMMON_NORMALS,
    techniques: &[
        on(ButtonMask::HEAVY, MoveId::ShockwaveSlam),
        on(ButtonMask::LIGHT, MoveId::EchoSlab),
    ],
    ai: AiProfile {
        preferred_distance: 1.8,
        aggression: 85,
        technique: 18,
        retreat: 10,
        risk: 70,
    },
};

// Techniques

pub(crate) static SHOCKWAVE_SLAM_SPEC: MoveSpec = MoveSpec {
    label: "ShockwaveSlam",
    startup: 12,
    active: 5,
    recovery: 18,
    energy_cost: 280,
    turn_per_tick: 10.0,
    armored: true,
    motion: step(3.0),
    actions: &[at(
        13,
        Action::Strike(
            Area {
                forward: 0.0,
                height: 0.90,
                radius: 2.60,
            },
            &SHOCKWAVE_SLAM_IMPACT,
        ),
    )],
    ..MoveSpec::DEFAULT
};

pub(crate) static ECHO_SLAB_SPEC: MoveSpec = MoveSpec {
    label: "EchoSlab",
    startup: 7,
    active: 2,
    recovery: 13,
    energy_cost: 200,
    turn_per_tick: 16.0,
    actions: &[at(8, Action::Shoot(&ECHO_SLAB_PROJECTILE))],
    ..MoveSpec::DEFAULT
};

// Pieces

const SHOCKWAVE_SLAM_IMPACT: Impact = Impact {
    damage: 135,
    hitstop: 13,
    blockstun: 16,
    reaction: Reaction::Stun {
        kind: HitstunKind::Launched,
        ticks: 38,
        push: 5.5,
        lift: 9.5,
    },
    ..Impact::DEFAULT
};

pub(crate) static ECHO_SLAB_PROJECTILE: ProjectileSpec = ProjectileSpec {
    shape: ProjectileShape::Slab,
    speed: 20.0,
    homing_deg_per_tick: 0.0,
    radius: 0.50,
    lifetime_ticks: 45,
    on_hit: &ECHO_SLAB_IMPACT,
};

const ECHO_SLAB_IMPACT: Impact = Impact {
    damage: 50,
    hitstop: 7,
    blockstun: 12,
    reaction: Reaction::Stun {
        kind: HitstunKind::Light,
        ticks: 18,
        push: 1.5,
        lift: 0.0,
    },
    then: &[Consequence::Plant {
        after: 12,
        impact: &ECHO_DETONATION,
    }],
    ..Impact::DEFAULT
};

pub(crate) static ECHO_DETONATION: Impact = Impact {
    damage: 60,
    block_damage: 12,
    hitstop: 6,
    blockstun: 12,
    reaction: Reaction::Stun {
        kind: HitstunKind::Light,
        ticks: 20,
        push: 0.0,
        lift: 2.5,
    },
    ..Impact::DEFAULT
};
