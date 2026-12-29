#![forbid(unsafe_code)]

mod ai;
mod arena;
mod camera;
mod casting;
mod combat;
mod config;
mod economy;
mod effects;
mod fighters;
mod frame_meter;
mod input;
mod input_buffer;
mod locomotion;
mod match_flow;
mod matchup;
mod moves;
mod projectiles;
mod selection;

use glam::Vec3;

pub use ai::{AiBrain, AiLevel};
pub use arena::ArenaSimulation;
pub use camera::CameraPose;
pub use casting::{BOOST_WINDOWS, BoostKeys, CAST_TICKS, CastPower, CastProgress, TickWindow};
pub use combat::{
    ActionState, ActiveHitbox, AttackContact, CombatEvent, CombatEvents, FlashTiming, HitstunKind,
    MAX_EVENTS_PER_TICK, sphere_hits_vertical_capsule,
};
pub use config::{ArenaConfig, CameraConfig, ConfigError, FighterPhysicsConfig, SimConfig};
pub use economy::{
    BLOCK_ENERGY_GAIN, CRITICAL_FLASH_BASE_WINDOW, CRITICAL_FLASH_DAMAGE,
    CRITICAL_FLASH_ENERGY_REFUND, CRITICAL_FLASH_HITSTOP_TICKS, CRITICAL_FLASH_MAX_WINDOW,
    CRITICAL_FLASH_WINDOW_STEP, ENERGY_REGEN_INTERVAL_TICKS, VANISH_ENERGY_COST,
    WALL_SLAM_BONUS_DAMAGE, WALL_SLAM_SPEED_THRESHOLD, critical_flash_window, timed_flash_damage,
};
pub use effects::{
    ActiveEffect, ActiveEffects, Capability, EffectId, EffectSpec, MAX_ACTIVE_EFFECTS, Modifier,
    ModifierTotals, apply_percent, effect_spec,
};
pub use fighters::{
    AiProfile, ComboOverride, DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS, FighterArchetype,
    FighterSpec, FighterStats, PowerTier, fighter_spec,
};
pub use frame_meter::{FRAME_METER_LEN, FrameMeter, FrameStateKind, FrameTrack};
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
    CancelCondition, CancelRoute, CancelTarget, CancelTrigger, CancelWindow, GuardBreak,
    HEAVY_FULL_CHARGE_TICKS, HEAVY_MAX_HOLD_TICKS, HitReaction, MeleeStrike, MoveId, MoveMotion,
    MovePayload, MoveSpec, StarterRoute, TechniqueRoute, VANISH_COOLDOWN_TICKS,
    VANISH_DURATION_TICKS, move_spec, validate_cancel_routes, validate_starter_routes,
    validate_technique_routes,
};
pub use projectiles::{
    DelayedEcho, ECHO_BLOCKSTUN_TICKS, ECHO_CHIP_DAMAGE, ECHO_DAMAGE, ECHO_DETONATION_DELAY_TICKS,
    MAX_ACTIVE_PROJECTILES, Projectile, ProjectileKind, ProjectilePool, ProjectileReaction,
    ProjectileSpec, projectile_spec,
};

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
