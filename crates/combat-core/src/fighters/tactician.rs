use super::common::{DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS};
use super::{AiProfile, FighterSpec, FighterStats, PowerTier};
use crate::casting::{BoostKeys, TickWindow};
use crate::combat::HitstunKind;
use crate::input_buffer::ButtonMask;
use crate::moves::{MoveId, MoveMotion, MovePayload, MoveSpec, TechniqueRoute};
use crate::projectiles::{ProjectileKind, ProjectileReaction, ProjectileSpec};

const TECHNIQUES: [TechniqueRoute; 2] = [
    TechniqueRoute {
        direction: None,
        button: ButtonMask::HEAVY,
        move_id: MoveId::RepulsorBlast,
    },
    TechniqueRoute {
        direction: None,
        button: ButtonMask::LIGHT,
        move_id: MoveId::GravityPullOrb,
    },
];

pub(super) const SPEC: FighterSpec = FighterSpec {
    label: "Arcane Tactician",
    stats: FighterStats {
        power: PowerTier::Standard,
        max_hp: 1000,
        damage_percent: 100,
        speed_percent: 100,
        max_energy: 1000,
        starting_energy: 300,
        energy_regen: 4,
    },
    homing_dash_speed_scale: 1.00,
    sidestep_speed_scale: 1.12,
    critical_flash_charge: TickWindow { start: 21, end: 22 },
    boost_sequence: [BoostKeys::NEAR_A, BoostKeys::FAR_A],
    ground_techniques: &TECHNIQUES,
    ground_starters: &DEFAULT_GROUND_STARTERS,
    air_starters: &DEFAULT_AIR_STARTERS,
    combo_overrides: &[],
    ai_profile: AiProfile {
        preferred_distance: 7.0,
        aggression: 70,
        technique: 92,
        retreat: 62,
        risk: 25,
    },
};

pub(crate) static GRAVITY_PULL_ORB_SPEC: MoveSpec = MoveSpec {
    label: "GravityPull",
    startup_ticks: 9,
    active_ticks: 2,
    recovery_ticks: 14,
    startup_homing_deg_per_tick: 16.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 220,
    motion: MoveMotion::Stationary,
    payload: MovePayload::Projectile(ProjectileKind::GravityPull),
    cancel_routes: &[],
    technique_window: None,
};

pub(crate) static REPULSOR_BLAST_SPEC: MoveSpec = MoveSpec {
    label: "RepulsorBlast",
    startup_ticks: 11,
    active_ticks: 2,
    recovery_ticks: 16,
    startup_homing_deg_per_tick: 14.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 280,
    motion: MoveMotion::Stationary,
    payload: MovePayload::Projectile(ProjectileKind::Repulsor),
    cancel_routes: &[],
    technique_window: None,
};

pub(crate) const GRAVITY_PULL_PROJECTILE: ProjectileSpec = ProjectileSpec {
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

pub(crate) const REPULSOR_PROJECTILE: ProjectileSpec = ProjectileSpec {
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
