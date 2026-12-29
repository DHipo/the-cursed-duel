use crate::fighters::FighterStats;

/// Fixed capacity of simultaneous timed effects per fighter (zero heap allocation per tick).
///
/// Applying an effect that is already active refreshes its remaining time to the longer duration
/// without taking a new slot. When the list is full and a new effect is applied, the effect with
/// the fewest ticks left is replaced (earliest slot on ties).
pub const MAX_ACTIVE_EFFECTS: usize = 8;

/// Actions a timed effect can forbid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    Guard,
    Vanish,
    Techniques,
    Jump,
    Dash,
}

impl Capability {
    const fn bit(self) -> u8 {
        match self {
            Self::Guard => 1 << 0,
            Self::Vanish => 1 << 1,
            Self::Techniques => 1 << 2,
            Self::Jump => 1 << 3,
            Self::Dash => 1 << 4,
        }
    }
}

/// Percentage delta (`+30` = 30 % more, `-20` = 20 % less) or action lock carried by an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modifier {
    DamageDealt(i16),
    DamageTaken(i16),
    Speed(i16),
    EnergyGain(i16),
    EnergyCost(i16),
    Disable(Capability),
}

/// Immutable data of one timed effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectSpec {
    pub label: &'static str,
    pub duration_ticks: u16,
    pub modifiers: &'static [Modifier],
}

/// Momentum buff granted by landing a Perfect Hit.
pub static MOMENTUM: EffectSpec = EffectSpec {
    label: "IMPULSO",
    duration_ticks: 600,
    modifiers: &[Modifier::EnergyCost(-20), Modifier::EnergyGain(25)],
};

/// Two effects are the same when their specs share an address or have identical data.
#[inline]
#[must_use]
pub fn same_effect(a: &'static EffectSpec, b: &'static EffectSpec) -> bool {
    core::ptr::eq(a, b) || a == b
}

/// One timed effect currently active on a fighter.
#[derive(Debug, Clone, Copy, Eq)]
pub struct ActiveEffect {
    pub spec: &'static EffectSpec,
    pub ticks_left: u16,
}

impl PartialEq for ActiveEffect {
    fn eq(&self, other: &Self) -> bool {
        self.ticks_left == other.ticks_left && same_effect(self.spec, other.spec)
    }
}

/// Fixed-capacity list of active timed effects carried by a fighter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActiveEffects {
    items: [Option<ActiveEffect>; MAX_ACTIVE_EFFECTS],
    len: u8,
}

impl ActiveEffects {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            items: [None; MAX_ACTIVE_EFFECTS],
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

    pub fn iter(&self) -> impl Iterator<Item = ActiveEffect> + '_ {
        self.items[..self.len()].iter().copied().flatten()
    }

    #[must_use]
    pub fn ticks_left(&self, spec: &'static EffectSpec) -> Option<u16> {
        self.iter()
            .find(|e| same_effect(e.spec, spec))
            .map(|e| e.ticks_left)
    }

    /// Applies `spec` for `duration_ticks`, refreshing to the longer time if already active.
    /// Returns the evicted effect if the list was full and another entry had to be replaced.
    pub fn apply(
        &mut self,
        spec: &'static EffectSpec,
        duration_ticks: u16,
    ) -> Option<&'static EffectSpec> {
        if duration_ticks == 0 {
            return None;
        }
        let len = self.len();
        for slot in &mut self.items[..len] {
            if let Some(effect) = slot
                && same_effect(effect.spec, spec)
            {
                effect.ticks_left = effect.ticks_left.max(duration_ticks);
                return None;
            }
        }
        if len < MAX_ACTIVE_EFFECTS {
            self.items[len] = Some(ActiveEffect {
                spec,
                ticks_left: duration_ticks,
            });
            self.len += 1;
            return None;
        }
        let mut victim_idx = 0;
        let mut min_ticks = u16::MAX;
        for (i, slot) in self.items.iter().enumerate() {
            if let Some(effect) = slot
                && effect.ticks_left < min_ticks
            {
                min_ticks = effect.ticks_left;
                victim_idx = i;
            }
        }
        let evicted = self.items[victim_idx].map(|e| e.spec);
        self.items[victim_idx] = Some(ActiveEffect {
            spec,
            ticks_left: duration_ticks,
        });
        evicted
    }

    /// Decrements every active effect by one tick, removing expired ones and invoking `on_expired`.
    #[inline]
    pub fn tick(&mut self, mut on_expired: impl FnMut(&'static EffectSpec)) {
        if self.len == 0 {
            return;
        }
        let len = self.len();
        let mut write = 0;
        for read in 0..len {
            let Some(mut effect) = self.items[read] else {
                continue;
            };
            if effect.ticks_left <= 1 {
                on_expired(effect.spec);
            } else {
                effect.ticks_left -= 1;
                self.items[write] = Some(effect);
                write += 1;
            }
        }
        for slot in &mut self.items[write..len] {
            *slot = None;
        }
        self.len = write as u8;
    }
}

/// Combined modifier percentages and disabled capabilities from any slice or active effect list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModifierTotals {
    pub damage_dealt: i32,
    pub damage_taken: i32,
    pub speed: i32,
    pub energy_gain: i32,
    pub energy_cost: i32,
    disabled: u8,
}

impl ModifierTotals {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            damage_dealt: 0,
            damage_taken: 0,
            speed: 0,
            energy_gain: 0,
            energy_cost: 0,
            disabled: 0,
        }
    }

    pub const fn add_modifier(&mut self, modifier: Modifier) {
        match modifier {
            Modifier::DamageDealt(pct) => {
                self.damage_dealt = self.damage_dealt.saturating_add(pct as i32);
            }
            Modifier::DamageTaken(pct) => {
                self.damage_taken = self.damage_taken.saturating_add(pct as i32);
            }
            Modifier::Speed(pct) => {
                self.speed = self.speed.saturating_add(pct as i32);
            }
            Modifier::EnergyGain(pct) => {
                self.energy_gain = self.energy_gain.saturating_add(pct as i32);
            }
            Modifier::EnergyCost(pct) => {
                self.energy_cost = self.energy_cost.saturating_add(pct as i32);
            }
            Modifier::Disable(cap) => {
                self.disabled |= cap.bit();
            }
        }
    }

    pub fn add_slice(&mut self, modifiers: &[Modifier]) {
        for &modifier in modifiers {
            self.add_modifier(modifier);
        }
    }

    #[must_use]
    pub fn from_modifiers(modifiers: &[Modifier]) -> Self {
        let mut totals = Self::new();
        totals.add_slice(modifiers);
        totals
    }

    #[inline]
    #[must_use]
    pub fn from_active(effects: &ActiveEffects) -> Self {
        let mut totals = Self::new();
        if effects.is_empty() {
            return totals;
        }
        for active in effects.iter() {
            totals.add_slice(active.spec.modifiers);
        }
        totals
    }

    #[must_use]
    pub const fn can(&self, cap: Capability) -> bool {
        (self.disabled & cap.bit()) == 0
    }

    #[must_use]
    pub const fn outgoing_damage_percent(&self, stats: FighterStats) -> i32 {
        (stats.damage_percent as i32).saturating_add(self.damage_dealt)
    }

    #[must_use]
    pub const fn outgoing_damage(&self, stats: FighterStats, base: u16) -> u16 {
        apply_percent(base, self.outgoing_damage_percent(stats))
    }

    #[must_use]
    pub const fn incoming_damage(&self, base: u16) -> u16 {
        apply_percent(base, 100_i32.saturating_add(self.damage_taken))
    }

    #[must_use]
    pub const fn energy_cost(&self, base: u16) -> u16 {
        apply_percent(base, 100_i32.saturating_add(self.energy_cost))
    }

    #[must_use]
    pub const fn energy_gain(&self, base: u16) -> u16 {
        apply_percent(base, 100_i32.saturating_add(self.energy_gain))
    }

    #[must_use]
    pub const fn speed_scale(&self, stats: FighterStats) -> f32 {
        let percent = (stats.speed_percent as i32).saturating_add(self.speed);
        if percent <= 0 {
            0.0
        } else {
            percent as f32 / 100.0
        }
    }
}

/// Applies an integer percentage (`100` = unchanged) to `base`, clamping to `0..=u16::MAX`.
#[must_use]
pub const fn apply_percent(base: u16, percent: i32) -> u16 {
    if percent <= 0 {
        return 0;
    }
    let scaled = (base as u64).saturating_mul(percent as u64) / 100;
    if scaled > u16::MAX as u64 {
        u16::MAX
    } else {
        scaled as u16
    }
}

#[cfg(test)]
mod tests;
