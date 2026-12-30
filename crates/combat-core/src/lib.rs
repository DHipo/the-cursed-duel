#![forbid(unsafe_code)]

mod ai;
mod arena;
mod camera;
mod casting;
mod combat;
#[cfg(test)]
mod composition_tests;
mod config;
mod economy;
mod effects;
mod fighters;
mod frame_meter;
mod impact;
mod input;
mod input_buffer;
mod locomotion;
mod match_flow;
mod matchup;
mod moves;
mod projectiles;
mod rituals;
mod selection;

use glam::Vec3;

pub use ai::{AiBrain, AiLevel};
pub use arena::ArenaSimulation;
pub use camera::CameraPose;
pub use casting::{BOOST_WINDOWS, BoostKeys, CAST_TICKS, CastPower, CastProgress, TickWindow};
pub use combat::{
    ActionState, ActiveHitbox, AttackContact, CombatEvent, CombatEvents, HitstunKind,
    MAX_EVENTS_PER_TICK, PerfectTiming, sphere_hits_vertical_capsule,
};
pub use config::{ArenaConfig, CameraConfig, ConfigError, FighterPhysicsConfig, SimConfig};
pub use economy::{
    BLOCK_ENERGY_GAIN, ENERGY_REGEN_INTERVAL_TICKS, PERFECT_HIT_BASE_WINDOW,
    PERFECT_HIT_CONSEQUENCES, PERFECT_HIT_DAMAGE, PERFECT_HIT_ENERGY_REFUND,
    PERFECT_HIT_HITSTOP_TICKS, PERFECT_HIT_MAX_WINDOW, PERFECT_HIT_WINDOW_STEP, VANISH_ENERGY_COST,
    WALL_SLAM_BONUS_DAMAGE, WALL_SLAM_SPEED_THRESHOLD, perfect_hit_window, timed_perfect_damage,
};
pub use effects::{
    ActiveEffect, ActiveEffects, Capability, EffectSpec, MAX_ACTIVE_EFFECTS, MOMENTUM, Modifier,
    ModifierTotals, apply_percent, same_effect,
};
pub use fighters::{
    AiProfile, COMMON_NORMALS, ComboOverride, DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS,
    FighterArchetype, FighterSpec, FighterStats, Movement, NormalMoves, PowerTier, fighter_spec,
};
pub use frame_meter::{FRAME_METER_LEN, FrameMeter, FrameStateKind, FrameTrack};
pub use impact::{
    Consequence, Impact, MAX_PLANTED_IMPACTS, PlantedImpact, PlantedImpacts, Reaction, Target,
};
pub use input::{DualInputFrame, FighterSlot, LockOnMoveInput, PlayerInputFrame};
pub use input_buffer::{
    BufferedEntry, ButtonMask, COMBO_BUFFER_WINDOW, INPUT_BUFFER_CAPACITY, InputBuffer,
    JUST_FRAME_VANISH_WINDOW, RelDir,
};
pub use locomotion::{
    FighterState, LOCK_ON_DEADZONE, LocomotionState, StepDirection, resolve_lock_on_xz,
    right_from_forward_xz,
};
pub use match_flow::{
    INTRO_TICKS, MatchPhase, MatchSimulation, ROUND_OVER_TICKS, ROUND_TICKS, ROUNDS_TO_WIN,
    RoundEnd, RoundOutcome,
};
pub use matchup::{Matchup, MatchupOutlook, matchup};
pub use moves::{
    Action, Area, CancelCondition, CancelRoute, CancelTarget, CancelTrigger, CancelWindow,
    HEAVY_FULL_CHARGE_TICKS, HEAVY_MAX_HOLD_TICKS, MoveId, MoveMotion, MoveSpec, StarterRoute,
    TechniqueRoute, TimedAction, VANISH_COOLDOWN_TICKS, VANISH_DURATION_TICKS, at, move_spec, on,
    on_dir, validate_cancel_routes, validate_move_spec, validate_starter_routes,
    validate_technique_routes,
};
pub use projectiles::{
    MAX_ACTIVE_PROJECTILES, Projectile, ProjectilePool, ProjectileShape, ProjectileSpec,
};
pub use rituals::{BLOOD_PACT, BLOOD_PACT_EFFECT, Price, RitualSpec, validate_ritual};

pub use selection::{FighterSelect, SelectControl, SelectInput};

/// Fixed simulation tick rate (60 Hz). All combat timing is expressed in integer ticks.
pub const SIMULATION_HZ: u16 = 60;

/// Fixed simulation timestep duration in seconds (`1 / 60`).
pub const DT_SECONDS: f32 = 1.0 / (SIMULATION_HZ as f32);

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
