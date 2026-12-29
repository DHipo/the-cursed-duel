//! Pure fight-screen view model and simulated-tick tracker (zero Godot dependencies).

use combat_core::{
    ActionState, BOOST_WINDOWS, CastPower, CombatEvent, CombatEvents, EffectId, FighterArchetype,
    FighterSlot, FighterState, MAX_ACTIVE_EFFECTS, MatchPhase, MatchSimulation, ROUND_TICKS,
    RoundEnd, RoundOutcome, SIMULATION_HZ,
};

use crate::input_poller::{P2ControlMode, boost_key_label};

/// Duration of `"¡PELEEN!"` at the start of fighting (45 ticks = 0.75 s).
pub const FIGHT_BANNER_TICKS: u16 = 45;
/// Simulated ticks a finished combo stays visible (1 s).
pub const COMBO_LINGER_TICKS: u16 = SIMULATION_HZ;
/// Simulated ticks a callout stays visible (1 s).
pub const CALLOUT_TICKS: u16 = SIMULATION_HZ;
/// Simulated ticks a function-key notice stays visible (2 s).
pub const NOTICE_TICKS: u16 = SIMULATION_HZ * 2;

/// One active timed effect formatted to tenths of a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectModel {
    pub id: EffectId,
    pub tenths_left: u16,
}

/// Visual state of one key in a casting boost sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoostKeyState {
    Waiting,
    Active,
    Pressed,
    Missed,
}

/// One key badge inside the casting boost prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoostKeyModel {
    pub label: &'static str,
    pub state: BoostKeyState,
}

/// Two-key boost prompt shown while a human-controlled fighter is casting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoostPromptModel {
    pub keys: [BoostKeyModel; 2],
}

/// Per-side callouts ordered from lowest to highest priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CalloutKind {
    InsufficientEnergy,
    BoostMissed,
    TechniqueBoosted,
    FullPower,
    Vanish,
    WallSlam,
    GuardBroken,
    CriticalFlash,
}

/// Winner of a completed round for announcement display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundWinner {
    Fighter {
        slot: FighterSlot,
        archetype: FighterArchetype,
    },
    Draw,
}

/// Centre announcement state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnouncementModel {
    Paused,
    RoundIntro(u8),
    Fight,
    RoundOver {
        end: RoundEnd,
        winner: RoundWinner,
    },
    MatchOver {
        slot: FighterSlot,
        archetype: FighterArchetype,
    },
}

/// Function-key status change shown briefly along the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    P2Mode(P2ControlMode),
    MatchRestarted,
    LabVisibility(bool),
}

/// Complete view model for one fighter panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FighterHudModel {
    pub slot: FighterSlot,
    pub name: &'static str,
    pub hp: u16,
    pub max_hp: u16,
    pub low_health: bool,
    pub energy: u16,
    pub max_energy: u16,
    pub full_energy: bool,
    pub round_wins: u8,
    effects: [Option<EffectModel>; MAX_ACTIVE_EFFECTS],
    effect_count: usize,
    pub combo_hits: Option<u16>,
    pub callout: Option<CalloutKind>,
    pub boost_prompt: Option<BoostPromptModel>,
}

impl FighterHudModel {
    pub fn effects(&self) -> impl Iterator<Item = EffectModel> + '_ {
        self.effects[..self.effect_count].iter().copied().flatten()
    }
}

/// Complete view model for the fight screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudModel {
    pub p1: FighterHudModel,
    pub p2: FighterHudModel,
    pub clock_seconds: u16,
    pub announcement: Option<AnnouncementModel>,
    pub notice: Option<NoticeKind>,
}

#[derive(Debug, Clone, Copy, Default)]
struct ComboMemory {
    active_hits: u16,
    shown_hits: u16,
    linger_ticks: u16,
}

impl ComboMemory {
    fn reset(&mut self) {
        self.active_hits = 0;
        self.shown_hits = 0;
        self.linger_ticks = 0;
    }

    fn tick_linger(&mut self) {
        if self.linger_ticks > 0 {
            self.linger_ticks -= 1;
            if self.linger_ticks == 0 {
                self.shown_hits = 0;
            }
        }
    }

    fn record_hit(&mut self) {
        self.active_hits = self.active_hits.saturating_add(1);
        self.linger_ticks = 0;
        self.shown_hits = if self.active_hits >= 2 {
            self.active_hits
        } else {
            0
        };
    }

    fn end_if_active(&mut self) {
        if self.active_hits == 0 {
            return;
        }
        if self.active_hits >= 2 {
            self.shown_hits = self.active_hits;
            self.linger_ticks = COMBO_LINGER_TICKS;
        }
        self.active_hits = 0;
    }

    const fn displayed(self) -> Option<u16> {
        if self.active_hits >= 2 {
            Some(self.active_hits)
        } else if self.linger_ticks > 0 && self.shown_hits >= 2 {
            Some(self.shown_hits)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct CalloutMemory {
    kind: Option<CalloutKind>,
    ticks_left: u16,
}

impl CalloutMemory {
    fn reset(&mut self) {
        self.kind = None;
        self.ticks_left = 0;
    }

    fn tick(&mut self) {
        if self.ticks_left > 0 {
            self.ticks_left -= 1;
            if self.ticks_left == 0 {
                self.kind = None;
            }
        }
    }

    fn raise(&mut self, incoming: CalloutKind) {
        let should_replace = match self.kind {
            Some(current) if self.ticks_left > 0 => incoming >= current,
            _ => true,
        };
        if should_replace {
            self.kind = Some(incoming);
            self.ticks_left = CALLOUT_TICKS;
        }
    }

    const fn active(self) -> Option<CalloutKind> {
        if self.ticks_left > 0 { self.kind } else { None }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct SideMemory {
    combo: ComboMemory,
    callout: CalloutMemory,
}

impl SideMemory {
    fn reset(&mut self) {
        self.combo.reset();
        self.callout.reset();
    }
}

/// Pure memory owned by the HUD across simulated ticks.
#[derive(Debug, Clone)]
pub struct HudTracker {
    sides: [SideMemory; 2],
    notice: Option<NoticeKind>,
    notice_ticks: u16,
    last_clock_seconds: u16,
    last_round: u8,
    last_was_intro: bool,
}

impl Default for HudTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl HudTracker {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            sides: [SideMemory {
                combo: ComboMemory {
                    active_hits: 0,
                    shown_hits: 0,
                    linger_ticks: 0,
                },
                callout: CalloutMemory {
                    kind: None,
                    ticks_left: 0,
                },
            }; 2],
            notice: None,
            notice_ticks: 0,
            last_clock_seconds: ROUND_TICKS.div_ceil(SIMULATION_HZ),
            last_round: 1,
            last_was_intro: true,
        }
    }

    /// Clears round/match memory on explicit rematch or matchup change without hiding notices.
    pub fn on_reset(&mut self) {
        self.sides[0].reset();
        self.sides[1].reset();
        self.last_clock_seconds = ROUND_TICKS.div_ceil(SIMULATION_HZ);
        self.last_round = 1;
        self.last_was_intro = true;
    }

    pub fn show_notice(&mut self, notice: NoticeKind) {
        self.notice = Some(notice);
        self.notice_ticks = NOTICE_TICKS;
    }

    /// Advances HUD timers and records events for one simulated 60 Hz tick.
    pub fn on_tick(&mut self, game: &MatchSimulation, events: CombatEvents) {
        let is_intro = matches!(game.phase(), MatchPhase::Intro { .. });
        let round = game.round_number();
        if round != self.last_round || (is_intro && !self.last_was_intro) {
            self.sides[0].reset();
            self.sides[1].reset();
        }
        self.last_round = round;
        self.last_was_intro = is_intro;

        if let Some(secs) = clock_seconds(game.phase()) {
            self.last_clock_seconds = secs;
        }

        if self.notice_ticks > 0 {
            self.notice_ticks -= 1;
            if self.notice_ticks == 0 {
                self.notice = None;
            }
        }

        for side in &mut self.sides {
            side.callout.tick();
            side.combo.tick_linger();
        }

        for event in events.iter() {
            self.record_event(event);
        }

        let arena = game.arena();
        if !matches!(arena.p2().action, ActionState::Hitstun { .. }) {
            self.sides[slot_index(FighterSlot::P1)]
                .combo
                .end_if_active();
        }
        if !matches!(arena.p1().action, ActionState::Hitstun { .. }) {
            self.sides[slot_index(FighterSlot::P2)]
                .combo
                .end_if_active();
        }
    }

    fn record_event(&mut self, event: CombatEvent) {
        match event {
            CombatEvent::HitLanded {
                attacker,
                defender,
                guard_broken,
                ..
            } => {
                self.sides[slot_index(attacker)].combo.record_hit();
                if guard_broken {
                    self.sides[slot_index(defender)]
                        .callout
                        .raise(CalloutKind::GuardBroken);
                }
            }
            CombatEvent::CriticalFlash { attacker, .. } => {
                self.sides[slot_index(attacker)].combo.record_hit();
                self.sides[slot_index(attacker)]
                    .callout
                    .raise(CalloutKind::CriticalFlash);
            }
            CombatEvent::DelayedDetonation {
                attacker,
                blocked: false,
                ..
            } => {
                self.sides[slot_index(attacker)].combo.record_hit();
            }
            CombatEvent::InsufficientEnergy { fighter, .. } => {
                self.sides[slot_index(fighter)]
                    .callout
                    .raise(CalloutKind::InsufficientEnergy);
            }
            CombatEvent::CastBoosted { caster, power } => {
                let kind = match power {
                    CastPower::Base => return,
                    CastPower::Boosted => CalloutKind::TechniqueBoosted,
                    CastPower::Full => CalloutKind::FullPower,
                };
                self.sides[slot_index(caster)].callout.raise(kind);
            }
            CombatEvent::BoostMissed { caster } => {
                self.sides[slot_index(caster)]
                    .callout
                    .raise(CalloutKind::BoostMissed);
            }
            CombatEvent::Vanished { defender, .. } => {
                self.sides[slot_index(defender)]
                    .callout
                    .raise(CalloutKind::Vanish);
            }
            CombatEvent::WallSlam { victim, .. } => {
                self.sides[slot_index(victim)]
                    .callout
                    .raise(CalloutKind::WallSlam);
            }
            CombatEvent::MoveStarted { .. }
            | CombatEvent::TechniqueUsed { .. }
            | CombatEvent::DelayedDetonation { blocked: true, .. }
            | CombatEvent::AttackBlocked { .. }
            | CombatEvent::Clashed => {}
        }
    }

    #[must_use]
    pub fn model(&self, game: &MatchSimulation, paused: bool, p2_mode: P2ControlMode) -> HudModel {
        let arena = game.arena();
        let p1_state = arena.p1();
        let p2_state = arena.p2();

        HudModel {
            p1: build_fighter_model(
                FighterSlot::P1,
                p1_state,
                game.wins(FighterSlot::P1),
                self.sides[slot_index(FighterSlot::P1)],
                true,
            ),
            p2: build_fighter_model(
                FighterSlot::P2,
                p2_state,
                game.wins(FighterSlot::P2),
                self.sides[slot_index(FighterSlot::P2)],
                p2_mode.is_human(),
            ),
            clock_seconds: clock_seconds(game.phase()).unwrap_or(self.last_clock_seconds),
            announcement: announcement_for(
                game.phase(),
                game.round_number(),
                p1_state.archetype,
                p2_state.archetype,
                paused,
            ),
            notice: if self.notice_ticks > 0 {
                self.notice
            } else {
                None
            },
        }
    }
}

const fn slot_index(slot: FighterSlot) -> usize {
    match slot {
        FighterSlot::P1 => 0,
        FighterSlot::P2 => 1,
    }
}

fn build_fighter_model(
    slot: FighterSlot,
    fighter: &FighterState,
    round_wins: u8,
    memory: SideMemory,
    is_human: bool,
) -> FighterHudModel {
    let stats = fighter.stats();
    let mut effects = [None; MAX_ACTIVE_EFFECTS];
    let mut effect_count = 0;
    for active in fighter.effects().iter() {
        if effect_count < MAX_ACTIVE_EFFECTS {
            effects[effect_count] = Some(EffectModel {
                id: active.id,
                tenths_left: ticks_to_tenths(active.ticks_left),
            });
            effect_count += 1;
        }
    }

    FighterHudModel {
        slot,
        name: fighter.archetype.label(),
        hp: fighter.hp,
        max_hp: stats.max_hp,
        low_health: is_low_health(fighter.hp, stats.max_hp),
        energy: fighter.energy,
        max_energy: stats.max_energy,
        full_energy: is_full_energy(fighter.energy, stats.max_energy),
        round_wins,
        effects,
        effect_count,
        combo_hits: memory.combo.displayed(),
        callout: memory.callout.active(),
        boost_prompt: boost_prompt_for(slot, fighter, is_human),
    }
}

const fn ticks_to_tenths(ticks_left: u16) -> u16 {
    let hz = SIMULATION_HZ as u32;
    let rounded = (ticks_left as u32 * 10 + hz / 2) / hz;
    if rounded == 0 && ticks_left > 0 {
        1
    } else {
        rounded as u16
    }
}

/// Seconds left rounded up; `None` freezes the clock on KO / match over.
#[must_use]
pub const fn clock_seconds(phase: MatchPhase) -> Option<u16> {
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

/// Value ratio clamped to `0.0..=1.0`, safe when `max == 0`.
#[must_use]
pub fn resource_ratio(value: u16, max: u16) -> f64 {
    if max == 0 {
        return 0.0;
    }
    (f64::from(value) / f64::from(max)).min(1.0)
}

#[must_use]
pub const fn is_low_health(hp: u16, max_hp: u16) -> bool {
    max_hp > 0 && (hp as u32) * 4 <= (max_hp as u32)
}

#[must_use]
pub const fn is_full_energy(energy: u16, max_energy: u16) -> bool {
    max_energy > 0 && energy >= max_energy
}

#[must_use]
pub const fn announcement_for(
    phase: MatchPhase,
    round_number: u8,
    p1_archetype: FighterArchetype,
    p2_archetype: FighterArchetype,
    paused: bool,
) -> Option<AnnouncementModel> {
    const fn pick(
        slot: FighterSlot,
        p1: FighterArchetype,
        p2: FighterArchetype,
    ) -> FighterArchetype {
        match slot {
            FighterSlot::P1 => p1,
            FighterSlot::P2 => p2,
        }
    }
    if paused {
        return Some(AnnouncementModel::Paused);
    }
    match phase {
        MatchPhase::Intro { .. } => Some(AnnouncementModel::RoundIntro(round_number)),
        MatchPhase::Fighting { ticks_left } => {
            if ROUND_TICKS.saturating_sub(ticks_left) < FIGHT_BANNER_TICKS {
                Some(AnnouncementModel::Fight)
            } else {
                None
            }
        }
        MatchPhase::RoundOver { outcome, end, .. } => Some(AnnouncementModel::RoundOver {
            end,
            winner: match outcome {
                RoundOutcome::Winner(slot) => RoundWinner::Fighter {
                    slot,
                    archetype: pick(slot, p1_archetype, p2_archetype),
                },
                RoundOutcome::Draw => RoundWinner::Draw,
            },
        }),
        MatchPhase::MatchOver { winner } => Some(AnnouncementModel::MatchOver {
            slot: winner,
            archetype: pick(winner, p1_archetype, p2_archetype),
        }),
    }
}

#[must_use]
pub fn boost_prompt_for(
    slot: FighterSlot,
    fighter: &FighterState,
    is_human: bool,
) -> Option<BoostPromptModel> {
    if !is_human {
        return None;
    }
    let ActionState::Casting { tick, progress, .. } = fighter.action else {
        return None;
    };
    let sequence = fighter.archetype.boost_sequence();
    let pressed_count = match progress.power {
        CastPower::Base => 0,
        CastPower::Boosted => 1,
        CastPower::Full => 2,
    };
    let next_tick = tick.saturating_add(1);
    let keys = std::array::from_fn(|stage| {
        let state = if stage < pressed_count {
            BoostKeyState::Pressed
        } else if progress.locked || next_tick > BOOST_WINDOWS[stage].end {
            BoostKeyState::Missed
        } else if stage == pressed_count && BOOST_WINDOWS[stage].contains(next_tick) {
            BoostKeyState::Active
        } else {
            BoostKeyState::Waiting
        };
        BoostKeyModel {
            label: boost_key_label(slot, sequence[stage]),
            state,
        }
    });
    Some(BoostPromptModel { keys })
}

#[cfg(test)]
mod tests {
    use combat_core::{
        AiLevel, BoostKeys, DualInputFrame, INTRO_TICKS, LockOnMoveInput, MoveId, PlayerInputFrame,
        ROUND_OVER_TICKS,
    };

    use super::*;

    fn fighting_match() -> MatchSimulation {
        let mut game = MatchSimulation::new(
            FighterArchetype::VesselBrawler,
            FighterArchetype::ArcaneZoner,
        );
        for _ in 0..INTRO_TICKS {
            game.step(DualInputFrame::NEUTRAL);
        }
        assert!(matches!(game.phase(), MatchPhase::Fighting { .. }));
        game
    }

    fn hit_event(attacker: FighterSlot, defender: FighterSlot) -> CombatEvents {
        let mut events = CombatEvents::default();
        events.push(CombatEvent::HitLanded {
            attacker,
            defender,
            move_id: MoveId::Rush1,
            damage: 30,
            guard_broken: false,
        });
        events
    }

    fn step_into_melee_range(game: &mut MatchSimulation, tracker: &mut HudTracker) {
        let forward = PlayerInputFrame {
            movement: LockOnMoveInput {
                forward: 1.0,
                strafe: 0.0,
            },
            ..PlayerInputFrame::NEUTRAL
        };
        for _ in 0..90 {
            if game.arena().horizontal_distance() <= 1.3 {
                break;
            }
            let events = game.step(DualInputFrame {
                p1: forward,
                p2: PlayerInputFrame::NEUTRAL,
            });
            tracker.on_tick(game, events);
        }
    }

    #[test]
    fn resource_ratio_is_proportional_and_never_overflows() {
        assert_eq!(resource_ratio(500, 1000), 0.5);
        assert_eq!(resource_ratio(0, 1000), 0.0);
        assert_eq!(resource_ratio(1200, 1000), 1.0);
        assert_eq!(resource_ratio(5, 0), 0.0);
    }

    #[test]
    fn low_health_triggers_at_or_below_25_percent_and_full_energy_at_max() {
        assert!(!is_low_health(251, 1000));
        assert!(is_low_health(250, 1000));
        assert!(is_low_health(1, 1000));
        assert!(is_low_health(0, 1000));
        assert!(!is_low_health(0, 0));

        assert!(!is_full_energy(999, 1000));
        assert!(is_full_energy(1000, 1000));
        assert!(!is_full_energy(0, 0));
    }

    #[test]
    fn clock_rounds_up_and_freezes_on_ko() {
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
            (
                MatchPhase::MatchOver {
                    winner: FighterSlot::P1,
                },
                None,
            ),
        ] {
            assert_eq!(clock_seconds(phase), expected);
        }
    }

    #[test]
    fn announcement_covers_every_phase_fight_banner_and_pause() {
        let p1 = FighterArchetype::VesselBrawler;
        let p2 = FighterArchetype::ArcaneZoner;
        let round_over = |outcome, end| MatchPhase::RoundOver {
            outcome,
            end,
            ticks_left: 10,
        };

        assert_eq!(
            announcement_for(MatchPhase::Intro { ticks_left: 90 }, 2, p1, p2, false),
            Some(AnnouncementModel::RoundIntro(2))
        );
        assert_eq!(
            announcement_for(
                MatchPhase::Fighting {
                    ticks_left: ROUND_TICKS
                },
                1,
                p1,
                p2,
                false
            ),
            Some(AnnouncementModel::Fight)
        );
        assert_eq!(
            announcement_for(
                MatchPhase::Fighting {
                    ticks_left: ROUND_TICKS - FIGHT_BANNER_TICKS + 1
                },
                1,
                p1,
                p2,
                false
            ),
            Some(AnnouncementModel::Fight)
        );
        assert_eq!(
            announcement_for(
                MatchPhase::Fighting {
                    ticks_left: ROUND_TICKS - FIGHT_BANNER_TICKS
                },
                1,
                p1,
                p2,
                false
            ),
            None
        );
        assert_eq!(
            announcement_for(
                round_over(RoundOutcome::Winner(FighterSlot::P2), RoundEnd::KnockOut),
                1,
                p1,
                p2,
                false
            ),
            Some(AnnouncementModel::RoundOver {
                end: RoundEnd::KnockOut,
                winner: RoundWinner::Fighter {
                    slot: FighterSlot::P2,
                    archetype: p2,
                },
            })
        );
        assert_eq!(
            announcement_for(
                round_over(RoundOutcome::Draw, RoundEnd::TimeUp),
                1,
                p1,
                p2,
                false
            ),
            Some(AnnouncementModel::RoundOver {
                end: RoundEnd::TimeUp,
                winner: RoundWinner::Draw,
            })
        );
        assert_eq!(
            announcement_for(
                MatchPhase::MatchOver {
                    winner: FighterSlot::P1
                },
                2,
                p1,
                p2,
                false
            ),
            Some(AnnouncementModel::MatchOver {
                slot: FighterSlot::P1,
                archetype: p1,
            })
        );
        assert_eq!(
            announcement_for(MatchPhase::Fighting { ticks_left: 1000 }, 1, p1, p2, true),
            Some(AnnouncementModel::Paused)
        );
        assert_eq!(
            announcement_for(MatchPhase::Intro { ticks_left: 90 }, 1, p1, p2, true),
            Some(AnnouncementModel::Paused)
        );
    }

    #[test]
    fn combo_counter_tracks_hits_linger_end_and_both_sides() {
        let mut game = fighting_match();
        let mut tracker = HudTracker::new();
        step_into_melee_range(&mut game, &mut tracker);

        // Land a 3-hit rush combo from P1 onto standing P2.
        let mut max_combo_p1 = 0u16;
        for tick in 0..45 {
            let light = tick == 0 || tick == 10 || tick == 20;
            let events = game.step(DualInputFrame {
                p1: PlayerInputFrame {
                    light_just_pressed: light,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame::NEUTRAL,
            });
            tracker.on_tick(&game, events);
            let m = tracker.model(&game, false, P2ControlMode::DummyStand);
            if let Some(hits) = m.p1.combo_hits {
                max_combo_p1 = max_combo_p1.max(hits);
            }
            assert_eq!(m.p2.combo_hits, None);
        }
        assert!(
            max_combo_p1 >= 2,
            "expected at least 2-hit combo, got {max_combo_p1}"
        );

        // Wait until P2 is free again: combo must still linger right after recovery.
        let mut recovered = false;
        for _ in 0..60 {
            let events = game.step(DualInputFrame::NEUTRAL);
            tracker.on_tick(&game, events);
            if !matches!(game.arena().p2().action, ActionState::Hitstun { .. }) {
                recovered = true;
                break;
            }
        }
        assert!(recovered);
        let right_after = tracker.model(&game, false, P2ControlMode::DummyStand);
        assert_eq!(right_after.p1.combo_hits, Some(max_combo_p1));

        // After COMBO_LINGER_TICKS simulated ticks, the combo disappears.
        for _ in 0..COMBO_LINGER_TICKS {
            let events = game.step(DualInputFrame::NEUTRAL);
            tracker.on_tick(&game, events);
        }
        let after_linger = tracker.model(&game, false, P2ControlMode::DummyStand);
        assert_eq!(after_linger.p1.combo_hits, None);

        // Now P2 lands a 2-hit combo on P1 independently.
        let mut max_combo_p2 = 0u16;
        for tick in 0..30 {
            let light = tick == 0 || tick == 10;
            let events = game.step(DualInputFrame {
                p1: PlayerInputFrame::NEUTRAL,
                p2: PlayerInputFrame {
                    light_just_pressed: light,
                    ..PlayerInputFrame::NEUTRAL
                },
            });
            tracker.on_tick(&game, events);
            let m = tracker.model(&game, false, P2ControlMode::Manual2P);
            if let Some(hits) = m.p2.combo_hits {
                max_combo_p2 = max_combo_p2.max(hits);
            }
        }
        assert!(max_combo_p2 >= 2);
    }

    #[test]
    fn combo_counter_breaks_when_victim_vanishes_or_recovers_and_resets_on_restart() {
        let mut game = fighting_match();
        let mut tracker = HudTracker::new();
        step_into_melee_range(&mut game, &mut tracker);

        // P1 lands hit 1, then P2 stun-cancel vanishes out of hitstun (combo break).
        let mut vanished = false;
        for tick in 0..25 {
            let in_hitstun = matches!(game.arena().p2().action, ActionState::Hitstun { .. });
            let events = game.step(DualInputFrame {
                p1: PlayerInputFrame {
                    light_just_pressed: tick == 0,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame {
                    guard_down: in_hitstun,
                    dash_just_pressed: in_hitstun,
                    ..PlayerInputFrame::NEUTRAL
                },
            });
            tracker.on_tick(&game, events);
            if matches!(game.arena().p2().action, ActionState::Vanish { .. }) {
                vanished = true;
                break;
            }
        }
        assert!(vanished);
        let after_vanish = tracker.model(&game, false, P2ControlMode::Manual2P);
        assert_eq!(after_vanish.p1.combo_hits, None);
        assert_eq!(after_vanish.p2.callout, Some(CalloutKind::Vanish));

        // Simulate a 2-hit combo followed by restart: combo clears immediately.
        let mut game2 = fighting_match();
        let mut tracker2 = HudTracker::new();
        step_into_melee_range(&mut game2, &mut tracker2);
        for tick in 0..25 {
            let events = game2.step(DualInputFrame {
                p1: PlayerInputFrame {
                    light_just_pressed: tick == 0 || tick == 10,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame::NEUTRAL,
            });
            tracker2.on_tick(&game2, events);
        }
        assert!(
            tracker2
                .model(&game2, false, P2ControlMode::DummyStand)
                .p1
                .combo_hits
                .is_some()
        );
        game2.restart();
        tracker2.on_reset();
        assert_eq!(
            tracker2
                .model(&game2, false, P2ControlMode::DummyStand)
                .p1
                .combo_hits,
            None
        );
    }

    #[test]
    fn delayed_echo_damage_is_counted_in_combo() {
        let mut game = fighting_match();
        let mut tracker = HudTracker::new();
        step_into_melee_range(&mut game, &mut tracker);

        // Brawler (P1) cancels Rush1 into EchoSlab (technique + light):
        // Rush1 (1) + EchoSlab impact (2) + Delayed Echo detonation (3).
        let mut saw_echo = false;
        let mut combo_on_echo = None;
        for tick in 0..80 {
            let p1 = if tick == 0 {
                PlayerInputFrame {
                    light_just_pressed: true,
                    ..PlayerInputFrame::NEUTRAL
                }
            } else if tick == 8 {
                PlayerInputFrame {
                    technique_down: true,
                    light_just_pressed: true,
                    ..PlayerInputFrame::NEUTRAL
                }
            } else {
                PlayerInputFrame::NEUTRAL
            };
            let events = game.step(DualInputFrame {
                p1,
                p2: PlayerInputFrame::NEUTRAL,
            });
            tracker.on_tick(&game, events);
            if events.iter().any(|e| {
                matches!(
                    e,
                    CombatEvent::DelayedDetonation {
                        attacker: FighterSlot::P1,
                        blocked: false,
                        ..
                    }
                )
            }) {
                saw_echo = true;
                combo_on_echo = tracker
                    .model(&game, false, P2ControlMode::DummyStand)
                    .p1
                    .combo_hits;
                break;
            }
        }
        assert!(saw_echo, "expected EchoSlab delayed detonation");
        assert_eq!(combo_on_echo, Some(3));
    }

    #[test]
    fn callout_respects_priority_and_expires_after_callout_ticks() {
        let game = fighting_match();
        let mut tracker = HudTracker::new();

        // Low priority callout shows immediately.
        let mut low = CombatEvents::default();
        low.push(CombatEvent::InsufficientEnergy {
            fighter: FighterSlot::P1,
            required: 200,
            current: 50,
        });
        tracker.on_tick(&game, low);
        assert_eq!(
            tracker
                .model(&game, false, P2ControlMode::DummyStand)
                .p1
                .callout,
            Some(CalloutKind::InsufficientEnergy)
        );

        // Higher priority replaces lower priority.
        let mut high = CombatEvents::default();
        high.push(CombatEvent::CriticalFlash {
            attacker: FighterSlot::P1,
            defender: FighterSlot::P2,
            damage: 200,
        });
        tracker.on_tick(&game, high);
        assert_eq!(
            tracker
                .model(&game, false, P2ControlMode::DummyStand)
                .p1
                .callout,
            Some(CalloutKind::CriticalFlash)
        );

        // Lower priority while high priority is active must NOT replace it.
        let mut mid = CombatEvents::default();
        mid.push(CombatEvent::CastBoosted {
            caster: FighterSlot::P1,
            power: CastPower::Full,
        });
        tracker.on_tick(&game, mid);
        assert_eq!(
            tracker
                .model(&game, false, P2ControlMode::DummyStand)
                .p1
                .callout,
            Some(CalloutKind::CriticalFlash)
        );

        // Stays for CALLOUT_TICKS - 1 more ticks (since 1 tick elapsed above), then clears.
        for _ in 0..(CALLOUT_TICKS - 2) {
            tracker.on_tick(&game, CombatEvents::default());
        }
        assert_eq!(
            tracker
                .model(&game, false, P2ControlMode::DummyStand)
                .p1
                .callout,
            Some(CalloutKind::CriticalFlash)
        );
        tracker.on_tick(&game, CombatEvents::default());
        assert_eq!(
            tracker
                .model(&game, false, P2ControlMode::DummyStand)
                .p1
                .callout,
            None
        );
    }

    #[test]
    fn pause_freezes_callout_combo_and_notice_timers() {
        let mut game = fighting_match();
        let mut tracker = HudTracker::new();

        tracker.show_notice(NoticeKind::P2Mode(P2ControlMode::Ai(AiLevel::Hard)));
        let mut ev = CombatEvents::default();
        ev.push(CombatEvent::Vanished {
            defender: FighterSlot::P1,
            behind: FighterSlot::P2,
        });
        tracker.on_tick(&game, ev);

        // While paused, on_tick is NOT called, so querying model repeatedly keeps timers alive.
        for _ in 0..300 {
            let m = tracker.model(&game, true, P2ControlMode::Ai(AiLevel::Hard));
            assert_eq!(m.announcement, Some(AnnouncementModel::Paused));
            assert_eq!(m.p1.callout, Some(CalloutKind::Vanish));
            assert_eq!(
                m.notice,
                Some(NoticeKind::P2Mode(P2ControlMode::Ai(AiLevel::Hard)))
            );
        }

        // Once unpaused and ticking, notice expires after NOTICE_TICKS - 1 more ticks.
        for _ in 0..(NOTICE_TICKS - 2) {
            let events = game.step(DualInputFrame::NEUTRAL);
            tracker.on_tick(&game, events);
        }
        assert!(
            tracker
                .model(&game, false, P2ControlMode::Ai(AiLevel::Hard))
                .notice
                .is_some()
        );
        let events = game.step(DualInputFrame::NEUTRAL);
        tracker.on_tick(&game, events);
        assert_eq!(
            tracker
                .model(&game, false, P2ControlMode::Ai(AiLevel::Hard))
                .notice,
            None
        );
    }

    #[test]
    fn boost_prompt_tracks_window_states_and_per_player_keys_for_humans_only() {
        let mut game = fighting_match();
        let mut tracker = HudTracker::new();

        // Both P1 (Brawler: X -> G) and P2 (Tactician: I -> Y) start casting from neutral.
        let cast_input = PlayerInputFrame {
            technique_down: true,
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        };
        let events = game.step(DualInputFrame {
            p1: cast_input,
            p2: cast_input,
        });
        tracker.on_tick(&game, events);

        // Tick 1 of cast: waiting for first window.
        // When P2 is AI, only P1 gets the prompt.
        let ai_model = tracker.model(&game, false, P2ControlMode::Ai(AiLevel::Hard));
        assert_eq!(
            ai_model.p1.boost_prompt,
            Some(BoostPromptModel {
                keys: [
                    BoostKeyModel {
                        label: "X",
                        state: BoostKeyState::Waiting,
                    },
                    BoostKeyModel {
                        label: "G",
                        state: BoostKeyState::Waiting,
                    },
                ],
            })
        );
        assert_eq!(ai_model.p2.boost_prompt, None);

        // When P2 is Manual2P, P2 sees its own keys (I, Y).
        let manual_model = tracker.model(&game, false, P2ControlMode::Manual2P);
        assert_eq!(
            manual_model.p2.boost_prompt,
            Some(BoostPromptModel {
                keys: [
                    BoostKeyModel {
                        label: "I",
                        state: BoostKeyState::Waiting,
                    },
                    BoostKeyModel {
                        label: "Y",
                        state: BoostKeyState::Waiting,
                    },
                ],
            })
        );

        // Advance until first boost window opens (cast tick 5 -> next tick 6).
        for _ in 0..4 {
            let events = game.step(DualInputFrame::NEUTRAL);
            tracker.on_tick(&game, events);
        }
        let open_first = tracker.model(&game, false, P2ControlMode::Manual2P);
        assert_eq!(
            open_first.p1.boost_prompt.map(|p| p.keys[0].state),
            Some(BoostKeyState::Active)
        );
        assert_eq!(
            open_first.p2.boost_prompt.map(|p| p.keys[0].state),
            Some(BoostKeyState::Active)
        );

        // P1 presses correct first key (NEAR_B), P2 presses wrong key (FAR_B).
        let events = game.step(DualInputFrame {
            p1: PlayerInputFrame {
                boost_just_pressed: BoostKeys::NEAR_B,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame {
                boost_just_pressed: BoostKeys::FAR_B,
                ..PlayerInputFrame::NEUTRAL
            },
        });
        tracker.on_tick(&game, events);

        let after_first = tracker.model(&game, false, P2ControlMode::Manual2P);
        assert_eq!(
            after_first.p1.boost_prompt,
            Some(BoostPromptModel {
                keys: [
                    BoostKeyModel {
                        label: "X",
                        state: BoostKeyState::Pressed,
                    },
                    BoostKeyModel {
                        label: "G",
                        state: BoostKeyState::Waiting,
                    },
                ],
            })
        );
        assert_eq!(
            after_first.p2.boost_prompt,
            Some(BoostPromptModel {
                keys: [
                    BoostKeyModel {
                        label: "I",
                        state: BoostKeyState::Missed,
                    },
                    BoostKeyModel {
                        label: "Y",
                        state: BoostKeyState::Missed,
                    },
                ],
            })
        );
        assert_eq!(after_first.p1.callout, Some(CalloutKind::TechniqueBoosted));
        assert_eq!(after_first.p2.callout, Some(CalloutKind::BoostMissed));

        // Advance to second boost window (next tick 21 -> cast tick 20).
        for _ in 0..14 {
            let events = game.step(DualInputFrame::NEUTRAL);
            tracker.on_tick(&game, events);
        }
        let open_second = tracker.model(&game, false, P2ControlMode::Manual2P);
        assert_eq!(
            open_second.p1.boost_prompt,
            Some(BoostPromptModel {
                keys: [
                    BoostKeyModel {
                        label: "X",
                        state: BoostKeyState::Pressed,
                    },
                    BoostKeyModel {
                        label: "G",
                        state: BoostKeyState::Active,
                    },
                ],
            })
        );

        // P1 presses second key (FAR_B) -> cast releases immediately at Full Power!
        let events = game.step(DualInputFrame {
            p1: PlayerInputFrame {
                boost_just_pressed: BoostKeys::FAR_B,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        });
        tracker.on_tick(&game, events);
        let full = tracker.model(&game, false, P2ControlMode::Manual2P);
        assert_eq!(full.p1.boost_prompt, None);
        assert_eq!(full.p1.callout, Some(CalloutKind::FullPower));
    }

    #[test]
    fn active_effects_appear_on_fighter_model_in_tenths() {
        let mut game = fighting_match();
        let mut tracker = HudTracker::new();
        step_into_melee_range(&mut game, &mut tracker);

        // Charge heavy to critical flash window on Brawler (20..=22 ticks) to trigger Zone.
        let mut flashed = false;
        for tick in 0..40 {
            let hold = tick <= 20;
            let events = game.step(DualInputFrame {
                p1: PlayerInputFrame {
                    heavy_just_pressed: tick == 0,
                    heavy_down: hold,
                    ..PlayerInputFrame::NEUTRAL
                },
                p2: PlayerInputFrame::NEUTRAL,
            });
            tracker.on_tick(&game, events);
            if events
                .iter()
                .any(|e| matches!(e, CombatEvent::CriticalFlash { .. }))
            {
                flashed = true;
                break;
            }
        }
        assert!(flashed, "expected charged heavy Critical Flash");
        let model = tracker.model(&game, false, P2ControlMode::DummyStand);
        let effects: Vec<_> = model.p1.effects().collect();
        assert_eq!(effects.len(), 1);
        assert_eq!(effects[0].id, EffectId::Zone);
        assert_eq!(effects[0].tenths_left, 100);
        assert_eq!(model.p1.callout, Some(CalloutKind::CriticalFlash));
    }

    #[test]
    fn round_change_resets_combo_and_callout() {
        let mut game = fighting_match();
        let mut tracker = HudTracker::new();

        // Trigger a callout and simulated hits before time-up forces next round.
        let mut ev = hit_event(FighterSlot::P1, FighterSlot::P2);
        ev.push(CombatEvent::WallSlam {
            victim: FighterSlot::P2,
            damage: 50,
        });
        tracker.on_tick(&game, ev);
        assert_eq!(
            tracker
                .model(&game, false, P2ControlMode::DummyStand)
                .p2
                .callout,
            Some(CalloutKind::WallSlam)
        );

        // Step through the round until TimeUp and into the next round's Intro.
        for _ in 0..(ROUND_TICKS + ROUND_OVER_TICKS + 2) {
            let events = game.step(DualInputFrame::NEUTRAL);
            tracker.on_tick(&game, events);
            if matches!(game.phase(), MatchPhase::Intro { .. }) {
                break;
            }
        }
        assert!(matches!(game.phase(), MatchPhase::Intro { .. }));
        let next_round = tracker.model(&game, false, P2ControlMode::DummyStand);
        assert_eq!(next_round.p1.combo_hits, None);
        assert_eq!(next_round.p2.callout, None);
        assert_eq!(next_round.clock_seconds, 99);
    }

    #[test]
    fn mirror_match_announcements_distinguish_j1_and_j2_winners() {
        let brawler = FighterArchetype::VesselBrawler;
        let p1_round = announcement_for(
            MatchPhase::RoundOver {
                outcome: RoundOutcome::Winner(FighterSlot::P1),
                end: RoundEnd::KnockOut,
                ticks_left: 10,
            },
            1,
            brawler,
            brawler,
            false,
        );
        let p2_round = announcement_for(
            MatchPhase::RoundOver {
                outcome: RoundOutcome::Winner(FighterSlot::P2),
                end: RoundEnd::KnockOut,
                ticks_left: 10,
            },
            1,
            brawler,
            brawler,
            false,
        );
        assert_ne!(p1_round, p2_round);

        let p1_match = announcement_for(
            MatchPhase::MatchOver {
                winner: FighterSlot::P1,
            },
            2,
            brawler,
            brawler,
            false,
        );
        let p2_match = announcement_for(
            MatchPhase::MatchOver {
                winner: FighterSlot::P2,
            },
            2,
            brawler,
            brawler,
            false,
        );
        assert_ne!(p1_match, p2_match);
    }
}
