//! Consequences applied by impacts, timed move triggers, and rituals.

use crate::casting::CastPower;
use crate::combat::ActionState;
use crate::effects::apply_percent;
use crate::impact::{Consequence, PlantedImpact, Target};
use crate::input::FighterSlot;
use crate::locomotion::FighterState;
use crate::moves::{Action, TimedAction, move_spec};
use crate::rituals::{Price, RitualSpec};

/// Pays `ritual.price` and applies `ritual.effects` through [`apply_consequences`].
/// Returns `false` with no state change if the caster is knocked out or cannot pay an `Energy`
/// price. A lethal health price still applies every effect; knockout settles on the next tick.
pub(super) fn perform_ritual(
    caster_slot: FighterSlot,
    caster: &mut FighterState,
    rival: &mut FighterState,
    ritual: &'static RitualSpec,
) -> bool {
    if caster.is_knocked_out() || matches!(caster.action, ActionState::KnockedOut) {
        return false;
    }
    match ritual.price {
        Price::HealthPercent { percent, minimum } => {
            let cost = apply_percent(caster.hp, i32::from(percent)).max(minimum);
            caster.hp = caster.hp.saturating_sub(cost);
        }
        Price::Energy(raw_cost) => {
            let cost = caster.energy_cost(raw_cost);
            if caster.energy < cost {
                return false;
            }
            caster.energy -= cost;
        }
        Price::Burden(effect) => {
            caster.apply_effect(effect);
        }
    }
    let outgoing = caster.outgoing_damage_percent();
    apply_consequences(
        ritual.effects.iter().copied(),
        caster_slot,
        caster,
        rival,
        CastPower::Base,
        outgoing,
    );
    true
}

/// Applies consequences between caster and rival (shared by impacts, move triggers, and rituals).
pub(crate) fn apply_consequences(
    consequences: impl IntoIterator<Item = Consequence>,
    caster_slot: FighterSlot,
    caster: &mut FighterState,
    rival: &mut FighterState,
    power: CastPower,
    outgoing_damage_percent: i32,
) {
    for consequence in consequences {
        let target = match consequence.target() {
            Target::Caster => &mut *caster,
            Target::Rival => &mut *rival,
        };
        match consequence {
            Consequence::Apply(_, effect) => target.apply_effect(effect),
            Consequence::Plant { after, impact } => target.planted.plant(PlantedImpact {
                attacker: caster_slot,
                ticks_left: after,
                impact,
                damage: apply_percent(power.scale_damage(impact.damage), outgoing_damage_percent),
            }),
            Consequence::Energy(_, delta) => adjust_energy(target, delta),
        }
    }
}

fn adjust_energy(fighter: &mut FighterState, delta: i16) {
    fighter.energy = fighter
        .energy
        .saturating_add_signed(delta)
        .min(fighter.stats().max_energy);
}

/// Triggers a fighter reached on this tick, with the attack power they carry.
#[derive(Clone, Copy)]
struct DueTriggers {
    actions: &'static [TimedAction],
    tick: u16,
    power: CastPower,
    outgoing_damage_percent: i32,
}

impl DueTriggers {
    fn of(fighter: &FighterState) -> Option<Self> {
        let ActionState::Attacking {
            move_id,
            tick,
            power,
            ..
        } = fighter.action
        else {
            return None;
        };
        Some(Self {
            actions: move_spec(move_id).actions,
            tick,
            power,
            outgoing_damage_percent: fighter.outgoing_damage_percent(),
        })
    }

    fn aimed_at(self, target: Target) -> impl Iterator<Item = Consequence> {
        self.actions
            .iter()
            .filter_map(move |timed| match timed.action {
                Action::Trigger(c) if timed.tick == self.tick && c.target() == target => Some(c),
                _ => None,
            })
    }
}

/// Runs the triggers of every fighter that moved this tick. Both fighters change themselves
/// before either changes its rival, so the result does not depend on the port.
pub(super) fn run_move_triggers(
    p1: &mut FighterState,
    p1_stepped: bool,
    p2: &mut FighterState,
    p2_stepped: bool,
) {
    let p1_due = p1_stepped.then(|| DueTriggers::of(p1)).flatten();
    let p2_due = p2_stepped.then(|| DueTriggers::of(p2)).flatten();
    for target in [Target::Caster, Target::Rival] {
        if let Some(due) = p1_due {
            let list = due.aimed_at(target);
            let percent = due.outgoing_damage_percent;
            apply_consequences(list, FighterSlot::P1, p1, p2, due.power, percent);
        }
        if let Some(due) = p2_due {
            let list = due.aimed_at(target);
            let percent = due.outgoing_damage_percent;
            apply_consequences(list, FighterSlot::P2, p2, p1, due.power, percent);
        }
    }
}
