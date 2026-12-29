use glam::Vec3;

use crate::casting::{CAST_TICKS, CastPower, CastProgress};
use crate::input::FighterSlot;
use crate::locomotion::LocomotionState;
use crate::moves::{MoveId, move_spec};
use crate::projectiles::MAX_ACTIVE_PROJECTILES;

/// Outcome of the current attacking move, governing which cancel routes open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttackContact {
    Whiffed,
    Blocked,
    HitConfirmed,
}

/// Follow-up press tracking while an attack has not connected yet.
/// A second press before impact forfeits the perfect hit, so mashing never pays off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerfectTiming {
    Waiting,
    PressedAt(u16),
    Forfeited,
}

impl PerfectTiming {
    #[must_use]
    pub const fn after_press(self, tick: u16) -> Self {
        match self {
            Self::Waiting => Self::PressedAt(tick),
            Self::PressedAt(_) | Self::Forfeited => Self::Forfeited,
        }
    }

    /// Returns `true` when the single press happened within `window` ticks ending on impact.
    #[must_use]
    pub const fn hits_window(self, impact_tick: u16, window: u16) -> bool {
        match self {
            Self::PressedAt(pressed) => impact_tick.saturating_sub(pressed) < window,
            Self::Waiting | Self::Forfeited => false,
        }
    }
}

/// Qualitative hitstun reaction state for visual feedback and landing/wall transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HitstunKind {
    Light,
    HeavyKnockback,
    Launched,
    Pulled,
    MeteorSlam,
    WallSlammed,
}

/// Unified exhaustive fighter action state machine.
/// Illegal overlaps (such as attacking while hitstunned or guarding while vanishing) cannot compile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ActionState {
    Locomotion(LocomotionState),
    /// Mobile technique cast; any hit replaces this state and loses the technique.
    Casting {
        move_id: MoveId,
        tick: u16,
        progress: CastProgress,
    },
    ChargingHeavy {
        move_id: MoveId,
        charge_ticks: u16,
    },
    Attacking {
        move_id: MoveId,
        tick: u16,
        charged: bool,
        perfect_hit: bool,
        perfect_timing: PerfectTiming,
        power: CastPower,
        contact: AttackContact,
        strikes_spent: u8,
    },
    Guarding {
        blockstun_ticks: u16,
    },
    Vanish {
        ticks_left: u16,
    },
    Hitstun {
        kind: HitstunKind,
        ticks_left: u16,
        velocity: Vec3,
    },
    Knockdown {
        ticks_left: u16,
    },
    /// Terminal state at 0 HP; only a reset brings the fighter back.
    KnockedOut,
}

impl ActionState {
    /// First tick of a freshly started move.
    #[must_use]
    pub const fn attack(move_id: MoveId) -> Self {
        Self::technique(move_id, CastPower::Base)
    }

    /// First tick of a technique released with the given power.
    #[must_use]
    pub const fn technique(move_id: MoveId, power: CastPower) -> Self {
        Self::Attacking {
            move_id,
            tick: 1,
            charged: false,
            perfect_hit: false,
            perfect_timing: PerfectTiming::Waiting,
            power,
            contact: AttackContact::Whiffed,
            strikes_spent: 0,
        }
    }

    /// Returns the inner locomotion state when the fighter is not locked in a combat action.
    #[must_use]
    pub const fn as_locomotion(self) -> Option<LocomotionState> {
        match self {
            Self::Locomotion(loco) => Some(loco),
            _ => None,
        }
    }

    /// Returns `true` when the fighter is currently invulnerable to incoming hitboxes.
    #[must_use]
    pub const fn is_invulnerable(self) -> bool {
        matches!(
            self,
            Self::Vanish { .. } | Self::Knockdown { .. } | Self::KnockedOut
        )
    }

    /// Returns `true` when at least one cancel route on the active attack is currently open.
    #[must_use]
    pub fn has_open_cancel_window(self) -> bool {
        let Self::Attacking {
            move_id,
            tick,
            contact,
            ..
        } = self
        else {
            return false;
        };
        let spec = move_spec(move_id);
        spec.cancel_routes
            .iter()
            .any(|route| route.is_open(tick, contact))
            || spec
                .technique_window
                .is_some_and(|w| w.is_open(tick, contact))
    }

    /// Remaining committed ticks before the fighter returns to neutral control.
    #[must_use]
    pub const fn busy_ticks_remaining(self) -> u16 {
        match self {
            Self::Locomotion(LocomotionState::GroundedFree | LocomotionState::Airborne { .. })
            | Self::KnockedOut => 0,
            Self::Locomotion(
                LocomotionState::Sidestep { ticks_left, .. }
                | LocomotionState::HomingDash { ticks_left }
                | LocomotionState::DashRecovery { ticks_left },
            ) => ticks_left,
            Self::Casting { tick, .. } => CAST_TICKS.saturating_sub(tick),
            Self::ChargingHeavy { .. } => 1,
            Self::Attacking { move_id, tick, .. } => {
                move_spec(move_id).total_ticks().saturating_sub(tick)
            }
            Self::Guarding { blockstun_ticks } => blockstun_ticks,
            Self::Vanish { ticks_left }
            | Self::Hitstun { ticks_left, .. }
            | Self::Knockdown { ticks_left } => ticks_left,
        }
    }
}

/// World-space spherical hitbox active during an attack's active frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveHitbox {
    pub center: Vec3,
    pub radius: f32,
}

/// Analytical sphere-vs-vertical-capsule intersection test used for deterministic 3D hits.
#[must_use]
pub fn sphere_hits_vertical_capsule(
    sphere_center: Vec3,
    sphere_radius: f32,
    capsule_base: Vec3,
    capsule_radius: f32,
    capsule_height: f32,
) -> bool {
    let min_y = capsule_base.y + capsule_radius;
    let max_y = (capsule_base.y + capsule_height - capsule_radius).max(min_y);
    let closest_y = sphere_center.y.clamp(min_y, max_y);
    let closest = Vec3::new(capsule_base.x, closest_y, capsule_base.z);
    let combined_r = sphere_radius + capsule_radius;
    sphere_center.distance_squared(closest) <= combined_r * combined_r
}

/// Domain events emitted by a single fixed 60 Hz simulation tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatEvent {
    MoveStarted {
        attacker: FighterSlot,
        move_id: MoveId,
        charged: bool,
    },
    TechniqueUsed {
        attacker: FighterSlot,
        move_id: MoveId,
        energy_spent: u16,
    },
    InsufficientEnergy {
        fighter: FighterSlot,
        required: u16,
        current: u16,
    },
    CastBoosted {
        caster: FighterSlot,
        power: CastPower,
    },
    BoostMissed {
        caster: FighterSlot,
    },
    HitLanded {
        attacker: FighterSlot,
        defender: FighterSlot,
        move_id: MoveId,
        damage: u16,
        guard_broken: bool,
    },
    PerfectHit {
        attacker: FighterSlot,
        defender: FighterSlot,
        damage: u16,
    },
    DelayedDetonation {
        attacker: FighterSlot,
        defender: FighterSlot,
        damage: u16,
        blocked: bool,
    },
    WallSlam {
        victim: FighterSlot,
        damage: u16,
    },
    AttackBlocked {
        attacker: FighterSlot,
        defender: FighterSlot,
        move_id: MoveId,
    },
    Vanished {
        defender: FighterSlot,
        behind: FighterSlot,
    },
    Clashed,
}

/// Upper bound of events in one tick: 6 per fighter plus one per projectile.
pub const MAX_EVENTS_PER_TICK: usize = 12 + MAX_ACTIVE_PROJECTILES;

/// Zero-allocation fixed-capacity event buffer returned from `ArenaSimulation::step`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CombatEvents {
    items: [Option<CombatEvent>; MAX_EVENTS_PER_TICK],
    len: usize,
    dropped: usize,
}

impl CombatEvents {
    pub fn push(&mut self, event: CombatEvent) {
        if self.len < self.items.len() {
            self.items[self.len] = Some(event);
            self.len += 1;
        } else {
            self.dropped += 1;
        }
    }

    /// Events that did not fit. Anything above zero means `MAX_EVENTS_PER_TICK` is too small.
    #[must_use]
    pub const fn dropped(&self) -> usize {
        self.dropped
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = CombatEvent> + '_ {
        self.items[..self.len].iter().copied().flatten()
    }

    #[must_use]
    pub fn contains(&self, target: &CombatEvent) -> bool {
        self.iter().any(|e| &e == target)
    }
}
