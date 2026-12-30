use crate::combat::HitstunKind;
use crate::effects::EffectSpec;
use crate::input::FighterSlot;

/// Fixed capacity of simultaneous delayed impacts planted on one fighter.
pub const MAX_PLANTED_IMPACTS: usize = 4;

/// How an unguarded target reacts to a clean hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reaction {
    /// Positive `push` pushes away from the attacker; negative `push` pulls toward them.
    Stun {
        kind: HitstunKind,
        ticks: u16,
        push: f32,
        lift: f32,
    },
    Knockdown {
        ticks: u16,
    },
}

/// Which fighter receives a consequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Caster,
    Rival,
}

/// Side effect applied after a clean hit (or directly by a ritual).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Consequence {
    Apply(Target, &'static EffectSpec),
    /// Delayed impact planted on the rival.
    Plant {
        after: u16,
        impact: &'static Impact,
    },
    /// Raw energy change, not scaled by modifiers, clamped to `0..=max_energy`.
    Energy(Target, i16),
}

impl Consequence {
    /// Fighter whose state this consequence changes.
    #[must_use]
    pub const fn target(self) -> Target {
        match self {
            Self::Apply(target, _) | Self::Energy(target, _) => target,
            Self::Plant { .. } => Target::Rival,
        }
    }
}

/// What happens when an attack, projectile, or planted detonation connects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Impact {
    pub damage: u16,
    /// Dealt through a guard; never scaled by cast power.
    pub block_damage: u16,
    pub hitstop: u16,
    pub blockstun: u16,
    /// Scaled energy gain for the attacker on a clean hit.
    pub energy_on_hit: u16,
    pub breaks_guard: bool,
    pub reaction: Reaction,
    /// Applied only after a clean hit: not blocked, vanished, or absorbed by armor.
    pub then: &'static [Consequence],
    /// Replaces the whole impact when the strike was fully charged.
    pub when_charged: Option<&'static Impact>,
}

impl Impact {
    pub const DEFAULT: Self = Self {
        damage: 0,
        block_damage: 0,
        hitstop: 0,
        blockstun: 0,
        energy_on_hit: 0,
        breaks_guard: false,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 0,
            push: 0.0,
            lift: 0.0,
        },
        then: &[],
        when_charged: None,
    };
}

/// Delayed impact waiting to detonate on a fighter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlantedImpact {
    pub attacker: FighterSlot,
    pub ticks_left: u16,
    pub impact: &'static Impact,
    /// Outgoing damage already scaled when planted by the attacker's modifiers and cast power.
    pub damage: u16,
}

/// Fixed-capacity list of delayed impacts planted on a fighter (zero heap allocation per tick).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlantedImpacts {
    items: [Option<PlantedImpact>; MAX_PLANTED_IMPACTS],
    len: u8,
}

impl PlantedImpacts {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: [None; MAX_PLANTED_IMPACTS],
            len: 0,
        }
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub const fn clear(&mut self) {
        self.items = [None; MAX_PLANTED_IMPACTS];
        self.len = 0;
    }

    pub fn iter(&self) -> impl Iterator<Item = PlantedImpact> + '_ {
        self.items[..self.len()].iter().copied().flatten()
    }

    /// Plants a delayed impact; when full, replaces the one closest to detonating.
    pub fn plant(&mut self, entry: PlantedImpact) {
        let len = self.len();
        if len < MAX_PLANTED_IMPACTS {
            self.items[len] = Some(entry);
            self.len += 1;
            return;
        }
        let mut victim_idx = 0;
        let mut min_ticks = u16::MAX;
        for (i, slot) in self.items[..len].iter().enumerate() {
            if let Some(planted) = slot
                && planted.ticks_left < min_ticks
            {
                min_ticks = planted.ticks_left;
                victim_idx = i;
            }
        }
        self.items[victim_idx] = Some(entry);
    }

    /// Advances all planted timers by one tick, returning those due to detonate now.
    pub(crate) fn take_due(&mut self) -> ([Option<PlantedImpact>; MAX_PLANTED_IMPACTS], usize) {
        let mut due = [None; MAX_PLANTED_IMPACTS];
        if self.len == 0 {
            return (due, 0);
        }
        let len = self.len();
        let mut due_len = 0;
        let mut write = 0;
        for read in 0..len {
            let Some(mut entry) = self.items[read] else {
                continue;
            };
            if entry.ticks_left <= 1 {
                due[due_len] = Some(entry);
                due_len += 1;
            } else {
                entry.ticks_left -= 1;
                self.items[write] = Some(entry);
                write += 1;
            }
        }
        for slot in &mut self.items[write..len] {
            *slot = None;
        }
        self.len = write as u8;
        (due, due_len)
    }
}
