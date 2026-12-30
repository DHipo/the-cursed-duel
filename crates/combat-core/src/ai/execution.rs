use crate::casting::{BoostKeys, CastPower};
use crate::input::{LockOnMoveInput, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::moves::{CancelTrigger, HEAVY_FULL_CHARGE_TICKS, TechniqueRoute};

use super::AiLevel;
use super::options::OptionInput;
use super::rng::XorShift32;
use super::scoring::ActionOrder;

/// Mechanical input state: held charge goals, cast boost tracking, and edge detection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ExecutionState {
    charge_goal: u16,
    boost_stage_played: Option<CastPower>,
    last: PlayerInputFrame,
}

impl ExecutionState {
    #[must_use]
    pub(super) const fn new() -> Self {
        Self {
            charge_goal: 0,
            boost_stage_played: None,
            last: PlayerInputFrame::NEUTRAL,
        }
    }

    pub(super) const fn clear_cast(&mut self) {
        self.boost_stage_played = None;
    }

    pub(super) const fn record_last(&mut self, input: PlayerInputFrame) {
        self.last = input;
    }

    #[must_use]
    pub(super) const fn last_dashed(&self) -> bool {
        self.last.dash_just_pressed
    }

    #[must_use]
    pub(super) const fn last_pressed_light(&self) -> bool {
        self.last.light_just_pressed
    }

    /// Converts a chosen [`ActionOrder`] into a single tick's [`PlayerInputFrame`].
    pub(super) fn execute(
        &mut self,
        order: ActionOrder,
        perfect_charge_tick: u16,
        level: AiLevel,
        rng: &mut XorShift32,
    ) -> PlayerInputFrame {
        match order {
            ActionOrder::Neutral => PlayerInputFrame::NEUTRAL,
            ActionOrder::Guard => PlayerInputFrame {
                guard_down: true,
                guard_just_pressed: !self.last.guard_down,
                ..PlayerInputFrame::NEUTRAL
            },
            ActionOrder::DashForward => press(ButtonMask::DASH, RelDir::Neutral),
            ActionOrder::Backstep => press(ButtonMask::DASH, RelDir::Away),
            ActionOrder::Walk { forward, strafe } => walk(forward, strafe),
            ActionOrder::Press(input) => {
                self.charge_goal = 0;
                press_option(input)
            }
            ActionOrder::Charge { input, aim_perfect } => {
                self.charge_goal = if aim_perfect {
                    with_timing_error(perfect_charge_tick, level, rng)
                } else {
                    HEAVY_FULL_CHARGE_TICKS
                };
                press_option(input)
            }
            ActionOrder::Vanish => PlayerInputFrame {
                guard_down: true,
                dash_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            ActionOrder::HoldGuard(guard_down) => PlayerInputFrame {
                guard_down,
                ..PlayerInputFrame::NEUTRAL
            },
        }
    }

    /// Holds Heavy until the scheduled charge target is reached.
    #[must_use]
    pub(super) const fn hold_charge(&self, charge_ticks: u16) -> PlayerInputFrame {
        PlayerInputFrame {
            heavy_down: charge_ticks < self.charge_goal,
            ..PlayerInputFrame::NEUTRAL
        }
    }

    /// Walks while casting and presses each boost stage once, subject to execution mistakes.
    pub(super) fn play_cast(
        &mut self,
        walk_forward: f32,
        expected_boost: Option<BoostKeys>,
        power: CastPower,
        level: AiLevel,
        rng: &mut XorShift32,
    ) -> PlayerInputFrame {
        let mut input = walk(walk_forward, 0.0);
        if let Some(key) = expected_boost
            && self.boost_stage_played != Some(power)
        {
            self.boost_stage_played = Some(power);
            input.boost_just_pressed = if !rng.percent(level.mistake_percent()) {
                key
            } else if rng.percent(50) {
                wrong_boost(key)
            } else {
                BoostKeys::NONE
            };
        }
        input
    }
}

/// Presses the timed Perfect Hit follow-up input.
#[must_use]
pub(super) fn press_perfect_hit() -> PlayerInputFrame {
    press(ButtonMask::LIGHT, RelDir::Neutral)
}

/// Shifts a timed press by one to three ticks when the execution fails.
pub(super) const fn with_timing_error(ticks: u16, level: AiLevel, rng: &mut XorShift32) -> u16 {
    if !rng.percent(level.mistake_percent()) {
        return ticks;
    }
    let error = rng.range(1, 3);
    if rng.percent(50) {
        ticks.saturating_add(error)
    } else {
        ticks.saturating_sub(error)
    }
}

fn walk(forward: f32, strafe: f32) -> PlayerInputFrame {
    PlayerInputFrame {
        movement: LockOnMoveInput { forward, strafe },
        ..PlayerInputFrame::NEUTRAL
    }
}

fn press(button: ButtonMask, dir: RelDir) -> PlayerInputFrame {
    let (forward, strafe) = match dir {
        RelDir::Neutral => (0.0, 0.0),
        RelDir::Toward => (1.0, 0.0),
        RelDir::Away => (-1.0, 0.0),
        RelDir::Left => (0.0, -1.0),
        RelDir::Right => (0.0, 1.0),
    };
    let heavy = button.contains(ButtonMask::HEAVY);
    let guard = button.contains(ButtonMask::GUARD);
    PlayerInputFrame {
        light_just_pressed: button.contains(ButtonMask::LIGHT),
        heavy_just_pressed: heavy,
        heavy_down: heavy,
        guard_just_pressed: guard,
        guard_down: guard,
        dash_just_pressed: button.contains(ButtonMask::DASH),
        jump_just_pressed: button.contains(ButtonMask::JUMP),
        ..walk(forward, strafe)
    }
}

fn press_option(input: OptionInput) -> PlayerInputFrame {
    match input {
        OptionInput::Trigger(trigger) => press_trigger(trigger),
        OptionInput::Technique(route) => press_technique(route),
    }
}

fn press_trigger(trigger: CancelTrigger) -> PlayerInputFrame {
    match trigger {
        CancelTrigger::DirButton(dir, button) => press(button, dir),
        CancelTrigger::AnyButton(button) => press(button, RelDir::Neutral),
    }
}

fn press_technique(route: TechniqueRoute) -> PlayerInputFrame {
    PlayerInputFrame {
        technique_down: true,
        ..press(route.button, route.direction.unwrap_or(RelDir::Neutral))
    }
}

fn wrong_boost(expected: BoostKeys) -> BoostKeys {
    if expected == BoostKeys::NEAR_A {
        BoostKeys::NEAR_B
    } else {
        BoostKeys::NEAR_A
    }
}
