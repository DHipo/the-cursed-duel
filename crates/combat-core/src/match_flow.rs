use crate::archetype::FighterArchetype;
use crate::arena::ArenaSimulation;
use crate::combat::CombatEvents;
use crate::input::{DualInputFrame, FighterSlot};

/// Rounds a fighter needs to take the match (best of 3).
pub const ROUNDS_TO_WIN: u8 = 2;

/// Length of a round (99 s at 60 Hz).
pub const ROUND_TICKS: u16 = 5940;

/// Frozen countdown before each round (1.5 s).
pub const INTRO_TICKS: u16 = 90;

/// Pause after a round ends, while the arena keeps simulating without inputs (2.5 s).
pub const ROUND_OVER_TICKS: u16 = 150;

/// Who took a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundOutcome {
    Winner(FighterSlot),
    /// Nobody scores and the round is replayed.
    Draw,
}

/// What ended a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundEnd {
    KnockOut,
    TimeUp,
}

/// Exhaustive match state machine. `ticks_left` always counts the current tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatchPhase {
    Intro {
        ticks_left: u16,
    },
    Fighting {
        ticks_left: u16,
    },
    RoundOver {
        outcome: RoundOutcome,
        end: RoundEnd,
        ticks_left: u16,
    },
    MatchOver {
        winner: FighterSlot,
    },
}

/// Rounds, clock, and score wrapped around an [`ArenaSimulation`], which only knows about combat.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchSimulation {
    arena: ArenaSimulation,
    phase: MatchPhase,
    round_number: u8,
    p1_wins: u8,
    p2_wins: u8,
}

impl MatchSimulation {
    #[must_use]
    pub fn new(p1: FighterArchetype, p2: FighterArchetype) -> Self {
        let mut arena = ArenaSimulation::default_duel();
        arena.set_archetypes(p1, p2);
        Self {
            arena,
            phase: MatchPhase::Intro {
                ticks_left: INTRO_TICKS,
            },
            round_number: 1,
            p1_wins: 0,
            p2_wins: 0,
        }
    }

    /// Advances the match by one fixed 60 Hz tick. Inputs only reach the arena while fighting.
    pub fn step(&mut self, inputs: DualInputFrame) -> CombatEvents {
        match self.phase {
            MatchPhase::Intro { ticks_left } => {
                self.phase = if ticks_left > 1 {
                    MatchPhase::Intro {
                        ticks_left: ticks_left - 1,
                    }
                } else {
                    MatchPhase::Fighting {
                        ticks_left: ROUND_TICKS,
                    }
                };
                CombatEvents::default()
            }
            MatchPhase::Fighting { ticks_left } => {
                let events = self.arena.step(inputs);
                self.phase = match self.round_result(ticks_left) {
                    Some((outcome, end)) => {
                        self.award(outcome);
                        MatchPhase::RoundOver {
                            outcome,
                            end,
                            ticks_left: ROUND_OVER_TICKS,
                        }
                    }
                    None => MatchPhase::Fighting {
                        ticks_left: ticks_left - 1,
                    },
                };
                events
            }
            MatchPhase::RoundOver {
                outcome,
                end,
                ticks_left,
            } => {
                let events = self.arena.step(DualInputFrame::NEUTRAL);
                if ticks_left > 1 {
                    self.phase = MatchPhase::RoundOver {
                        outcome,
                        end,
                        ticks_left: ticks_left - 1,
                    };
                } else {
                    self.leave_round(outcome);
                }
                events
            }
            MatchPhase::MatchOver { .. } => self.arena.step(DualInputFrame::NEUTRAL),
        }
    }

    /// Starts a rematch with the same fighters.
    pub fn restart(&mut self) {
        self.round_number = 1;
        self.p1_wins = 0;
        self.p2_wins = 0;
        self.start_round();
    }

    /// Changes the fighters and starts a new match.
    pub fn set_archetypes(&mut self, p1: FighterArchetype, p2: FighterArchetype) {
        self.arena.set_archetypes(p1, p2);
        self.restart();
    }

    #[must_use]
    pub const fn arena(&self) -> &ArenaSimulation {
        &self.arena
    }

    #[must_use]
    pub const fn phase(&self) -> MatchPhase {
        self.phase
    }

    /// Current round, starting at 1. Draws do not advance it.
    #[must_use]
    pub const fn round_number(&self) -> u8 {
        self.round_number
    }

    #[must_use]
    pub const fn wins(&self, slot: FighterSlot) -> u8 {
        match slot {
            FighterSlot::P1 => self.p1_wins,
            FighterSlot::P2 => self.p2_wins,
        }
    }

    /// Decides the round after the arena resolved the tick, looking at both fighters at once so
    /// neither port wins a tie. A knock-out on the last tick beats the clock.
    fn round_result(&self, ticks_left: u16) -> Option<(RoundOutcome, RoundEnd)> {
        let (p1, p2) = (self.arena.p1(), self.arena.p2());
        let end = if p1.is_knocked_out() || p2.is_knocked_out() {
            RoundEnd::KnockOut
        } else if ticks_left <= 1 {
            RoundEnd::TimeUp
        } else {
            return None;
        };
        let outcome = match p1.hp.cmp(&p2.hp) {
            core::cmp::Ordering::Greater => RoundOutcome::Winner(FighterSlot::P1),
            core::cmp::Ordering::Less => RoundOutcome::Winner(FighterSlot::P2),
            core::cmp::Ordering::Equal => RoundOutcome::Draw,
        };
        Some((outcome, end))
    }

    const fn award(&mut self, outcome: RoundOutcome) {
        match outcome {
            RoundOutcome::Winner(FighterSlot::P1) => self.p1_wins += 1,
            RoundOutcome::Winner(FighterSlot::P2) => self.p2_wins += 1,
            RoundOutcome::Draw => {}
        }
    }

    fn leave_round(&mut self, outcome: RoundOutcome) {
        match outcome {
            RoundOutcome::Winner(winner) if self.wins(winner) >= ROUNDS_TO_WIN => {
                self.phase = MatchPhase::MatchOver { winner };
            }
            RoundOutcome::Winner(_) => {
                self.round_number += 1;
                self.start_round();
            }
            RoundOutcome::Draw => self.start_round(),
        }
    }

    fn start_round(&mut self) {
        self.arena.reset();
        self.phase = MatchPhase::Intro {
            ticks_left: INTRO_TICKS,
        };
    }
}

#[cfg(test)]
mod tests;
