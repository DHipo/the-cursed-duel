use crate::DT_SECONDS;
use crate::casting::CAST_TICKS;
use crate::combat::AttackContact;
use crate::config::FighterPhysicsConfig;
use crate::effects::{Capability, Modifier, ModifierTotals};
use crate::fighters::FighterSpec;
use crate::impact::{Consequence, Impact, Target};
use crate::moves::{
    Action, Area, CancelTarget, CancelTrigger, MoveId, MoveMotion, MoveSpec, TechniqueRoute,
    move_spec,
};
use crate::projectiles::PROJECTILE_SPAWN_FORWARD;

/// Fixed capacity for the options available to a fighter in any single state.
pub(super) const MAX_OPTIONS: usize = 16;

/// Fighter state context used to enumerate immediately available command options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OptionContext {
    GroundedFree,
    /// Listed for air combat; decisions still ignore airborne states.
    #[cfg(test)]
    Airborne,
    Attacking {
        move_id: MoveId,
        tick: u16,
        contact: AttackContact,
    },
}

/// Keys required to start an [`AiOption`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OptionInput {
    Trigger(CancelTrigger),
    Technique(TechniqueRoute),
}

/// One move the fighter could start right now, with facts derived from static tables.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AiOption {
    pub input: OptionInput,
    #[cfg(test)]
    pub move_id: MoveId,
    #[cfg(test)]
    pub energy_cost: u16,
    pub affordable: bool,
    pub startup_ticks: u16,
    /// Total ticks before impact or projectile spawn (includes `CAST_TICKS` for neutral casts).
    pub windup_ticks: u16,
    /// Close part (strikes): summed damage (including planted follow-ups) and longest real reach.
    pub strike_damage: u16,
    pub strike_reach: f32,
    /// Far part (shots): summed damage (including planted follow-ups) and longest travel range.
    pub shot_damage: u16,
    pub shot_range: f32,
    /// Non-damage value from effects and energy in triggers and impact `then` lists.
    pub utility: u16,
    /// Travel reach for pure movement moves (no actions); `0.0` for all other moves.
    pub movement_reach: f32,
    pub has_triggers: bool,
    pub chargeable: bool,
    pub breaks_guard: bool,
    pub has_super_armor: bool,
    /// Whether the target move opens outgoing cancel routes or a technique window.
    pub continues_combo: bool,
}

impl AiOption {
    #[must_use]
    pub(super) const fn is_technique(self) -> bool {
        matches!(self.input, OptionInput::Technique(_))
    }

    #[must_use]
    pub(super) const fn has_strike(self) -> bool {
        self.strike_reach > 0.0
    }

    #[must_use]
    pub(super) const fn has_shot(self) -> bool {
        self.shot_range > 0.0
    }

    #[must_use]
    pub(super) const fn is_trigger_only(self) -> bool {
        !self.has_strike() && !self.has_shot() && self.has_triggers
    }

    #[must_use]
    pub(super) const fn is_movement(self) -> bool {
        !self.has_strike() && !self.has_shot() && !self.has_triggers
    }
}

/// Stack-allocated fixed-size list of available [`AiOption`]s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OptionList {
    items: [Option<AiOption>; MAX_OPTIONS],
    len: usize,
    dropped: usize,
}

impl OptionList {
    const fn new() -> Self {
        Self {
            items: [None; MAX_OPTIONS],
            len: 0,
            dropped: 0,
        }
    }

    fn push(&mut self, option: AiOption) {
        if self.len < self.items.len() {
            self.items[self.len] = Some(option);
            self.len += 1;
        } else {
            self.dropped += 1;
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(super) const fn len(&self) -> usize {
        self.len
    }

    #[cfg(test)]
    #[must_use]
    pub(super) const fn dropped(&self) -> usize {
        self.dropped
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = AiOption> + '_ {
        self.items[..self.len].iter().copied().flatten()
    }

    /// Longest real reach among non-technique melee options in this list.
    #[must_use]
    pub(super) fn max_melee_reach(&self) -> f32 {
        self.iter()
            .filter(|opt| opt.has_strike() && !opt.is_technique())
            .map(|opt| opt.strike_reach)
            .fold(0.0_f32, f32::max)
    }

    #[cfg(test)]
    pub(super) fn normals(&self) -> impl Iterator<Item = AiOption> + '_ {
        self.iter().filter(|opt| !opt.is_technique())
    }

    #[cfg(test)]
    pub(super) fn techniques(&self) -> impl Iterator<Item = AiOption> + '_ {
        self.iter().filter(|opt| opt.is_technique())
    }
}

/// Enumerates every starter, open cancel route, and technique available in `context`.
#[must_use]
pub(crate) fn list_options(
    spec: &FighterSpec,
    energy: u16,
    modifiers: ModifierTotals,
    physics: &FighterPhysicsConfig,
    context: OptionContext,
) -> OptionList {
    let mut list = OptionList::new();
    let techniques = if modifiers.can(Capability::Techniques) {
        spec.techniques
    } else {
        &[]
    };
    match context {
        OptionContext::GroundedFree => {
            for route in spec.normals.ground_starters {
                list.push(from_target(
                    spec,
                    route.trigger,
                    route.target,
                    energy,
                    modifiers,
                    physics,
                ));
            }
            for &route in techniques {
                list.push(from_technique(
                    spec, route, energy, modifiers, physics, true,
                ));
            }
        }
        #[cfg(test)]
        OptionContext::Airborne => {
            for route in spec.normals.air_starters {
                list.push(from_target(
                    spec,
                    route.trigger,
                    route.target,
                    energy,
                    modifiers,
                    physics,
                ));
            }
        }
        OptionContext::Attacking {
            move_id,
            tick,
            contact,
        } => {
            for route in spec.cancel_routes(move_id) {
                if route.is_open(tick, contact) {
                    list.push(from_target(
                        spec,
                        route.trigger,
                        route.target,
                        energy,
                        modifiers,
                        physics,
                    ));
                }
            }
            if move_spec(move_id)
                .technique_window
                .is_some_and(|w| w.is_open(tick, contact))
            {
                for &route in techniques {
                    list.push(from_technique(
                        spec, route, energy, modifiers, physics, false,
                    ));
                }
            }
        }
    }
    list
}

/// Longest real reach among a fighter's physical ground openers.
#[must_use]
pub(super) fn max_opener_reach(spec: &FighterSpec, physics: &FighterPhysicsConfig) -> f32 {
    spec.normals
        .ground_starters
        .iter()
        .map(|route| {
            let id = match route.target {
                CancelTarget::Move(id) | CancelTarget::ChargeableMove(id) => id,
            };
            melee_reach(
                move_spec(id),
                physics.pushbox_radius,
                physics.pushbox_height,
            )
        })
        .fold(0.0_f32, f32::max)
}

/// Real center-to-center connecting distance of a move's longest strike against a grounded rival.
/// A startup step never travels past `stop_distance`, so stepping only extends reach when the
/// static hitbox (including the opponent's pushbox) already bridges `stop_distance`.
#[must_use]
pub(super) fn melee_reach(spec: &MoveSpec, pushbox_radius: f32, pushbox_height: f32) -> f32 {
    spec.actions
        .iter()
        .filter_map(|timed| match timed.action {
            Action::Strike(area, _) => Some(strike_area_reach(
                spec,
                area,
                pushbox_radius,
                pushbox_height,
            )),
            Action::Shoot(_) | Action::Trigger(_) => None,
        })
        .fold(0.0_f32, f32::max)
}

fn strike_area_reach(spec: &MoveSpec, area: Area, pushbox_radius: f32, pushbox_height: f32) -> f32 {
    let min_y = pushbox_radius;
    let max_y = (pushbox_height - pushbox_radius).max(min_y);
    let closest_y = area.height.clamp(min_y, max_y);
    let dy = area.height - closest_y;
    let combined_r = area.radius + pushbox_radius;
    let horiz_r = (combined_r * combined_r - dy * dy).max(0.0).sqrt();
    let static_reach = area.forward + horiz_r;
    match spec.motion {
        MoveMotion::Stationary => static_reach,
        MoveMotion::StartupStep {
            speed,
            stop_distance,
        }
        | MoveMotion::Pursuit3D {
            speed,
            stop_distance,
        } => {
            if static_reach >= stop_distance {
                static_reach + speed.max(0.0) * DT_SECONDS * f32::from(spec.startup)
            } else {
                static_reach
            }
        }
    }
}

fn from_target(
    fighter: &FighterSpec,
    trigger: CancelTrigger,
    target: CancelTarget,
    energy: u16,
    modifiers: ModifierTotals,
    physics: &FighterPhysicsConfig,
) -> AiOption {
    let (move_id, chargeable) = match target {
        CancelTarget::Move(id) => (id, false),
        CancelTarget::ChargeableMove(id) => (id, true),
    };
    build_option(
        fighter,
        OptionInput::Trigger(trigger),
        move_id,
        chargeable,
        false,
        energy,
        modifiers,
        physics,
    )
}

fn from_technique(
    fighter: &FighterSpec,
    route: TechniqueRoute,
    energy: u16,
    modifiers: ModifierTotals,
    physics: &FighterPhysicsConfig,
    is_cast: bool,
) -> AiOption {
    build_option(
        fighter,
        OptionInput::Technique(route),
        route.move_id,
        false,
        is_cast,
        energy,
        modifiers,
        physics,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_option(
    fighter: &FighterSpec,
    input: OptionInput,
    move_id: MoveId,
    chargeable: bool,
    is_cast: bool,
    energy: u16,
    modifiers: ModifierTotals,
    physics: &FighterPhysicsConfig,
) -> AiOption {
    let spec = move_spec(move_id);
    let energy_cost = modifiers.energy_cost(spec.energy_cost);

    let mut strike_damage: u16 = 0;
    let mut strike_reach: f32 = 0.0;
    let mut shot_damage: u16 = 0;
    let mut shot_range: f32 = 0.0;
    let mut has_triggers = false;
    let mut breaks_guard = false;

    for timed in spec.actions {
        match timed.action {
            Action::Strike(area, impact) => {
                strike_damage = strike_damage.saturating_add(impact_total_damage(impact));
                strike_reach = strike_reach.max(strike_area_reach(
                    spec,
                    area,
                    physics.pushbox_radius,
                    physics.pushbox_height,
                ));
                breaks_guard |= impact_breaks_guard(impact, chargeable);
            }
            Action::Shoot(proj) => {
                shot_damage = shot_damage.saturating_add(impact_total_damage(proj.on_hit));
                let travel_ticks = proj.lifetime_ticks.saturating_sub(1);
                let max_range = PROJECTILE_SPAWN_FORWARD
                    + proj.speed * DT_SECONDS * f32::from(travel_ticks)
                    + proj.radius
                    + physics.pushbox_radius;
                shot_range = shot_range.max(max_range);
                breaks_guard |= impact_breaks_guard(proj.on_hit, chargeable);
            }
            Action::Trigger(_) => {
                has_triggers = true;
            }
        }
    }

    let movement_reach = if strike_reach == 0.0 && shot_range == 0.0 && !has_triggers {
        match spec.motion {
            MoveMotion::Stationary => 0.0,
            MoveMotion::StartupStep {
                speed,
                stop_distance,
            }
            | MoveMotion::Pursuit3D {
                speed,
                stop_distance,
            } => stop_distance + speed.max(0.0) * DT_SECONDS * f32::from(spec.startup),
        }
    } else {
        0.0
    };

    let windup_ticks = if is_cast {
        CAST_TICKS.saturating_add(spec.startup)
    } else {
        spec.startup
    };
    let continues_combo =
        !fighter.cancel_routes(move_id).is_empty() || spec.technique_window.is_some();

    AiOption {
        input,
        #[cfg(test)]
        move_id,
        #[cfg(test)]
        energy_cost,
        affordable: energy >= energy_cost,
        startup_ticks: spec.startup,
        windup_ticks,
        strike_damage,
        strike_reach,
        shot_damage,
        shot_range,
        utility: move_utility(spec),
        movement_reach,
        has_triggers,
        chargeable,
        breaks_guard,
        has_super_armor: spec.armored,
        continues_combo,
    }
}

/// Non-damage value for the caster: each effect adds signed modifier size (`Disable` = -40)
/// scaled by `min(duration, 360) / 60` (flipped for the rival); energy adds signed `delta / 4`;
/// the total across all triggers and impact `then` lists is clamped to `0..=u16::MAX`.
#[must_use]
pub(super) fn move_utility(spec: &MoveSpec) -> u16 {
    let mut total: i32 = 0;
    for timed in spec.actions {
        match timed.action {
            Action::Trigger(consequence) => {
                total = total.saturating_add(consequence_utility(consequence));
            }
            Action::Strike(_, impact) => {
                total = total.saturating_add(impact_utility(impact));
            }
            Action::Shoot(proj) => {
                total = total.saturating_add(impact_utility(proj.on_hit));
            }
        }
    }
    total.clamp(0, i32::from(u16::MAX)) as u16
}

fn impact_utility(impact: &Impact) -> i32 {
    let mut total: i32 = 0;
    for &consequence in impact.then {
        total = total.saturating_add(consequence_utility(consequence));
    }
    total
}

fn consequence_utility(consequence: Consequence) -> i32 {
    match consequence {
        Consequence::Apply(target, effect) => {
            let sign = target_sign(target);
            let mut mod_sum: i32 = 0;
            for &modifier in effect.modifiers {
                mod_sum = mod_sum.saturating_add(modifier_benefit(modifier));
            }
            let duration = i32::from(effect.duration_ticks).min(360);
            sign.saturating_mul(mod_sum).saturating_mul(duration) / 60
        }
        Consequence::Energy(target, delta) => {
            target_sign(target).saturating_mul(i32::from(delta)) / 4
        }
        Consequence::Plant { impact, .. } => {
            let mut total: i32 = 0;
            for &nested in impact.then {
                if !matches!(nested, Consequence::Plant { .. }) {
                    total = total.saturating_add(consequence_utility(nested));
                }
            }
            total
        }
    }
}

const fn target_sign(target: Target) -> i32 {
    match target {
        Target::Caster => 1,
        Target::Rival => -1,
    }
}

const fn modifier_benefit(modifier: Modifier) -> i32 {
    match modifier {
        Modifier::DamageDealt(pct) | Modifier::Speed(pct) | Modifier::EnergyGain(pct) => pct as i32,
        Modifier::DamageTaken(pct) | Modifier::EnergyCost(pct) => -(pct as i32),
        Modifier::Disable(_) => -40,
    }
}

fn impact_total_damage(impact: &Impact) -> u16 {
    let mut total = impact.damage;
    for &consequence in impact.then {
        if let Consequence::Plant {
            impact: planted, ..
        } = consequence
        {
            total = total.saturating_add(planted.damage);
        }
    }
    total
}

fn impact_breaks_guard(impact: &Impact, chargeable: bool) -> bool {
    impact.breaks_guard
        || (chargeable
            && impact
                .when_charged
                .is_some_and(|charged| charged.breaks_guard))
}
