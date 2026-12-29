use crate::archetype::TechniqueSlot;
use crate::combat::AttackContact;
use crate::input_buffer::{ButtonMask, RelDir};
use crate::projectiles::ProjectileKind;

/// Hold duration (ticks) required for `HeavySmash` to become fully charged (guard-break).
pub const HEAVY_FULL_CHARGE_TICKS: u16 = 16;

/// Maximum hold duration (ticks) before a charged heavy automatically fires.
pub const HEAVY_MAX_HOLD_TICKS: u16 = 28;

/// Invulnerable vanish teleport duration (ticks).
pub const VANISH_DURATION_TICKS: u16 = 10;

/// Short anti-double-tap cooldown (ticks) between vanishes (now gated primarily by energy).
pub const VANISH_COOLDOWN_TICKS: u16 = 18;

/// Starting and maximum health points for fighters.
pub const DEFAULT_MAX_HP: u16 = 1000;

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

/// Input matcher for starter and cancel routes, ordered by specificity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancelTrigger {
    /// `technique_down` held + button pressed (highest specificity: 2).
    Technique(ButtonMask),
    /// Specific relative direction + button pressed (specificity: 1).
    DirButton(RelDir, ButtonMask),
    /// Any direction + button pressed (specificity: 0).
    AnyButton(ButtonMask),
}

impl CancelTrigger {
    #[must_use]
    pub const fn specificity(self) -> u8 {
        match self {
            Self::Technique(_) => 2,
            Self::DirButton(_, _) => 1,
            Self::AnyButton(_) => 0,
        }
    }

    #[must_use]
    pub const fn button(self) -> ButtonMask {
        match self {
            Self::Technique(btn) | Self::DirButton(_, btn) | Self::AnyButton(btn) => btn,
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
    /// Pays energy for `TechniqueSlot` and enters mobile `Casting` (boostable).
    CastTechnique(TechniqueSlot),
    /// Pays energy for `TechniqueSlot` and fires immediately at `Base` power (combo cancel).
    InstantTechnique(TechniqueSlot),
}

impl CancelTarget {
    #[must_use]
    pub const fn is_technique(self) -> bool {
        matches!(self, Self::CastTechnique(_) | Self::InstantTechnique(_))
    }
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
        tick >= self.start_tick
            && tick <= self.end_tick
            && match self.condition {
                CancelCondition::Always => true,
                CancelCondition::OnHitOrBlock => !matches!(contact, AttackContact::Whiffed),
                CancelCondition::OnHit => matches!(contact, AttackContact::HitConfirmed),
            }
    }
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
    pub motion: MoveMotion,
    pub payload: MovePayload,
    pub cancel_routes: &'static [CancelRoute],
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

const DEFAULT_STEP_STOP_DISTANCE: f32 = 1.05;

const RUSH1_CANCELS: [CancelRoute; 6] = [
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::Technique(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::InstantTechnique(TechniqueSlot::Secondary),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::Technique(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::InstantTechnique(TechniqueSlot::Primary),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::SweepKick),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::Rush2),
    },
];

const RUSH2_CANCELS: [CancelRoute; 6] = [
    CancelRoute {
        start_tick: 7,
        end_tick: 18,
        trigger: CancelTrigger::Technique(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::InstantTechnique(TechniqueSlot::Secondary),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 18,
        trigger: CancelTrigger::Technique(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::InstantTechnique(TechniqueSlot::Primary),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::SweepKick),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::Rush3),
    },
];

const RUSH3_CANCELS: [CancelRoute; 6] = [
    CancelRoute {
        start_tick: 8,
        end_tick: 22,
        trigger: CancelTrigger::Technique(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::InstantTechnique(TechniqueSlot::Secondary),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 22,
        trigger: CancelTrigger::Technique(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::InstantTechnique(TechniqueSlot::Primary),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::SweepKick),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHit,
        target: CancelTarget::Move(MoveId::RushFinisher),
    },
];

const LIFT_STRIKE_CANCELS: [CancelRoute; 1] = [CancelRoute {
    start_tick: 10,
    end_tick: 26,
    trigger: CancelTrigger::AnyButton(ButtonMask::DASH),
    condition: CancelCondition::OnHit,
    target: CancelTarget::Move(MoveId::AirPursuit),
}];

const AIR_PURSUIT_CANCELS: [CancelRoute; 2] = [
    CancelRoute {
        start_tick: 7,
        end_tick: 14,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::Always,
        target: CancelTarget::Move(MoveId::AirSmashDown),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 14,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::Always,
        target: CancelTarget::Move(MoveId::AirRush1),
    },
];

const AIR_RUSH1_CANCELS: [CancelRoute; 2] = [
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::AirSmashDown),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::AirRush2),
    },
];

const AIR_RUSH2_CANCELS: [CancelRoute; 1] = [CancelRoute {
    start_tick: 7,
    end_tick: 16,
    trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
    condition: CancelCondition::OnHitOrBlock,
    target: CancelTarget::Move(MoveId::AirSmashDown),
}];

static RUSH1_SPEC: MoveSpec = MoveSpec {
    label: "Rush1",
    startup_ticks: 5,
    active_ticks: 3,
    recovery_ticks: 10,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 5.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 0.95,
        hitbox_height: 1.05,
        hitbox_radius: 0.52,
        base_damage: 45,
        charged_damage: 45,
        hitstop_ticks: 5,
        charged_hitstop_ticks: 5,
        blockstun_ticks: 11,
        energy_gain_on_hit: 35,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::LightFlinch {
            stun_ticks: 16,
            pushback_speed: 3.0,
        },
    }),
    cancel_routes: &RUSH1_CANCELS,
};

static RUSH2_SPEC: MoveSpec = MoveSpec {
    label: "Rush2",
    startup_ticks: 6,
    active_ticks: 3,
    recovery_ticks: 12,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 5.5,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.00,
        hitbox_height: 1.05,
        hitbox_radius: 0.54,
        base_damage: 55,
        charged_damage: 55,
        hitstop_ticks: 6,
        charged_hitstop_ticks: 6,
        blockstun_ticks: 12,
        energy_gain_on_hit: 40,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::LightFlinch {
            stun_ticks: 18,
            pushback_speed: 3.2,
        },
    }),
    cancel_routes: &RUSH2_CANCELS,
};

static RUSH3_SPEC: MoveSpec = MoveSpec {
    label: "Rush3",
    startup_ticks: 7,
    active_ticks: 4,
    recovery_ticks: 14,
    startup_homing_deg_per_tick: 10.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 6.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.05,
        hitbox_height: 1.10,
        hitbox_radius: 0.58,
        base_damage: 70,
        charged_damage: 70,
        hitstop_ticks: 7,
        charged_hitstop_ticks: 7,
        blockstun_ticks: 13,
        energy_gain_on_hit: 45,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::LightFlinch {
            stun_ticks: 21,
            pushback_speed: 3.8,
        },
    }),
    cancel_routes: &RUSH3_CANCELS,
};

static RUSH_FINISHER_SPEC: MoveSpec = MoveSpec {
    label: "RushFinisher",
    startup_ticks: 8,
    active_ticks: 4,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 9.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 7.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.10,
        hitbox_height: 1.10,
        hitbox_radius: 0.62,
        base_damage: 110,
        charged_damage: 110,
        hitstop_ticks: 11,
        charged_hitstop_ticks: 11,
        blockstun_ticks: 14,
        energy_gain_on_hit: 55,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::HeavyKnockback {
            stun_ticks: 28,
            speed_xz: 13.5,
            speed_y: 3.2,
        },
    }),
    cancel_routes: &[],
};

static HEAVY_SMASH_SPEC: MoveSpec = MoveSpec {
    label: "HeavySmash",
    startup_ticks: 10,
    active_ticks: 4,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 8.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 7.5,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.10,
        hitbox_height: 1.05,
        hitbox_radius: 0.65,
        base_damage: 120,
        charged_damage: 175,
        hitstop_ticks: 10,
        charged_hitstop_ticks: 15,
        blockstun_ticks: 15,
        energy_gain_on_hit: 55,
        can_critical_flash: true,
        guard_break: GuardBreak::WhenCharged,
        reaction: HitReaction::HeavyKnockback {
            stun_ticks: 32,
            speed_xz: 15.0,
            speed_y: 3.8,
        },
    }),
    cancel_routes: &[],
};

static LIFT_STRIKE_SPEC: MoveSpec = MoveSpec {
    label: "LiftStrike",
    startup_ticks: 9,
    active_ticks: 4,
    recovery_ticks: 17,
    startup_homing_deg_per_tick: 9.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 6.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.00,
        hitbox_height: 1.10,
        hitbox_radius: 0.60,
        base_damage: 95,
        charged_damage: 95,
        hitstop_ticks: 11,
        charged_hitstop_ticks: 11,
        blockstun_ticks: 10,
        energy_gain_on_hit: 45,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::Launch {
            stun_ticks: 44,
            speed_xz: 2.0,
            speed_y: 12.0,
        },
    }),
    cancel_routes: &LIFT_STRIKE_CANCELS,
};

static SWEEP_KICK_SPEC: MoveSpec = MoveSpec {
    label: "SweepKick",
    startup_ticks: 10,
    active_ticks: 4,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 8.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 5.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.05,
        hitbox_height: 0.45,
        hitbox_radius: 0.60,
        base_damage: 90,
        charged_damage: 90,
        hitstop_ticks: 9,
        charged_hitstop_ticks: 9,
        blockstun_ticks: 11,
        energy_gain_on_hit: 45,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::SweepKnockdown {
            knockdown_ticks: 26,
        },
    }),
    cancel_routes: &[],
};

static AIR_PURSUIT_SPEC: MoveSpec = MoveSpec {
    label: "AirPursuit",
    startup_ticks: 14,
    active_ticks: 0,
    recovery_ticks: 0,
    startup_homing_deg_per_tick: 25.0,
    airborne_move: true,
    super_armor_startup: false,
    motion: MoveMotion::Pursuit3D {
        speed: 22.0,
        stop_distance: 1.25,
    },
    payload: MovePayload::Movement,
    cancel_routes: &AIR_PURSUIT_CANCELS,
};

static AIR_RUSH1_SPEC: MoveSpec = MoveSpec {
    label: "AirRush1",
    startup_ticks: 5,
    active_ticks: 3,
    recovery_ticks: 10,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: true,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 4.5,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 0.95,
        hitbox_height: 1.00,
        hitbox_radius: 0.56,
        base_damage: 50,
        charged_damage: 50,
        hitstop_ticks: 5,
        charged_hitstop_ticks: 5,
        blockstun_ticks: 10,
        energy_gain_on_hit: 35,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::AirJuggle {
            stun_ticks: 24,
            speed_xz: 1.6,
            speed_y: 4.5,
        },
    }),
    cancel_routes: &AIR_RUSH1_CANCELS,
};

static AIR_RUSH2_SPEC: MoveSpec = MoveSpec {
    label: "AirRush2",
    startup_ticks: 6,
    active_ticks: 3,
    recovery_ticks: 11,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: true,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 4.8,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.00,
        hitbox_height: 1.00,
        hitbox_radius: 0.58,
        base_damage: 65,
        charged_damage: 65,
        hitstop_ticks: 6,
        charged_hitstop_ticks: 6,
        blockstun_ticks: 11,
        energy_gain_on_hit: 40,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::AirJuggle {
            stun_ticks: 26,
            speed_xz: 1.8,
            speed_y: 4.8,
        },
    }),
    cancel_routes: &AIR_RUSH2_CANCELS,
};

static AIR_SMASH_DOWN_SPEC: MoveSpec = MoveSpec {
    label: "AirSmashDown",
    startup_ticks: 8,
    active_ticks: 4,
    recovery_ticks: 16,
    startup_homing_deg_per_tick: 10.0,
    airborne_move: true,
    super_armor_startup: false,
    motion: MoveMotion::StartupStep {
        speed: 6.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.05,
        hitbox_height: 0.95,
        hitbox_radius: 0.65,
        base_damage: 125,
        charged_damage: 125,
        hitstop_ticks: 13,
        charged_hitstop_ticks: 13,
        blockstun_ticks: 14,
        energy_gain_on_hit: 50,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::MeteorSlam {
            stun_ticks: 30,
            speed_xz: 6.0,
            speed_y: -16.0,
        },
    }),
    cancel_routes: &[],
};

// --- Stage 1.3 Asymmetric Archetype Signature Techniques ---

static ECHO_SLAB_SPEC: MoveSpec = MoveSpec {
    label: "EchoSlab",
    startup_ticks: 7,
    active_ticks: 2,
    recovery_ticks: 13,
    startup_homing_deg_per_tick: 16.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::Stationary,
    payload: MovePayload::Projectile(ProjectileKind::EchoSlab),
    cancel_routes: &[],
};

static SHOCKWAVE_SLAM_SPEC: MoveSpec = MoveSpec {
    label: "ShockwaveSlam",
    startup_ticks: 12,
    active_ticks: 5,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 10.0,
    airborne_move: false,
    super_armor_startup: true,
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
};

static GRAVITY_PULL_ORB_SPEC: MoveSpec = MoveSpec {
    label: "GravityPull",
    startup_ticks: 9,
    active_ticks: 2,
    recovery_ticks: 14,
    startup_homing_deg_per_tick: 16.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::Stationary,
    payload: MovePayload::Projectile(ProjectileKind::GravityPull),
    cancel_routes: &[],
};

static REPULSOR_BLAST_SPEC: MoveSpec = MoveSpec {
    label: "RepulsorBlast",
    startup_ticks: 11,
    active_ticks: 2,
    recovery_ticks: 16,
    startup_homing_deg_per_tick: 14.0,
    airborne_move: false,
    super_armor_startup: false,
    motion: MoveMotion::Stationary,
    payload: MovePayload::Projectile(ProjectileKind::Repulsor),
    cancel_routes: &[],
};

/// Exhaustive compile-time lookup of static frame data for any [`MoveId`].
#[must_use]
pub const fn move_spec(id: MoveId) -> &'static MoveSpec {
    match id {
        MoveId::Rush1 => &RUSH1_SPEC,
        MoveId::Rush2 => &RUSH2_SPEC,
        MoveId::Rush3 => &RUSH3_SPEC,
        MoveId::RushFinisher => &RUSH_FINISHER_SPEC,
        MoveId::HeavySmash => &HEAVY_SMASH_SPEC,
        MoveId::LiftStrike => &LIFT_STRIKE_SPEC,
        MoveId::SweepKick => &SWEEP_KICK_SPEC,
        MoveId::AirPursuit => &AIR_PURSUIT_SPEC,
        MoveId::AirRush1 => &AIR_RUSH1_SPEC,
        MoveId::AirRush2 => &AIR_RUSH2_SPEC,
        MoveId::AirSmashDown => &AIR_SMASH_DOWN_SPEC,
        MoveId::EchoSlab => &ECHO_SLAB_SPEC,
        MoveId::ShockwaveSlam => &SHOCKWAVE_SLAM_SPEC,
        MoveId::GravityPullOrb => &GRAVITY_PULL_ORB_SPEC,
        MoveId::RepulsorBlast => &REPULSOR_BLAST_SPEC,
    }
}

#[cfg(test)]
mod tests;
