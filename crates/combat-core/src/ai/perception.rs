use glam::{Vec2, Vec3};

use crate::arena::ArenaSimulation;
use crate::combat::ActionState;
use crate::input::FighterSlot;
use crate::locomotion::LocomotionState;
use crate::moves::move_spec;

/// Ticks of remembered observations; must exceed the slowest reaction.
const HISTORY_LEN: usize = 32;

/// What the AI knows about its opponent on one tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Observation {
    pub opponent_position: Vec3,
    pub opponent_attacking: bool,
    pub opponent_recovering: bool,
    pub opponent_casting: bool,
    pub opponent_guarding: bool,
    pub opponent_down: bool,
    pub incoming_projectile: bool,
}

impl Observation {
    fn capture(sim: &ArenaSimulation, slot: FighterSlot) -> Self {
        let own = sim.fighter(slot);
        let opponent = sim.fighter(slot.opponent());
        let (opponent_attacking, attack_recovering) = match opponent.action {
            ActionState::Attacking { move_id, tick, .. } => {
                let spec = move_spec(move_id);
                let recovering = spec.is_recovery(tick);
                (spec.melee().is_some() && !recovering, recovering)
            }
            _ => (false, false),
        };
        let opponent_recovering = attack_recovering
            || matches!(
                opponent.action,
                ActionState::Locomotion(LocomotionState::DashRecovery { .. })
            );
        Self {
            opponent_position: opponent.position,
            opponent_attacking,
            opponent_recovering,
            opponent_casting: match opponent.action {
                ActionState::Casting { .. } => true,
                ActionState::Attacking { move_id, tick, .. } => {
                    let spec = move_spec(move_id);
                    spec.spawns_projectile().is_some() && !spec.is_recovery(tick)
                }
                _ => false,
            },
            opponent_guarding: matches!(opponent.action, ActionState::Guarding { .. }),
            opponent_down: opponent.is_invulnerable(),
            incoming_projectile: sim.projectiles().iter().any(|projectile| {
                projectile.owner != slot
                    && projectile.velocity.dot(own.position - projectile.position) > 0.0
            }),
        }
    }

    /// Knows where the opponent stands but not what they are doing.
    pub(super) const fn unaware(opponent_position: Vec3) -> Self {
        Self {
            opponent_position,
            opponent_attacking: false,
            opponent_recovering: false,
            opponent_casting: false,
            opponent_guarding: false,
            opponent_down: false,
            incoming_projectile: false,
        }
    }

    /// Whether the opponent is open to a slow, high-reward punish.
    #[must_use]
    pub(super) const fn opponent_vulnerable(&self) -> bool {
        self.opponent_recovering || self.opponent_casting || self.opponent_down
    }

    /// Distance from where the AI is now to where it last saw its opponent.
    #[must_use]
    pub(super) fn distance_from(&self, position: Vec3) -> f32 {
        let delta = self.opponent_position - position;
        Vec2::new(delta.x, delta.z).length()
    }
}

/// Ring buffer of past ticks enforcing reaction delay.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PerceptionState {
    history: [Option<Observation>; HISTORY_LEN],
    cursor: usize,
}

impl PerceptionState {
    #[must_use]
    pub(super) const fn new() -> Self {
        Self {
            history: [None; HISTORY_LEN],
            cursor: 0,
        }
    }

    /// Stores this tick and returns what the AI is only now becoming aware of.
    pub(super) fn observe(
        &mut self,
        sim: &ArenaSimulation,
        slot: FighterSlot,
        reaction_ticks: u16,
    ) -> Observation {
        let now = Observation::capture(sim, slot);
        self.history[self.cursor] = Some(now);
        let delay = usize::from(reaction_ticks);
        let seen = self.history[(self.cursor + HISTORY_LEN - delay) % HISTORY_LEN];
        self.cursor = (self.cursor + 1) % HISTORY_LEN;
        seen.unwrap_or_else(|| Observation::unaware(now.opponent_position))
    }
}
