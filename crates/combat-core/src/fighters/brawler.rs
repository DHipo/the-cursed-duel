use super::common::{DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS, DEFAULT_STEP_STOP_DISTANCE};
use super::{AiProfile, FighterSpec, FighterStats, PowerTier};
use crate::casting::{BoostKeys, TickWindow};
use crate::combat::HitstunKind;
use crate::input_buffer::ButtonMask;
use crate::moves::{
    GuardBreak, HitReaction, MeleeStrike, MoveId, MoveMotion, MovePayload, MoveSpec, TechniqueRoute,
};
use crate::projectiles::{ECHO_DAMAGE, ProjectileKind, ProjectileReaction, ProjectileSpec};

const TECHNIQUES: [TechniqueRoute; 2] = [
    TechniqueRoute {
        direction: None,
        button: ButtonMask::HEAVY,
        move_id: MoveId::ShockwaveSlam,
    },
    TechniqueRoute {
        direction: None,
        button: ButtonMask::LIGHT,
        move_id: MoveId::EchoSlab,
    },
];

pub(super) const SPEC: FighterSpec = FighterSpec {
    label: "Vessel Brawler",
    stats: FighterStats {
        power: PowerTier::Standard,
        max_hp: 1000,
        damage_percent: 100,
        speed_percent: 100,
        max_energy: 1000,
        starting_energy: 300,
        energy_regen: 4,
    },
    homing_dash_speed_scale: 1.10,
    sidestep_speed_scale: 1.00,
    critical_flash_charge: TickWindow { start: 20, end: 22 },
    boost_sequence: [BoostKeys::NEAR_B, BoostKeys::FAR_B],
    ground_techniques: &TECHNIQUES,
    ground_starters: &DEFAULT_GROUND_STARTERS,
    air_starters: &DEFAULT_AIR_STARTERS,
    combo_overrides: &[],
    ai_profile: AiProfile {
        preferred_distance: 1.8,
        aggression: 85,
        technique: 18,
        retreat: 10,
        risk: 70,
    },
};

pub(crate) static ECHO_SLAB_SPEC: MoveSpec = MoveSpec {
    label: "EchoSlab",
    startup_ticks: 7,
    active_ticks: 2,
    recovery_ticks: 13,
    startup_homing_deg_per_tick: 16.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 200,
    motion: MoveMotion::Stationary,
    payload: MovePayload::Projectile(ProjectileKind::EchoSlab),
    cancel_routes: &[],
    technique_window: None,
};

pub(crate) static SHOCKWAVE_SLAM_SPEC: MoveSpec = MoveSpec {
    label: "ShockwaveSlam",
    startup_ticks: 12,
    active_ticks: 5,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 10.0,
    airborne_move: false,
    super_armor_startup: true,
    energy_cost: 280,
    motion: MoveMotion::StartupStep {
        speed: 3.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 0.0,
        hitbox_height: 0.90,
        hitbox_radius: 2.60,
        base_damage: 135,
        charged_damage: 135,
        hitstop_ticks: 13,
        charged_hitstop_ticks: 13,
        blockstun_ticks: 16,
        energy_gain_on_hit: 0,
        can_critical_flash: false,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::Launch {
            stun_ticks: 38,
            speed_xz: 5.5,
            speed_y: 9.5,
        },
    }),
    cancel_routes: &[],
    technique_window: None,
};

pub(crate) const ECHO_SLAB_PROJECTILE: ProjectileSpec = ProjectileSpec {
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
