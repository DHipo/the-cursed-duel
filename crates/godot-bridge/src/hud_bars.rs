use combat_core::{
    DEFAULT_MAX_HP, FighterSlot, FighterState, MAX_ENERGY, MatchPhase, MatchSimulation,
    ROUND_TICKS, ROUNDS_TO_WIN, RoundEnd, RoundOutcome, SIMULATION_HZ,
};
use godot::builtin::Side;
use godot::classes::{CanvasLayer, ColorRect, Control, Label, Node};
use godot::global::HorizontalAlignment;
use godot::prelude::*;

const MARGIN: f32 = 16.0;
const BAR_WIDTH: f32 = 400.0;
const HEALTH_TOP: f32 = 12.0;
const HEALTH_HEIGHT: f32 = 22.0;
const ENERGY_TOP: f32 = 37.0;
const ENERGY_HEIGHT: f32 = 10.0;
const ROUNDS_TOP: f32 = 52.0;
const ROUND_SIZE: f32 = 16.0;
const ROUND_GAP: f32 = 6.0;
const CENTER_WIDTH: f32 = 320.0;

/// First free pixel row below the bars.
pub const HUD_BARS_BOTTOM: f32 = ROUNDS_TOP + ROUND_SIZE + 8.0;

const BACKGROUND: Color = Color::from_rgb(0.10, 0.11, 0.13);
const HEALTH: Color = Color::from_rgb(0.25, 0.80, 0.35);
const ENERGY: Color = Color::from_rgb(0.22, 0.74, 0.97);
const ROUND_EMPTY: Color = Color::from_rgb(0.35, 0.36, 0.40);
const ROUND_WON: Color = Color::from_rgb(0.98, 0.80, 0.15);

/// Screen edge a fighter's half of the HUD hangs from. The right side is mirrored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HudSide {
    Left,
    Right,
}

impl HudSide {
    /// Places a rectangle `inset` pixels away from this edge.
    fn place(self, control: &mut Gd<Control>, inset: f32, top: f32, width: f32, height: f32) {
        let (anchor, left) = match self {
            Self::Left => (0.0, inset),
            Self::Right => (1.0, -inset - width),
        };
        place(control, anchor, left, top, width, height);
    }
}

/// Fixed-height rectangle whose width follows a value; only touches Godot when the value changes.
struct Bar {
    fill: Gd<ColorRect>,
    side: HudSide,
    top: f32,
    height: f32,
    max: u16,
    shown: Option<u16>,
}

impl Bar {
    fn attach(
        canvas: &mut Gd<CanvasLayer>,
        side: HudSide,
        top: f32,
        height: f32,
        max: u16,
        color: Color,
    ) -> Self {
        let background = add_rect(canvas, BACKGROUND);
        side.place(&mut background.upcast(), MARGIN, top, BAR_WIDTH, height);
        Self {
            fill: add_rect(canvas, color),
            side,
            top,
            height,
            max,
            shown: None,
        }
    }

    fn show(&mut self, value: u16) {
        if self.shown == Some(value) {
            return;
        }
        self.shown = Some(value);
        self.side.place(
            &mut self.fill.clone().upcast(),
            MARGIN,
            self.top,
            bar_width(value, self.max, BAR_WIDTH),
            self.height,
        );
    }
}

struct FighterHud {
    health: Bar,
    energy: Bar,
    rounds: [Gd<ColorRect>; ROUNDS_TO_WIN as usize],
    shown_wins: Option<u8>,
}

impl FighterHud {
    fn attach(canvas: &mut Gd<CanvasLayer>, side: HudSide) -> Self {
        let mut inset = MARGIN;
        Self {
            health: Bar::attach(
                canvas,
                side,
                HEALTH_TOP,
                HEALTH_HEIGHT,
                DEFAULT_MAX_HP,
                HEALTH,
            ),
            energy: Bar::attach(canvas, side, ENERGY_TOP, ENERGY_HEIGHT, MAX_ENERGY, ENERGY),
            rounds: std::array::from_fn(|_| {
                let square = add_rect(canvas, ROUND_EMPTY);
                side.place(
                    &mut square.clone().upcast(),
                    inset,
                    ROUNDS_TOP,
                    ROUND_SIZE,
                    ROUND_SIZE,
                );
                inset += ROUND_SIZE + ROUND_GAP;
                square
            }),
            shown_wins: None,
        }
    }

    fn sync(&mut self, fighter: &FighterState, wins: u8) {
        self.health.show(fighter.hp);
        self.energy.show(fighter.energy);
        if self.shown_wins == Some(wins) {
            return;
        }
        self.shown_wins = Some(wins);
        for (index, square) in self.rounds.iter_mut().enumerate() {
            square.set_color(if index < usize::from(wins) {
                ROUND_WON
            } else {
                ROUND_EMPTY
            });
        }
    }
}

/// Development HUD: plain rectangles for health, energy, and rounds, plus clock and phase text.
pub struct HudBars {
    p1: FighterHud,
    p2: FighterHud,
    clock: Gd<Label>,
    announcement: Gd<Label>,
    shown_seconds: Option<u16>,
    shown_phase: String,
}

impl HudBars {
    pub fn build_and_attach(canvas: &mut Gd<CanvasLayer>) -> Self {
        Self {
            p1: FighterHud::attach(canvas, HudSide::Left),
            p2: FighterHud::attach(canvas, HudSide::Right),
            clock: add_centered_label(canvas, HEALTH_TOP - 6.0, 30),
            announcement: add_centered_label(canvas, HEALTH_TOP + 34.0, 22),
            shown_seconds: None,
            shown_phase: String::new(),
        }
    }

    pub fn sync(&mut self, game: &MatchSimulation) {
        let arena = game.arena();
        self.p1.sync(arena.p1(), game.wins(FighterSlot::P1));
        self.p2.sync(arena.p2(), game.wins(FighterSlot::P2));

        if let Some(seconds) = clock_seconds(game.phase())
            && self.shown_seconds != Some(seconds)
        {
            self.shown_seconds = Some(seconds);
            self.clock.set_text(&seconds.to_string());
        }
        let phase = phase_text(game.phase(), game.round_number());
        if self.shown_phase != phase {
            self.announcement.set_text(&phase);
            self.shown_phase = phase;
        }
    }
}

fn bar_width(value: u16, max: u16, full_width: f32) -> f32 {
    if max == 0 {
        return 0.0;
    }
    full_width * (f32::from(value) / f32::from(max)).min(1.0)
}

/// Seconds left, rounded up. `None` keeps the clock stopped where the knock-out left it.
fn clock_seconds(phase: MatchPhase) -> Option<u16> {
    let ticks = match phase {
        MatchPhase::Intro { .. } => ROUND_TICKS,
        MatchPhase::Fighting { ticks_left } => ticks_left,
        MatchPhase::RoundOver {
            end: RoundEnd::TimeUp,
            ..
        } => 0,
        MatchPhase::RoundOver {
            end: RoundEnd::KnockOut,
            ..
        }
        | MatchPhase::MatchOver { .. } => return None,
    };
    Some(ticks.div_ceil(SIMULATION_HZ))
}

fn phase_text(phase: MatchPhase, round_number: u8) -> String {
    match phase {
        MatchPhase::Intro { .. } => format!("ROUND {round_number}"),
        MatchPhase::Fighting { .. } => String::new(),
        MatchPhase::RoundOver { outcome, end, .. } => {
            let end = match end {
                RoundEnd::KnockOut => "KO",
                RoundEnd::TimeUp => "TIME UP",
            };
            let outcome = match outcome {
                RoundOutcome::Winner(slot) => slot_label(slot),
                RoundOutcome::Draw => "DRAW",
            };
            format!("{end} - {outcome}")
        }
        MatchPhase::MatchOver { winner } => format!("{} WINS - F4 REMATCH", slot_label(winner)),
    }
}

pub const fn slot_label(slot: FighterSlot) -> &'static str {
    match slot {
        FighterSlot::P1 => "P1",
        FighterSlot::P2 => "P2",
    }
}

fn add_rect(canvas: &mut Gd<CanvasLayer>, color: Color) -> Gd<ColorRect> {
    let mut rect = ColorRect::new_alloc();
    rect.set_color(color);
    canvas.add_child(&rect.clone().upcast::<Node>());
    rect
}

fn add_centered_label(canvas: &mut Gd<CanvasLayer>, top: f32, font_size: i32) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.set_horizontal_alignment(HorizontalAlignment::CENTER);
    label.add_theme_font_size_override("font_size", font_size);
    canvas.add_child(&label.clone().upcast::<Node>());
    place(
        &mut label.clone().upcast(),
        0.5,
        -CENTER_WIDTH * 0.5,
        top,
        CENTER_WIDTH,
        font_size as f32,
    );
    label
}

/// Positions a control relative to a horizontal anchor, so it follows window resizes.
fn place(control: &mut Gd<Control>, anchor: f32, left: f32, top: f32, width: f32, height: f32) {
    // Right goes first: Godot clamps a left anchor that would end up past the right one.
    control.set_anchor_and_offset(Side::RIGHT, anchor, left + width);
    control.set_anchor_and_offset(Side::LEFT, anchor, left);
    control.set_anchor_and_offset(Side::TOP, 0.0, top);
    control.set_anchor_and_offset(Side::BOTTOM, 0.0, top + height);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_width_is_proportional_and_never_overflows() {
        assert_eq!(bar_width(500, 1000, 400.0), 200.0);
        assert_eq!(bar_width(0, 1000, 400.0), 0.0);
        assert_eq!(bar_width(1200, 1000, 400.0), 400.0);
        assert_eq!(bar_width(5, 0, 400.0), 0.0);
    }

    #[test]
    fn phase_text_announces_each_phase() {
        let round_over = |outcome, end| MatchPhase::RoundOver {
            outcome,
            end,
            ticks_left: 1,
        };
        let cases = [
            (MatchPhase::Intro { ticks_left: 90 }, "ROUND 1"),
            (MatchPhase::Fighting { ticks_left: 90 }, ""),
            (
                round_over(RoundOutcome::Winner(FighterSlot::P2), RoundEnd::KnockOut),
                "KO - P2",
            ),
            (
                round_over(RoundOutcome::Winner(FighterSlot::P1), RoundEnd::TimeUp),
                "TIME UP - P1",
            ),
            (
                round_over(RoundOutcome::Draw, RoundEnd::KnockOut),
                "KO - DRAW",
            ),
            (
                round_over(RoundOutcome::Draw, RoundEnd::TimeUp),
                "TIME UP - DRAW",
            ),
            (
                MatchPhase::MatchOver {
                    winner: FighterSlot::P1,
                },
                "P1 WINS - F4 REMATCH",
            ),
        ];
        for (phase, expected) in cases {
            assert_eq!(phase_text(phase, 1), expected);
        }
    }

    #[test]
    fn clock_rounds_up_so_it_only_shows_zero_when_time_is_over() {
        let round_over = |end| MatchPhase::RoundOver {
            outcome: RoundOutcome::Draw,
            end,
            ticks_left: 1,
        };
        for (phase, expected) in [
            (MatchPhase::Intro { ticks_left: 5 }, Some(99)),
            (MatchPhase::Fighting { ticks_left: 5940 }, Some(99)),
            (MatchPhase::Fighting { ticks_left: 61 }, Some(2)),
            (MatchPhase::Fighting { ticks_left: 1 }, Some(1)),
            (round_over(RoundEnd::TimeUp), Some(0)),
            (round_over(RoundEnd::KnockOut), None),
        ] {
            assert_eq!(clock_seconds(phase), expected);
        }
    }
}
