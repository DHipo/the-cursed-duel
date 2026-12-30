use crate::fighters::FighterArchetype;
use crate::input::FighterSlot;

/// One player's menu presses on a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectInput {
    pub previous: bool,
    pub next: bool,
    pub confirm: bool,
    pub back: bool,
}

/// Who chooses the second fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SelectControl {
    /// P1 chooses its own fighter and then its rival.
    #[default]
    P1ChoosesBoth,
    /// Each player chooses at the same time.
    EachPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SlotChoice {
    cursor: usize,
    confirmed: bool,
}

impl SlotChoice {
    const fn apply(&mut self, input: SelectInput) {
        if input.back {
            self.confirmed = false;
        } else if !self.confirmed {
            let len = FighterArchetype::ALL.len();
            match (input.previous, input.next) {
                (true, false) => self.cursor = (self.cursor + len - 1) % len,
                (false, true) => self.cursor = (self.cursor + 1) % len,
                _ => {}
            }
            self.confirmed = input.confirm;
        }
    }
}

/// Fighter selection before a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FighterSelect {
    control: SelectControl,
    p1: SlotChoice,
    p2: SlotChoice,
}

impl FighterSelect {
    /// Starts with the cursors on the given fighters and nothing confirmed.
    #[must_use]
    pub fn new(control: SelectControl, p1: FighterArchetype, p2: FighterArchetype) -> Self {
        let on = |fighter| SlotChoice {
            cursor: FighterArchetype::ALL
                .iter()
                .position(|&other| other == fighter)
                .unwrap_or(0),
            confirmed: false,
        };
        Self {
            control,
            p1: on(p1),
            p2: on(p2),
        }
    }

    /// Changes who chooses, keeping what was already chosen.
    pub const fn set_control(&mut self, control: SelectControl) {
        self.control = control;
    }

    /// Applies one tick of presses. When P1 chooses both sides, P2's presses are ignored.
    pub fn step(&mut self, p1: SelectInput, p2: SelectInput) {
        match self.control {
            SelectControl::EachPlayer => {
                self.p1.apply(p1);
                self.p2.apply(p2);
            }
            // With the rival still open, going back returns to P1's own fighter.
            SelectControl::P1ChoosesBoth
                if self.p1.confirmed && (self.p2.confirmed || !p1.back) =>
            {
                self.p2.apply(p1);
            }
            SelectControl::P1ChoosesBoth => self.p1.apply(p1),
        }
    }

    /// The fighter under a side's cursor.
    #[must_use]
    pub const fn highlighted(&self, slot: FighterSlot) -> FighterArchetype {
        FighterArchetype::ALL[self.choice(slot).cursor]
    }

    #[must_use]
    pub const fn is_confirmed(&self, slot: FighterSlot) -> bool {
        self.choice(slot).confirmed
    }

    /// Whether someone can move this side's cursor right now.
    #[must_use]
    pub const fn is_choosing(&self, slot: FighterSlot) -> bool {
        let waits_for_p1 = matches!(self.control, SelectControl::P1ChoosesBoth)
            && matches!(slot, FighterSlot::P2)
            && !self.p1.confirmed;
        !self.is_confirmed(slot) && !waits_for_p1
    }

    /// Both fighters, once both sides are confirmed.
    #[must_use]
    pub const fn picks(&self) -> Option<(FighterArchetype, FighterArchetype)> {
        if self.p1.confirmed && self.p2.confirmed {
            Some((
                self.highlighted(FighterSlot::P1),
                self.highlighted(FighterSlot::P2),
            ))
        } else {
            None
        }
    }

    const fn choice(&self, slot: FighterSlot) -> SlotChoice {
        match slot {
            FighterSlot::P1 => self.p1,
            FighterSlot::P2 => self.p2,
        }
    }
}
