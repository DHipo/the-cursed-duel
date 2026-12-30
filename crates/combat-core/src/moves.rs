mod table;
#[cfg(test)]
mod tests;
mod validate;

use crate::combat::AttackContact;
use crate::impact::{Consequence, Impact};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::projectiles::ProjectileSpec;

#[cfg(test)]
pub(crate) use table::test_moves;
pub use table::{MoveId, move_spec};
pub use validate::{
    validate_cancel_routes, validate_move_spec, validate_starter_routes, validate_technique_routes,
};

/// Hold duration (ticks) required for `HeavySmash` to become fully charged (guard-break).
pub const HEAVY_FULL_CHARGE_TICKS: u16 = 16;

/// Maximum hold duration (ticks) before a charged heavy automatically fires.
pub const HEAVY_MAX_HOLD_TICKS: u16 = 28;

/// Invulnerable vanish teleport duration (ticks).
pub const VANISH_DURATION_TICKS: u16 = 10;

/// Short anti-double-tap cooldown (ticks) between vanishes (now gated primarily by energy).
pub const VANISH_COOLDOWN_TICKS: u16 = 18;

/// Core-driven displacement applied while executing a move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveMotion {
    Stationary,
    StartupStep { speed: f32, stop_distance: f32 },
    Pursuit3D { speed: f32, stop_distance: f32 },
}

/// Local hitbox sphere offset forward and upward from the attacker's origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub forward: f32,
    pub height: f32,
    pub radius: f32,
}

/// Single effect occurring on a move's timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Strike(Area, &'static Impact),
    Shoot(&'static ProjectileSpec),
    Trigger(Consequence),
}

/// One action scheduled at a specific tick of a move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimedAction {
    pub tick: u16,
    pub action: Action,
}

/// Shorthand constructor for static move timelines.
#[must_use]
pub const fn at(tick: u16, action: Action) -> TimedAction {
    TimedAction { tick, action }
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

/// Plain grounded technique binding (technique key + `button`).
#[must_use]
pub const fn on(button: ButtonMask, move_id: MoveId) -> TechniqueRoute {
    TechniqueRoute {
        direction: None,
        button,
        move_id,
    }
}

/// Directional grounded technique binding (technique key + `direction` + `button`).
#[must_use]
pub const fn on_dir(direction: RelDir, button: ButtonMask, move_id: MoveId) -> TechniqueRoute {
    TechniqueRoute {
        direction: Some(direction),
        button,
        move_id,
    }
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

/// Immutable frame data, motion, timed actions, and default cancel routes for one move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveSpec {
    pub label: &'static str,
    pub startup: u16,
    pub active: u16,
    pub recovery: u16,
    pub energy_cost: u16,
    /// Bounded micro-homing active ONLY during `1..=startup`.
    pub turn_per_tick: f32,
    pub airborne: bool,
    pub armored: bool,
    pub can_perfect_hit: bool,
    pub motion: MoveMotion,
    pub actions: &'static [TimedAction],
    pub cancel_routes: &'static [CancelRoute],
    pub technique_window: Option<CancelWindow>,
}

impl MoveSpec {
    pub const DEFAULT: Self = Self {
        label: "",
        startup: 0,
        active: 0,
        recovery: 0,
        energy_cost: 0,
        turn_per_tick: 0.0,
        airborne: false,
        armored: false,
        can_perfect_hit: false,
        motion: MoveMotion::Stationary,
        actions: &[],
        cancel_routes: &[],
        technique_window: None,
    };

    #[must_use]
    pub const fn total_ticks(&self) -> u16 {
        self.startup
            .saturating_add(self.active)
            .saturating_add(self.recovery)
    }

    #[must_use]
    pub const fn is_startup(&self, tick: u16) -> bool {
        tick >= 1 && tick <= self.startup
    }

    #[must_use]
    pub const fn is_active(&self, tick: u16) -> bool {
        self.active > 0 && tick > self.startup && tick <= self.startup.saturating_add(self.active)
    }

    #[must_use]
    pub const fn is_recovery(&self, tick: u16) -> bool {
        self.recovery > 0
            && tick > self.startup.saturating_add(self.active)
            && tick <= self.total_ticks()
    }

    #[must_use]
    pub fn has_strike(&self) -> bool {
        self.actions
            .iter()
            .any(|timed| matches!(timed.action, Action::Strike(_, _)))
    }

    #[must_use]
    pub fn has_shot(&self) -> bool {
        self.actions
            .iter()
            .any(|timed| matches!(timed.action, Action::Shoot(_)))
    }

    #[must_use]
    pub fn first_strike_tick(&self) -> Option<u16> {
        self.actions
            .iter()
            .find(|timed| matches!(timed.action, Action::Strike(_, _)))
            .map(|timed| timed.tick)
    }

    /// Returns the live strike on `tick` with its 0-based index among the move's strikes.
    /// A strike stays live from its tick until the next strike or the end of active frames.
    #[must_use]
    pub fn live_strike(&self, tick: u16) -> Option<(u8, Area, &'static Impact)> {
        if !self.is_active(tick) {
            return None;
        }
        let mut strike_idx: u8 = 0;
        let mut live = None;
        for timed in self.actions {
            if timed.tick > tick {
                break;
            }
            if let Action::Strike(area, impact) = timed.action {
                live = Some((strike_idx, area, impact));
                strike_idx = strike_idx.saturating_add(1);
            }
        }
        live
    }
}
