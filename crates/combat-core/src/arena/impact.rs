//! Unified contact resolution and planted-impact detonation.

use glam::Vec3;

use super::consequences::apply_consequences;
use super::hits::faces_attacker;
use super::vanish::try_just_frame_vanish;
use crate::casting::CastPower;
use crate::combat::{ActionState, CombatEvent, CombatEvents};
use crate::config::SimConfig;
use crate::economy::{
    BLOCK_ENERGY_GAIN, PERFECT_HIT_CONSEQUENCES, PERFECT_HIT_DAMAGE, PERFECT_HIT_HITSTOP_TICKS,
    timed_perfect_damage,
};
use crate::effects::apply_percent;
use crate::impact::{Impact, Reaction};
use crate::input::FighterSlot;
use crate::locomotion::{FighterState, resolve_lock_on_xz};
use crate::moves::{MoveId, move_spec};

const SUPER_ARMOR_ATTACKER_HITSTOP_TICKS: u16 = 4;

/// How an impact reaches its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Delivery {
    Body,
    Projectile,
    Planted,
}

/// Which directions a standing guard protects against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GuardCoverage {
    FrontOnly,
    AnySide,
}

/// Event family emitted on contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContactEvents {
    Attack,
    Detonation,
}

/// Static rule table describing how each [`Delivery`] resolves contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DeliveryRules {
    pub can_just_frame_vanish: bool,
    pub can_be_armored: bool,
    pub guard_coverage: GuardCoverage,
    pub attacker_hitstop: bool,
    pub block_hitstop: bool,
    pub block_energy_gain: bool,
    pub reports_guard_break: bool,
    pub events: ContactEvents,
}

impl Delivery {
    #[must_use]
    pub(crate) const fn rules(self) -> DeliveryRules {
        match self {
            Self::Body => DeliveryRules {
                can_just_frame_vanish: true,
                can_be_armored: true,
                guard_coverage: GuardCoverage::FrontOnly,
                attacker_hitstop: true,
                block_hitstop: true,
                block_energy_gain: true,
                reports_guard_break: true,
                events: ContactEvents::Attack,
            },
            Self::Projectile => DeliveryRules {
                can_just_frame_vanish: true,
                can_be_armored: false,
                guard_coverage: GuardCoverage::FrontOnly,
                attacker_hitstop: false,
                block_hitstop: true,
                block_energy_gain: false,
                reports_guard_break: false,
                events: ContactEvents::Attack,
            },
            Self::Planted => DeliveryRules {
                can_just_frame_vanish: false,
                can_be_armored: false,
                guard_coverage: GuardCoverage::AnySide,
                attacker_hitstop: false,
                block_hitstop: false,
                block_energy_gain: false,
                reports_guard_break: false,
                events: ContactEvents::Detonation,
            },
        }
    }
}

/// Perfect-hit upgrade carried by a melee strike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PerfectUpgrade {
    None,
    Timed,
    Charged,
}

/// Contact outcome reported back to the caller (e.g., to update `AttackContact`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContactOutcome {
    Ignored,
    Vanished,
    Armored,
    Blocked,
    Hit,
}

/// Inputs describing one contact to resolve.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ImpactContact {
    pub delivery: Delivery,
    pub attacker_slot: FighterSlot,
    pub move_id: Option<MoveId>,
    pub impact: &'static Impact,
    pub power: CastPower,
    /// Attacker's outgoing damage percent (snapshotted on throw for projectiles).
    pub outgoing_damage_percent: i32,
    /// Pre-scaled outgoing hit damage for planted impacts (`None` scales `impact.damage`).
    pub prescaled_damage: Option<u16>,
    pub perfect: PerfectUpgrade,
}

/// Resolves contact for any impact delivery through one unified pipeline.
pub(crate) fn resolve_impact(
    contact: ImpactContact,
    attacker: &mut FighterState,
    defender: &mut FighterState,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) -> ContactOutcome {
    if defender.is_invulnerable() {
        return ContactOutcome::Ignored;
    }

    let rules = contact.delivery.rules();
    let defender_slot = contact.attacker_slot.opponent();

    if rules.can_just_frame_vanish
        && try_just_frame_vanish(
            defender_slot,
            defender,
            attacker.position,
            attacker.facing,
            current_tick,
            cfg,
            events,
        )
    {
        return ContactOutcome::Vanished;
    }

    let outgoing_hit = match contact.prescaled_damage {
        Some(prescaled) => prescaled,
        None => {
            let normal = contact.power.scale_damage(contact.impact.damage);
            let base = match contact.perfect {
                PerfectUpgrade::None => normal,
                PerfectUpgrade::Timed => timed_perfect_damage(normal),
                PerfectUpgrade::Charged => PERFECT_HIT_DAMAGE,
            };
            apply_percent(base, contact.outgoing_damage_percent)
        }
    };
    let damage = defender.incoming_damage(outgoing_hit);

    if rules.can_be_armored && !contact.impact.breaks_guard && has_startup_armor(defender) {
        let armor_damage = damage / 2;
        defender.hp = defender.hp.saturating_sub(armor_damage);
        if rules.attacker_hitstop {
            attacker.hitstop_ticks = SUPER_ARMOR_ATTACKER_HITSTOP_TICKS;
        }
        emit_hit_event(
            rules.events,
            contact.attacker_slot,
            defender_slot,
            contact.move_id,
            armor_damage,
            false,
            false,
            events,
        );
        return ContactOutcome::Armored;
    }

    let is_guarding = matches!(defender.action, ActionState::Guarding { .. });
    let guard_covers = match rules.guard_coverage {
        GuardCoverage::FrontOnly => faces_attacker(defender, attacker.position),
        GuardCoverage::AnySide => true,
    };
    if is_guarding && guard_covers && !contact.impact.breaks_guard {
        let chip = if contact.impact.block_damage > 0 {
            defender.incoming_damage(apply_percent(
                contact.impact.block_damage,
                contact.outgoing_damage_percent,
            ))
        } else {
            0
        };
        defender.hp = defender.hp.saturating_sub(chip);
        defender.action = ActionState::Guarding {
            blockstun_ticks: contact.impact.blockstun,
        };
        if rules.block_hitstop {
            defender.hitstop_ticks = contact.impact.hitstop;
            if rules.attacker_hitstop {
                attacker.hitstop_ticks = contact.impact.hitstop;
            }
        }
        if rules.block_energy_gain {
            defender.gain_energy(BLOCK_ENERGY_GAIN);
        }
        emit_blocked_event(
            rules.events,
            contact.attacker_slot,
            defender_slot,
            contact.move_id,
            chip,
            events,
        );
        return ContactOutcome::Blocked;
    }

    let is_perfect = contact.perfect != PerfectUpgrade::None;
    let hitstop = if is_perfect {
        PERFECT_HIT_HITSTOP_TICKS
    } else {
        contact.impact.hitstop
    };
    defender.hp = defender.hp.saturating_sub(damage);
    defender.hitstop_ticks = hitstop;
    if rules.attacker_hitstop {
        attacker.hitstop_ticks = hitstop;
    }

    if contact.impact.energy_on_hit > 0 {
        attacker.gain_energy(contact.impact.energy_on_hit);
    }

    apply_consequences(
        contact.impact.then.iter().copied(),
        contact.attacker_slot,
        attacker,
        defender,
        contact.power,
        contact.outgoing_damage_percent,
    );

    if is_perfect {
        apply_consequences(
            PERFECT_HIT_CONSEQUENCES.iter().copied(),
            contact.attacker_slot,
            attacker,
            defender,
            CastPower::Base,
            contact.outgoing_damage_percent,
        );
        attacker.perfect_stacks = attacker.perfect_stacks.saturating_add(1);
    }

    apply_reaction(contact.impact.reaction, attacker, defender);

    let guard_broken = rules.reports_guard_break && is_guarding;
    emit_hit_event(
        rules.events,
        contact.attacker_slot,
        defender_slot,
        contact.move_id,
        damage,
        is_perfect,
        guard_broken,
        events,
    );
    ContactOutcome::Hit
}

/// Advances all planted impacts on `defender` by one tick and resolves any that detonate.
pub(super) fn tick_planted_impacts(
    defender: &mut FighterState,
    attacker: &mut FighterState,
    current_tick: u32,
    cfg: &SimConfig,
    events: &mut CombatEvents,
) {
    let (due, count) = defender.planted.take_due();
    for entry in due[..count].iter().flatten() {
        let _ = resolve_impact(
            ImpactContact {
                delivery: Delivery::Planted,
                attacker_slot: entry.attacker,
                move_id: None,
                impact: entry.impact,
                power: CastPower::Base,
                outgoing_damage_percent: attacker.outgoing_damage_percent(),
                prescaled_damage: Some(entry.damage),
                perfect: PerfectUpgrade::None,
            },
            attacker,
            defender,
            current_tick,
            cfg,
            events,
        );
    }
}

fn has_startup_armor(defender: &FighterState) -> bool {
    if let ActionState::Attacking { move_id, tick, .. } = defender.action {
        let spec = move_spec(move_id);
        spec.armored && spec.is_startup(tick)
    } else {
        false
    }
}

fn apply_reaction(reaction: Reaction, attacker: &FighterState, defender: &mut FighterState) {
    defender.action = match reaction {
        Reaction::Stun {
            kind,
            ticks,
            push,
            lift,
        } => {
            let velocity = if push == 0.0 {
                Vec3::new(0.0, lift, 0.0)
            } else {
                let dir = resolve_lock_on_xz(attacker.position, defender.position, attacker.facing);
                Vec3::new(dir.x * push, lift, dir.y * push)
            };
            ActionState::Hitstun {
                kind,
                ticks_left: ticks,
                velocity,
            }
        }
        Reaction::Knockdown { ticks } => ActionState::Knockdown { ticks_left: ticks },
    };
}

#[allow(clippy::too_many_arguments)]
fn emit_hit_event(
    kind: ContactEvents,
    attacker: FighterSlot,
    defender: FighterSlot,
    move_id: Option<MoveId>,
    damage: u16,
    perfect: bool,
    guard_broken: bool,
    events: &mut CombatEvents,
) {
    match kind {
        ContactEvents::Attack => {
            if perfect {
                events.push(CombatEvent::PerfectHit {
                    attacker,
                    defender,
                    damage,
                });
            } else if let Some(move_id) = move_id {
                events.push(CombatEvent::HitLanded {
                    attacker,
                    defender,
                    move_id,
                    damage,
                    guard_broken,
                });
            }
        }
        ContactEvents::Detonation => {
            events.push(CombatEvent::DelayedDetonation {
                attacker,
                defender,
                damage,
                blocked: false,
            });
        }
    }
}

fn emit_blocked_event(
    kind: ContactEvents,
    attacker: FighterSlot,
    defender: FighterSlot,
    move_id: Option<MoveId>,
    chip_damage: u16,
    events: &mut CombatEvents,
) {
    match kind {
        ContactEvents::Attack => {
            if let Some(move_id) = move_id {
                events.push(CombatEvent::AttackBlocked {
                    attacker,
                    defender,
                    move_id,
                });
            }
        }
        ContactEvents::Detonation => {
            events.push(CombatEvent::DelayedDetonation {
                attacker,
                defender,
                damage: chip_damage,
                blocked: true,
            });
        }
    }
}
