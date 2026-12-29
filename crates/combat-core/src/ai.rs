mod execution;
#[cfg(not(test))]
mod options;
#[cfg(test)]
pub(crate) mod options;
#[cfg(not(test))]
mod perception;
#[cfg(test)]
pub(crate) mod perception;
mod rng;
#[cfg(not(test))]
mod scoring;
#[cfg(test)]
pub(crate) mod scoring;

use crate::arena::ArenaSimulation;
use crate::combat::{ActionState, AttackContact};
use crate::config::FighterPhysicsConfig;
use crate::economy::VANISH_ENERGY_COST;
use crate::effects::{Capability, ModifierTotals};
use crate::fighters::fighter_spec;
use crate::input::{FighterSlot, PlayerInputFrame};
use crate::locomotion::{FighterState, LocomotionState};
use crate::match_flow::{MatchPhase, MatchSimulation};
use crate::moves::{MoveId, move_spec};

use self::execution::ExecutionState;
use self::options::OptionContext;
use self::perception::{Observation, PerceptionState};
use self::rng::XorShift32;
use self::scoring::{FreeSituation, PlanState, ScoreSituation};

/// Difficulty changes only reactions and mistakes; health and damage stay the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiLevel {
    Easy,
    Normal,
    Hard,
}

impl AiLevel {
    /// Delay between something happening and the AI seeing it.
    #[must_use]
    pub const fn reaction_ticks(self) -> u16 {
        match self {
            Self::Easy => 24,
            Self::Normal => 16,
            Self::Hard => 10,
        }
    }

    /// Chance of botching each decision that needs execution or attention.
    #[must_use]
    pub const fn mistake_percent(self) -> u32 {
        match self {
            Self::Easy => 35,
            Self::Normal => 15,
            Self::Hard => 5,
        }
    }

    /// How often a hit is played for a Perfect Hit at all.
    #[must_use]
    pub const fn perfect_attempt_percent(self) -> u32 {
        match self {
            Self::Easy => 10,
            Self::Normal => 25,
            Self::Hard => 45,
        }
    }
}

/// Deterministic opponent: reads the simulation and returns the same inputs a human would send.
#[derive(Debug, Clone, PartialEq)]
pub struct AiBrain {
    level: AiLevel,
    rng: XorShift32,
    perception: PerceptionState,
    plan: PlanState,
    active_move: Option<MoveId>,
    execution: ExecutionState,
}

impl AiBrain {
    #[must_use]
    pub const fn new(level: AiLevel, seed: u32) -> Self {
        Self {
            level,
            rng: XorShift32::new(seed),
            perception: PerceptionState::new(),
            plan: PlanState::new(),
            active_move: None,
            execution: ExecutionState::new(),
        }
    }

    /// Forgets the fight but keeps the random sequence going, so rounds do not repeat themselves.
    pub fn reset(&mut self) {
        let rng = self.rng;
        *self = Self::new(self.level, 0);
        self.rng = rng;
    }

    /// Plays only while the round is live and starts every round with a clean memory.
    pub fn decide_in_match(
        &mut self,
        game: &MatchSimulation,
        slot: FighterSlot,
    ) -> PlayerInputFrame {
        if matches!(game.phase(), MatchPhase::Fighting { .. }) {
            self.decide(game.arena(), slot)
        } else {
            self.reset();
            PlayerInputFrame::NEUTRAL
        }
    }

    /// Returns the inputs for the next simulation tick. Call it once per tick.
    pub fn decide(&mut self, sim: &ArenaSimulation, slot: FighterSlot) -> PlayerInputFrame {
        let own = sim.fighter(slot);
        let physics = &sim.config().fighter;
        let seen = self
            .perception
            .observe(sim, slot, self.level.reaction_ticks());
        let distance = seen.distance_from(own.position);
        let opp_spec = fighter_spec(sim.fighter(slot.opponent()).archetype);
        let threat_distance = options::max_opener_reach(opp_spec, physics);
        scoring::watch_for_threats(
            &mut self.plan,
            &seen,
            distance,
            threat_distance,
            self.level,
            &mut self.rng,
        );
        self.plan.advance_intent_timer();

        if !matches!(own.action, ActionState::Attacking { .. }) {
            self.plan.move_plan = None;
            self.active_move = None;
        }
        if !matches!(own.action, ActionState::Casting { .. }) {
            self.execution.clear_cast();
        }
        let stunned = matches!(
            own.action,
            ActionState::Hitstun { .. }
                | ActionState::Guarding {
                    blockstun_ticks: 1..
                }
        );
        self.plan.sync_stun(stunned);

        let input = match own.action {
            ActionState::Locomotion(LocomotionState::GroundedFree)
            | ActionState::Guarding { blockstun_ticks: 0 } => {
                self.act_freely(own, seen, distance, physics)
            }
            ActionState::Guarding { .. } | ActionState::Hitstun { .. } => self.act_stunned(own),
            ActionState::Casting {
                move_id, progress, ..
            } => {
                let walk_forward = scoring::cast_walk_forward(!move_spec(move_id).has_strike());
                self.execution.play_cast(
                    walk_forward,
                    own.expected_boost(),
                    progress.power,
                    self.level,
                    &mut self.rng,
                )
            }
            ActionState::ChargingHeavy { charge_ticks, .. } => {
                self.execution.hold_charge(charge_ticks)
            }
            ActionState::Attacking {
                move_id,
                tick,
                contact,
                ..
            } => self.act_attacking(own, seen, distance, move_id, tick, contact, physics),
            ActionState::Locomotion(_)
            | ActionState::Vanish { .. }
            | ActionState::Knockdown { .. }
            | ActionState::KnockedOut => PlayerInputFrame::NEUTRAL,
        };
        self.execution.record_last(input);
        input
    }

    fn act_freely(
        &mut self,
        own: &FighterState,
        seen: Observation,
        distance: f32,
        physics: &FighterPhysicsConfig,
    ) -> PlayerInputFrame {
        let spec = fighter_spec(own.archetype);
        let options = options::list_options(
            spec,
            own.energy,
            ModifierTotals::from_active(own.effects()),
            physics,
            OptionContext::GroundedFree,
        );
        let situation = FreeSituation {
            seen,
            distance,
            profile: spec.ai,
            is_guarding: matches!(own.action, ActionState::Guarding { .. }),
            dash_ready: !self.execution.last_dashed(),
        };
        let order = scoring::decide_free_action(
            &mut self.plan,
            situation,
            &options,
            self.level,
            &mut self.rng,
        );
        self.execution.execute(
            order,
            spec.perfect_hit_charge.start,
            self.level,
            &mut self.rng,
        )
    }

    fn act_stunned(&mut self, own: &FighterState) -> PlayerInputFrame {
        let spec = fighter_spec(own.archetype);
        let cost = own.energy_cost(VANISH_ENERGY_COST);
        let can_vanish =
            own.can(Capability::Vanish) && own.energy >= cost && own.vanish_cooldown_ticks == 0;
        let is_guarding = matches!(own.action, ActionState::Guarding { .. });
        let order = scoring::decide_stun_action(
            &mut self.plan,
            is_guarding,
            can_vanish,
            spec.ai,
            self.level,
            &mut self.rng,
        );
        self.execution.execute(
            order,
            spec.perfect_hit_charge.start,
            self.level,
            &mut self.rng,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn act_attacking(
        &mut self,
        own: &FighterState,
        seen: Observation,
        distance: f32,
        move_id: MoveId,
        tick: u16,
        contact: AttackContact,
        physics: &FighterPhysicsConfig,
    ) -> PlayerInputFrame {
        if self.active_move != Some(move_id) || self.plan.move_plan.is_none() {
            let spec = move_spec(move_id);
            let wants_perfect =
                scoring::wants_perfect_hit(spec.can_perfect_hit, self.level, &mut self.rng);
            // The press is read one tick later, exactly on the first active tick.
            let perfect_tick = wants_perfect.then(|| {
                let target = spec
                    .first_strike_tick()
                    .map_or(spec.startup, |t| t.saturating_sub(1));
                execution::with_timing_error(target, self.level, &mut self.rng)
            });
            self.plan.move_plan = Some(scoring::plan_follow_up(
                perfect_tick,
                self.level,
                &mut self.rng,
            ));
            self.active_move = Some(move_id);
        }
        scoring::record_contact(&mut self.plan, contact);

        let perfect_due = self.plan.move_plan.is_some_and(|plan| {
            contact == AttackContact::Whiffed && plan.perfect_tick == Some(tick)
        });
        if perfect_due {
            if let Some(plan) = &mut self.plan.move_plan {
                plan.perfect_tick = None;
            }
            return execution::press_perfect_hit();
        }

        let follow_up_pending = self
            .plan
            .move_plan
            .is_some_and(|plan| plan.follow_up_pending);
        if follow_up_pending && !self.execution.last_pressed_light() {
            let spec = fighter_spec(own.archetype);
            let options = options::list_options(
                spec,
                own.energy,
                ModifierTotals::from_active(own.effects()),
                physics,
                OptionContext::Attacking {
                    move_id,
                    tick,
                    contact,
                },
            );
            let situation = ScoreSituation {
                seen,
                distance,
                in_combo: true,
                blocked_in_a_row: self.plan.blocked_in_a_row(),
            };
            if let Some(order) =
                scoring::choose_follow_up(&options, situation, spec.ai, self.level, &mut self.rng)
            {
                if let Some(plan) = &mut self.plan.move_plan {
                    plan.follow_up_pending = false;
                }
                return self.execution.execute(
                    order,
                    spec.perfect_hit_charge.start,
                    self.level,
                    &mut self.rng,
                );
            }
        }
        PlayerInputFrame::NEUTRAL
    }
}

#[cfg(test)]
mod tests;
