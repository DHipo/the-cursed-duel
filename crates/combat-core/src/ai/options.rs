use crate::DT_SECONDS;
use crate::casting::CAST_TICKS;
use crate::combat::AttackContact;
use crate::config::FighterPhysicsConfig;
use crate::effects::{Capability, ModifierTotals};
use crate::fighters::FighterSpec;
use crate::moves::{
    CancelTarget, CancelTrigger, GuardBreak, MoveId, MoveMotion, MovePayload, MoveSpec,
    TechniqueRoute, move_spec,
};
use crate::projectiles::{PROJECTILE_SPAWN_FORWARD, projectile_spec};

/// Fixed capacity for the options available to a fighter in any single state.
pub(super) const MAX_OPTIONS: usize = 16;

/// Fighter state context used to enumerate immediately available command options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OptionContext {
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
pub(super) enum OptionInput {
    Trigger(CancelTrigger),
    Technique(TechniqueRoute),
}

/// One move the fighter could start right now, with facts derived from static tables.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AiOption {
    pub input: OptionInput,
    #[cfg(test)]
    pub move_id: MoveId,
    #[cfg(test)]
    pub energy_cost: u16,
    pub affordable: bool,
    pub startup_ticks: u16,
    /// Total ticks before impact or projectile spawn (includes `CAST_TICKS` for neutral casts).
    pub windup_ticks: u16,
    /// Base impact damage (including any delayed echo); `0` for pure movement cancels.
    pub damage: u16,
    pub is_projectile: bool,
    pub is_movement: bool,
    pub chargeable: bool,
    pub breaks_guard: bool,
    pub has_super_armor: bool,
    /// Whether the target move opens outgoing cancel routes or a technique window.
    pub continues_combo: bool,
    /// Real center-to-center distance at which the move connects, including opponent pushbox
    /// radius and startup step-in clamped by `stop_distance` (or max travel range for projectiles).
    pub reach: f32,
}

impl AiOption {
    #[must_use]
    pub(super) const fn is_technique(self) -> bool {
        matches!(self.input, OptionInput::Technique(_))
    }
}

/// Stack-allocated fixed-size list of available [`AiOption`]s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct OptionList {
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

    pub(super) fn iter(&self) -> impl Iterator<Item = AiOption> + '_ {
        self.items[..self.len].iter().copied().flatten()
    }

    /// Longest real reach among non-technique melee options in this list.
    #[must_use]
    pub(super) fn max_melee_reach(&self) -> f32 {
        self.iter()
            .filter(|opt| !opt.is_projectile && !opt.is_movement && !opt.is_technique())
            .map(|opt| opt.reach)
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
pub(super) fn list_options(
    spec: &FighterSpec,
    energy: u16,
    modifiers: ModifierTotals,
    physics: &FighterPhysicsConfig,
    context: OptionContext,
) -> OptionList {
    let mut list = OptionList::new();
    let techniques = if modifiers.can(Capability::Techniques) {
        spec.ground_techniques
    } else {
        &[]
    };
    match context {
        OptionContext::GroundedFree => {
            for route in spec.ground_starters {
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
            for route in spec.air_starters {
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
    spec.ground_starters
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

/// Real center-to-center connecting distance of a melee move against a grounded opponent.
/// A startup step never travels past `stop_distance`, so stepping only extends reach when the
/// static hitbox (including the opponent's pushbox) already bridges `stop_distance`.
#[must_use]
pub(super) fn melee_reach(spec: &MoveSpec, pushbox_radius: f32, pushbox_height: f32) -> f32 {
    let Some(strike) = spec.melee() else {
        return 0.0;
    };
    let min_y = pushbox_radius;
    let max_y = (pushbox_height - pushbox_radius).max(min_y);
    let closest_y = strike.hitbox_height.clamp(min_y, max_y);
    let dy = strike.hitbox_height - closest_y;
    let combined_r = strike.hitbox_radius + pushbox_radius;
    let horiz_r = (combined_r * combined_r - dy * dy).max(0.0).sqrt();
    let static_reach = strike.hitbox_forward + horiz_r;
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
                static_reach + speed.max(0.0) * DT_SECONDS * f32::from(spec.startup_ticks)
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
    let (damage, reach, is_projectile, is_movement) = match spec.payload {
        MovePayload::Melee(strike) => (
            strike.base_damage,
            melee_reach(spec, physics.pushbox_radius, physics.pushbox_height),
            false,
            false,
        ),
        MovePayload::Projectile(kind) => {
            let proj = projectile_spec(kind);
            let travel_ticks = proj.lifetime_ticks.saturating_sub(1);
            let max_range = PROJECTILE_SPAWN_FORWARD
                + proj.speed * DT_SECONDS * f32::from(travel_ticks)
                + proj.radius
                + physics.pushbox_radius;
            let total_damage = proj
                .damage
                .saturating_add(proj.planted_echo_damage.unwrap_or(0));
            (total_damage, max_range, true, false)
        }
        MovePayload::Movement => {
            let pursuit_reach = match spec.motion {
                MoveMotion::Stationary => 0.0,
                MoveMotion::StartupStep {
                    speed,
                    stop_distance,
                }
                | MoveMotion::Pursuit3D {
                    speed,
                    stop_distance,
                } => stop_distance + speed.max(0.0) * DT_SECONDS * f32::from(spec.startup_ticks),
            };
            (0, pursuit_reach, false, true)
        }
    };
    let breaks_guard = spec.melee().is_some_and(|strike| match strike.guard_break {
        GuardBreak::Always => true,
        GuardBreak::WhenCharged => chargeable,
        GuardBreak::Never => false,
    });
    let windup_ticks = if is_cast {
        CAST_TICKS.saturating_add(spec.startup_ticks)
    } else {
        spec.startup_ticks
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
        startup_ticks: spec.startup_ticks,
        windup_ticks,
        damage,
        is_projectile,
        is_movement,
        chargeable,
        breaks_guard,
        has_super_armor: spec.super_armor_startup,
        continues_combo,
        reach,
    }
}
