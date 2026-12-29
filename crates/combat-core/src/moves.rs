use crate::combat::AttackContact;
use crate::fighters::{brawler, common, tactician};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::projectiles::{ProjectileKind, ProjectileSpec, projectile_spec};

/// Hold duration (ticks) required for `HeavySmash` to become fully charged (guard-break).
pub const HEAVY_FULL_CHARGE_TICKS: u16 = 16;

/// Maximum hold duration (ticks) before a charged heavy automatically fires.
pub const HEAVY_MAX_HOLD_TICKS: u16 = 28;

/// Invulnerable vanish teleport duration (ticks).
pub const VANISH_DURATION_TICKS: u16 = 10;

/// Short anti-double-tap cooldown (ticks) between vanishes (now gated primarily by energy).
pub const VANISH_COOLDOWN_TICKS: u16 = 18;

/// Exhaustive move identifier table for the mirror BT3 kit + 2 asymmetric archetype kits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveId {
    Rush1,
    Rush2,
    Rush3,
    RushFinisher,
    HeavySmash,
    LiftStrike,
    SweepKick,
    AirPursuit,
    AirRush1,
    AirRush2,
    AirSmashDown,
    // Vessel Brawler signature techniques
    EchoSlab,
    ShockwaveSlam,
    // Arcane Tactician signature techniques
    GravityPullOrb,
    RepulsorBlast,
}

impl MoveId {
    /// Every defined move, for exhaustive invariant checks.
    pub const ALL: [Self; 15] = [
        Self::Rush1,
        Self::Rush2,
        Self::Rush3,
        Self::RushFinisher,
        Self::HeavySmash,
        Self::LiftStrike,
        Self::SweepKick,
        Self::AirPursuit,
        Self::AirRush1,
        Self::AirRush2,
        Self::AirSmashDown,
        Self::EchoSlab,
        Self::ShockwaveSlam,
        Self::GravityPullOrb,
        Self::RepulsorBlast,
    ];

    /// Returns a compact human-readable label for telemetry HUD rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        move_spec(self).label
    }

    /// Only physical strikes can become a timed Critical Flash; energy techniques cannot.
    #[must_use]
    pub const fn can_critical_flash(self) -> bool {
        move_spec(self).can_critical_flash()
    }
}

/// Core-driven displacement applied while executing a move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveMotion {
    Stationary,
    StartupStep { speed: f32, stop_distance: f32 },
    Pursuit3D { speed: f32, stop_distance: f32 },
}

/// Whether a melee strike shatters an active front guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuardBreak {
    Never,
    WhenCharged,
    Always,
}

/// Reaction profile applied to the defender upon an unblocked hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HitReaction {
    LightFlinch {
        stun_ticks: u16,
        pushback_speed: f32,
    },
    HeavyKnockback {
        stun_ticks: u16,
        speed_xz: f32,
        speed_y: f32,
    },
    Launch {
        stun_ticks: u16,
        speed_xz: f32,
        speed_y: f32,
    },
    AirJuggle {
        stun_ticks: u16,
        speed_xz: f32,
        speed_y: f32,
    },
    SweepKnockdown {
        knockdown_ticks: u16,
    },
    MeteorSlam {
        stun_ticks: u16,
        speed_xz: f32,
        speed_y: f32,
    },
}

/// Hitbox geometry and impact payload exclusive to melee/radial strikes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleeStrike {
    pub hitbox_forward: f32,
    pub hitbox_height: f32,
    pub hitbox_radius: f32,
    pub base_damage: u16,
    pub charged_damage: u16,
    pub hitstop_ticks: u16,
    pub charged_hitstop_ticks: u16,
    pub blockstun_ticks: u16,
    pub energy_gain_on_hit: u16,
    pub can_critical_flash: bool,
    pub guard_break: GuardBreak,
    pub reaction: HitReaction,
}

/// Exhaustive move payload (non-melee moves cannot carry dead hitbox/damage fields).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MovePayload {
    Melee(MeleeStrike),
    Projectile(ProjectileKind),
    Movement,
}

/// Required contact state for a cancel route to be legally taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelCondition {
    Always,
    OnHitOrBlock,
    OnHit,
}

impl CancelCondition {
    #[must_use]
    pub const fn is_met(self, contact: AttackContact) -> bool {
        match self {
            Self::Always => true,
            Self::OnHitOrBlock => !matches!(contact, AttackContact::Whiffed),
            Self::OnHit => matches!(contact, AttackContact::HitConfirmed),
        }
    }
}

/// Tick range and contact condition during which a move may cancel into a fighter's techniques.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CancelWindow {
    pub start_tick: u16,
    pub end_tick: u16,
    pub condition: CancelCondition,
}

impl CancelWindow {
    #[must_use]
    pub const fn is_open(self, tick: u16, contact: AttackContact) -> bool {
        tick >= self.start_tick && tick <= self.end_tick && self.condition.is_met(contact)
    }
}

/// Grounded technique input binding on a fighter's kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TechniqueRoute {
    pub direction: Option<RelDir>,
    pub button: ButtonMask,
    pub move_id: MoveId,
}

/// Input matcher for starter and cancel routes, ordered by specificity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelTrigger {
    /// Specific relative direction + button pressed (specificity: 1).
    DirButton(RelDir, ButtonMask),
    /// Any direction + button pressed (specificity: 0).
    AnyButton(ButtonMask),
}

impl CancelTrigger {
    #[must_use]
    pub const fn specificity(self) -> u8 {
        match self {
            Self::DirButton(_, _) => 1,
            Self::AnyButton(_) => 0,
        }
    }

    #[must_use]
    pub const fn button(self) -> ButtonMask {
        match self {
            Self::DirButton(_, btn) | Self::AnyButton(btn) => btn,
        }
    }
}

/// Action initiated when a starter or cancel route fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelTarget {
    /// Starts `MoveId` immediately at tick 1.
    Move(MoveId),
    /// Enters `ChargingHeavy` while `Heavy` is held, or starts `MoveId` immediately on tap.
    ChargeableMove(MoveId),
}

/// Command route evaluated from neutral ground or airborne locomotion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarterRoute {
    pub trigger: CancelTrigger,
    pub target: CancelTarget,
}

/// Directed edge in the static move cancel DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CancelRoute {
    pub start_tick: u16,
    pub end_tick: u16,
    pub trigger: CancelTrigger,
    pub condition: CancelCondition,
    pub target: CancelTarget,
}

impl CancelRoute {
    /// Whether the route can be taken on this move tick with the contact made so far.
    #[must_use]
    pub const fn is_open(&self, tick: u16, contact: AttackContact) -> bool {
        tick >= self.start_tick && tick <= self.end_tick && self.condition.is_met(contact)
    }
}

/// Validates a fighter's grounded technique table: unique triggers, directional routes before
/// plain ones of the same button, valid energy costs for `max_energy`, and matching projectile credits.
pub fn validate_technique_routes(
    routes: &[TechniqueRoute],
    max_energy: u16,
) -> Result<(), &'static str> {
    validate_technique_routes_with(routes, max_energy, move_spec, projectile_spec)
}

fn validate_technique_routes_with(
    routes: &[TechniqueRoute],
    max_energy: u16,
    lookup_move: fn(MoveId) -> &'static MoveSpec,
    lookup_projectile: fn(ProjectileKind) -> &'static ProjectileSpec,
) -> Result<(), &'static str> {
    for (i, a) in routes.iter().enumerate() {
        let spec = lookup_move(a.move_id);
        if spec.energy_cost < 1 || spec.energy_cost > max_energy {
            return Err("technique energy cost out of range");
        }
        if let Some(kind) = spec.spawns_projectile()
            && lookup_projectile(kind).move_id != a.move_id
        {
            return Err("thrown projectile does not report its technique");
        }
        for b in &routes[i + 1..] {
            if a.button != b.button {
                continue;
            }
            if a.direction.is_none() && b.direction.is_some() {
                return Err("plain technique route precedes directional route of the same button");
            }
            if a.direction == b.direction {
                return Err("duplicate technique trigger");
            }
        }
    }
    Ok(())
}

/// Validates that starter routes are ordered without shadowing or duplicate triggers.
pub fn validate_starter_routes(routes: &[StarterRoute]) -> Result<(), &'static str> {
    for (i, a) in routes.iter().enumerate() {
        for b in &routes[i + 1..] {
            if a.trigger.button() != b.trigger.button() {
                continue;
            }
            if a.trigger.specificity() < b.trigger.specificity() {
                return Err("lower-specificity starter route precedes higher-specificity route");
            }
            if a.trigger == b.trigger {
                return Err("duplicate starter trigger");
            }
        }
    }
    Ok(())
}

/// Validates cancel route windows and prevents shadowing or duplicate overlapping triggers.
pub fn validate_cancel_routes(
    total_ticks: u16,
    routes: &[CancelRoute],
) -> Result<(), &'static str> {
    for (i, a) in routes.iter().enumerate() {
        if a.start_tick < 1 || a.start_tick > a.end_tick || a.end_tick > total_ticks {
            return Err("cancel route window out of bounds");
        }
        for b in &routes[i + 1..] {
            if a.trigger.button() != b.trigger.button() {
                continue;
            }
            let overlaps = a.start_tick.max(b.start_tick) <= a.end_tick.min(b.end_tick);
            if !overlaps {
                continue;
            }
            if a.trigger.specificity() < b.trigger.specificity() {
                return Err("lower-specificity cancel route precedes higher-specificity route");
            }
            if a.trigger == b.trigger {
                return Err("duplicate cancel trigger on overlapping ticks");
            }
        }
    }
    Ok(())
}

/// Immutable frame data, motion, payload, and default cancel routes for one move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSpec {
    pub label: &'static str,
    pub startup_ticks: u16,
    pub active_ticks: u16,
    pub recovery_ticks: u16,
    /// Bounded micro-homing active ONLY during `1..=startup_ticks`.
    pub startup_homing_deg_per_tick: f32,
    pub airborne_move: bool,
    pub super_armor_startup: bool,
    pub energy_cost: u16,
    pub motion: MoveMotion,
    pub payload: MovePayload,
    pub cancel_routes: &'static [CancelRoute],
    pub technique_window: Option<CancelWindow>,
}

impl MoveSpec {
    #[must_use]
    pub const fn total_ticks(&self) -> u16 {
        self.startup_ticks
            .saturating_add(self.active_ticks)
            .saturating_add(self.recovery_ticks)
    }

    #[must_use]
    pub const fn is_startup(&self, tick: u16) -> bool {
        tick >= 1 && tick <= self.startup_ticks
    }

    #[must_use]
    pub const fn is_active(&self, tick: u16) -> bool {
        self.active_ticks > 0
            && tick > self.startup_ticks
            && tick <= self.startup_ticks.saturating_add(self.active_ticks)
    }

    #[must_use]
    pub const fn is_recovery(&self, tick: u16) -> bool {
        self.recovery_ticks > 0
            && tick > self.startup_ticks.saturating_add(self.active_ticks)
            && tick <= self.total_ticks()
    }

    #[must_use]
    pub const fn melee(&self) -> Option<&MeleeStrike> {
        match &self.payload {
            MovePayload::Melee(strike) => Some(strike),
            MovePayload::Projectile(_) | MovePayload::Movement => None,
        }
    }

    #[must_use]
    pub const fn spawns_projectile(&self) -> Option<ProjectileKind> {
        match self.payload {
            MovePayload::Projectile(kind) => Some(kind),
            MovePayload::Melee(_) | MovePayload::Movement => None,
        }
    }

    #[must_use]
    pub const fn can_critical_flash(&self) -> bool {
        match &self.payload {
            MovePayload::Melee(strike) => strike.can_critical_flash,
            MovePayload::Projectile(_) | MovePayload::Movement => false,
        }
    }
}

/// Exhaustive compile-time lookup of static frame data for any [`MoveId`].
#[must_use]
pub const fn move_spec(id: MoveId) -> &'static MoveSpec {
    match id {
        MoveId::Rush1 => &common::RUSH1_SPEC,
        MoveId::Rush2 => &common::RUSH2_SPEC,
        MoveId::Rush3 => &common::RUSH3_SPEC,
        MoveId::RushFinisher => &common::RUSH_FINISHER_SPEC,
        MoveId::HeavySmash => &common::HEAVY_SMASH_SPEC,
        MoveId::LiftStrike => &common::LIFT_STRIKE_SPEC,
        MoveId::SweepKick => &common::SWEEP_KICK_SPEC,
        MoveId::AirPursuit => &common::AIR_PURSUIT_SPEC,
        MoveId::AirRush1 => &common::AIR_RUSH1_SPEC,
        MoveId::AirRush2 => &common::AIR_RUSH2_SPEC,
        MoveId::AirSmashDown => &common::AIR_SMASH_DOWN_SPEC,
        MoveId::EchoSlab => &brawler::ECHO_SLAB_SPEC,
        MoveId::ShockwaveSlam => &brawler::SHOCKWAVE_SLAM_SPEC,
        MoveId::GravityPullOrb => &tactician::GRAVITY_PULL_ORB_SPEC,
        MoveId::RepulsorBlast => &tactician::REPULSOR_BLAST_SPEC,
    }
}

#[cfg(test)]
mod tests;
