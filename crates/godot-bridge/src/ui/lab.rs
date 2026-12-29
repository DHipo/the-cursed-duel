//! Pure laboratory view model and compact scene-backed `LabOverlay` component (`F5`, off at start).

use combat_core::{
    ArenaSimulation, CombatEvent, FRAME_METER_LEN, FighterArchetype, FighterSlot, FighterState,
    FrameStateKind,
};
use godot::classes::control::SizeFlags;
use godot::classes::{HBoxContainer, Label, Node, Panel, PanelContainer};
use godot::prelude::*;

use super::contract::{NodeSpec, require_node};
use super::text;
use crate::input_poller::P2ControlMode;

/// Ordered frame states shown in the colour legend.
const LEGEND_STATES: [FrameStateKind; 11] = [
    FrameStateKind::Movement,
    FrameStateKind::Charge,
    FrameStateKind::Startup,
    FrameStateKind::Active,
    FrameStateKind::CancelWindow,
    FrameStateKind::Recovery,
    FrameStateKind::Guard,
    FrameStateKind::Blockstun,
    FrameStateKind::Hitstun,
    FrameStateKind::Hitstop,
    FrameStateKind::Invulnerable,
];

/// Last notable event stored without heap allocation while the lab is hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabEvent {
    #[default]
    Ready,
    Combat(CombatEvent),
    P2ModeChanged(P2ControlMode),
    MatchupChanged(FighterArchetype, FighterArchetype),
    MatchRestarted,
}

/// Sign polarity of frame advantage for theme styling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvantageTone {
    Positive,
    Negative,
    Even,
    None,
}

impl AdvantageTone {
    #[must_use]
    pub const fn from_advantage(advantage: Option<i32>) -> Self {
        match advantage {
            Some(v) if v > 0 => Self::Positive,
            Some(v) if v < 0 => Self::Negative,
            Some(_) => Self::Even,
            None => Self::None,
        }
    }
}

/// Pure view model for one fighter row in the lab panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabFighterModel {
    pub slot: FighterSlot,
    pub name: &'static str,
    pub hp: u16,
    pub max_hp: u16,
    pub energy: u16,
    pub max_energy: u16,
    pub action: String,
    pub effects: String,
    pub vanish_cooldown: u16,
}

impl LabFighterModel {
    fn from_state(slot: FighterSlot, fighter: &FighterState, is_human: bool) -> Self {
        let stats = fighter.stats();
        Self {
            slot,
            name: fighter.archetype.label(),
            hp: fighter.hp,
            max_hp: stats.max_hp,
            energy: fighter.energy,
            max_energy: stats.max_energy,
            action: text::lab_action(slot, fighter, is_human),
            effects: text::lab_effects(fighter),
            vanish_cooldown: fighter.vanish_cooldown_ticks,
        }
    }
}

/// Pure view model for the laboratory panel (built only while visible).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabModel {
    pub tick: u32,
    pub paused: bool,
    pub p2_mode: P2ControlMode,
    pub distance_centimeters: u32,
    pub advantage: Option<i32>,
    pub advantage_tone: AdvantageTone,
    pub last_event: LabEvent,
    pub p1: LabFighterModel,
    pub p2: LabFighterModel,
    pub p1_track: [FrameStateKind; FRAME_METER_LEN],
    pub p2_track: [FrameStateKind; FRAME_METER_LEN],
}

impl LabModel {
    #[must_use]
    pub fn from_state(
        sim: &ArenaSimulation,
        paused: bool,
        p2_mode: P2ControlMode,
        last_event: LabEvent,
    ) -> Self {
        let meter = sim.frame_meter();
        let distance_centimeters = (sim.horizontal_distance().max(0.0) * 100.0).round() as u32;
        Self {
            tick: sim.tick().0,
            paused,
            p2_mode,
            distance_centimeters,
            advantage: meter.p1_advantage,
            advantage_tone: AdvantageTone::from_advantage(meter.p1_advantage),
            last_event,
            p1: LabFighterModel::from_state(FighterSlot::P1, sim.p1(), true),
            p2: LabFighterModel::from_state(FighterSlot::P2, sim.p2(), p2_mode.is_human()),
            p1_track: meter.p1.ordered(),
            p2_track: meter.p2.ordered(),
        }
    }
}

struct FighterRowNodes {
    name: Gd<Label>,
    hp: Gd<Label>,
    energy: Gd<Label>,
    action: Gd<Label>,
    effects: Gd<Label>,
    cooldown: Gd<Label>,
    shown: Option<LabFighterModel>,
}

impl FighterRowNodes {
    fn sync(&mut self, model: &LabFighterModel) {
        if self.shown.as_ref() == Some(model) {
            return;
        }
        let prev = self.shown.as_ref();
        if prev.is_none_or(|p| p.slot != model.slot || p.name != model.name) {
            self.name
                .set_text(&text::fighter_panel_name(model.slot, model.name));
        }
        if prev.is_none_or(|p| p.hp != model.hp || p.max_hp != model.max_hp) {
            self.hp.set_text(&text::lab_hp(model.hp, model.max_hp));
        }
        if prev.is_none_or(|p| p.energy != model.energy || p.max_energy != model.max_energy) {
            self.energy
                .set_text(&text::lab_energy(model.energy, model.max_energy));
        }
        if prev.is_none_or(|p| p.action != model.action) {
            self.action.set_text(&model.action);
        }
        if prev.is_none_or(|p| p.effects != model.effects) {
            self.effects.set_text(&model.effects);
        }
        if prev.is_none_or(|p| p.vanish_cooldown != model.vanish_cooldown) {
            self.cooldown
                .set_text(&text::lab_vanish_cd(model.vanish_cooldown));
        }
        self.shown = Some(model.clone());
    }
}

/// Compact developer telemetry overlay bound to `godot/ui/lab_overlay.tscn`.
pub struct LabOverlay {
    panel: Gd<PanelContainer>,
    tick_label: Gd<Label>,
    state_label: Gd<Label>,
    mode_label: Gd<Label>,
    distance_label: Gd<Label>,
    advantage_label: Gd<Label>,
    event_label: Gd<Label>,
    p1_row: FighterRowNodes,
    p2_row: FighterRowNodes,
    p1_cells: Vec<Gd<Panel>>,
    p2_cells: Vec<Gd<Panel>>,
    shown_visible: Option<bool>,
    shown_tick: Option<u32>,
    shown_paused: Option<bool>,
    shown_mode: Option<P2ControlMode>,
    shown_distance: Option<u32>,
    shown_advantage: Option<(Option<i32>, AdvantageTone)>,
    shown_event: Option<LabEvent>,
    shown_p1_track: [FrameStateKind; FRAME_METER_LEN],
    shown_p2_track: [FrameStateKind; FRAME_METER_LEN],
    tracks_initialized: bool,
}

impl LabOverlay {
    const TICK: NodeSpec = NodeSpec {
        name: "LabTickLabel",
        class: "Label",
    };
    const STATE: NodeSpec = NodeSpec {
        name: "LabStateLabel",
        class: "Label",
    };
    const MODE: NodeSpec = NodeSpec {
        name: "LabModeLabel",
        class: "Label",
    };
    const DISTANCE: NodeSpec = NodeSpec {
        name: "LabDistanceLabel",
        class: "Label",
    };
    const ADVANTAGE: NodeSpec = NodeSpec {
        name: "LabAdvantageLabel",
        class: "Label",
    };
    const EVENT_PREFIX: NodeSpec = NodeSpec {
        name: "LabEventPrefix",
        class: "Label",
    };
    const EVENT: NodeSpec = NodeSpec {
        name: "LabEventLabel",
        class: "Label",
    };
    const P1_NAME: NodeSpec = NodeSpec {
        name: "LabP1Name",
        class: "Label",
    };
    const P1_HP: NodeSpec = NodeSpec {
        name: "LabP1Hp",
        class: "Label",
    };
    const P1_ENERGY: NodeSpec = NodeSpec {
        name: "LabP1Energy",
        class: "Label",
    };
    const P1_ACTION: NodeSpec = NodeSpec {
        name: "LabP1Action",
        class: "Label",
    };
    const P1_EFFECTS: NodeSpec = NodeSpec {
        name: "LabP1Effects",
        class: "Label",
    };
    const P1_COOLDOWN: NodeSpec = NodeSpec {
        name: "LabP1Cooldown",
        class: "Label",
    };
    const P2_NAME: NodeSpec = NodeSpec {
        name: "LabP2Name",
        class: "Label",
    };
    const P2_HP: NodeSpec = NodeSpec {
        name: "LabP2Hp",
        class: "Label",
    };
    const P2_ENERGY: NodeSpec = NodeSpec {
        name: "LabP2Energy",
        class: "Label",
    };
    const P2_ACTION: NodeSpec = NodeSpec {
        name: "LabP2Action",
        class: "Label",
    };
    const P2_EFFECTS: NodeSpec = NodeSpec {
        name: "LabP2Effects",
        class: "Label",
    };
    const P2_COOLDOWN: NodeSpec = NodeSpec {
        name: "LabP2Cooldown",
        class: "Label",
    };
    const P1_TRACK: NodeSpec = NodeSpec {
        name: "LabP1Track",
        class: "HBoxContainer",
    };
    const P2_TRACK: NodeSpec = NodeSpec {
        name: "LabP2Track",
        class: "HBoxContainer",
    };
    const LEGEND_ROW: NodeSpec = NodeSpec {
        name: "LabLegendRow",
        class: "HBoxContainer",
    };
    const KEYS: NodeSpec = NodeSpec {
        name: "LabKeysLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::TICK,
        Self::STATE,
        Self::MODE,
        Self::DISTANCE,
        Self::ADVANTAGE,
        Self::EVENT_PREFIX,
        Self::EVENT,
        Self::P1_NAME,
        Self::P1_HP,
        Self::P1_ENERGY,
        Self::P1_ACTION,
        Self::P1_EFFECTS,
        Self::P1_COOLDOWN,
        Self::P2_NAME,
        Self::P2_HP,
        Self::P2_ENERGY,
        Self::P2_ACTION,
        Self::P2_EFFECTS,
        Self::P2_COOLDOWN,
        Self::P1_TRACK,
        Self::P2_TRACK,
        Self::LEGEND_ROW,
        Self::KEYS,
    ];

    #[must_use]
    pub fn bind(mut panel: Gd<PanelContainer>) -> Option<Self> {
        panel.set_visible(false);
        let owner = panel.clone().upcast::<Node>();

        let tick_label = require_node::<Label>(&owner, Self::TICK)?;
        let state_label = require_node::<Label>(&owner, Self::STATE)?;
        let mode_label = require_node::<Label>(&owner, Self::MODE)?;
        let distance_label = require_node::<Label>(&owner, Self::DISTANCE)?;
        let advantage_label = require_node::<Label>(&owner, Self::ADVANTAGE)?;
        let mut event_prefix = require_node::<Label>(&owner, Self::EVENT_PREFIX)?;
        event_prefix.set_text(text::lab_event_prefix());
        let event_label = require_node::<Label>(&owner, Self::EVENT)?;

        let p1_row = FighterRowNodes {
            name: require_node::<Label>(&owner, Self::P1_NAME)?,
            hp: require_node::<Label>(&owner, Self::P1_HP)?,
            energy: require_node::<Label>(&owner, Self::P1_ENERGY)?,
            action: require_node::<Label>(&owner, Self::P1_ACTION)?,
            effects: require_node::<Label>(&owner, Self::P1_EFFECTS)?,
            cooldown: require_node::<Label>(&owner, Self::P1_COOLDOWN)?,
            shown: None,
        };
        let p2_row = FighterRowNodes {
            name: require_node::<Label>(&owner, Self::P2_NAME)?,
            hp: require_node::<Label>(&owner, Self::P2_HP)?,
            energy: require_node::<Label>(&owner, Self::P2_ENERGY)?,
            action: require_node::<Label>(&owner, Self::P2_ACTION)?,
            effects: require_node::<Label>(&owner, Self::P2_EFFECTS)?,
            cooldown: require_node::<Label>(&owner, Self::P2_COOLDOWN)?,
            shown: None,
        };

        let mut p1_track_box = require_node::<HBoxContainer>(&owner, Self::P1_TRACK)?;
        let mut p2_track_box = require_node::<HBoxContainer>(&owner, Self::P2_TRACK)?;
        let p1_cells = build_track_cells(&mut p1_track_box);
        let p2_cells = build_track_cells(&mut p2_track_box);

        let mut legend_row = require_node::<HBoxContainer>(&owner, Self::LEGEND_ROW)?;
        populate_legend(&mut legend_row);

        let mut keys_label = require_node::<Label>(&owner, Self::KEYS)?;
        keys_label.set_text(text::lab_keys_hint());

        Some(Self {
            panel,
            tick_label,
            state_label,
            mode_label,
            distance_label,
            advantage_label,
            event_label,
            p1_row,
            p2_row,
            p1_cells,
            p2_cells,
            shown_visible: None,
            shown_tick: None,
            shown_paused: None,
            shown_mode: None,
            shown_distance: None,
            shown_advantage: None,
            shown_event: None,
            shown_p1_track: [FrameStateKind::Neutral; FRAME_METER_LEN],
            shown_p2_track: [FrameStateKind::Neutral; FRAME_METER_LEN],
            tracks_initialized: false,
        })
    }

    pub fn sync(&mut self, visible: bool, build_model: impl FnOnce() -> LabModel) {
        if self.shown_visible != Some(visible) {
            self.shown_visible = Some(visible);
            self.panel.set_visible(visible);
        }
        if !visible {
            return;
        }
        let model = build_model();

        if self.shown_tick != Some(model.tick) {
            self.shown_tick = Some(model.tick);
            self.tick_label.set_text(&text::lab_tick(model.tick));
        }
        if self.shown_paused != Some(model.paused) {
            self.shown_paused = Some(model.paused);
            self.state_label.set_text(text::lab_state(model.paused));
            self.state_label.set_theme_type_variation(if model.paused {
                "LabStatePaused"
            } else {
                "LabStateRunning"
            });
        }
        if self.shown_mode != Some(model.p2_mode) {
            self.shown_mode = Some(model.p2_mode);
            self.mode_label.set_text(&text::lab_rival(model.p2_mode));
        }
        if self.shown_distance != Some(model.distance_centimeters) {
            self.shown_distance = Some(model.distance_centimeters);
            self.distance_label
                .set_text(&text::lab_distance(model.distance_centimeters));
        }
        let adv_key = (model.advantage, model.advantage_tone);
        if self.shown_advantage != Some(adv_key) {
            self.shown_advantage = Some(adv_key);
            self.advantage_label
                .set_text(&text::lab_advantage_field(model.advantage));
            self.advantage_label
                .set_theme_type_variation(advantage_variation(model.advantage_tone));
        }
        if self.shown_event != Some(model.last_event) {
            self.shown_event = Some(model.last_event);
            self.event_label
                .set_text(&text::lab_event(model.last_event));
        }

        self.p1_row.sync(&model.p1);
        self.p2_row.sync(&model.p2);

        sync_track(
            &mut self.p1_cells,
            &mut self.shown_p1_track,
            &model.p1_track,
            self.tracks_initialized,
        );
        sync_track(
            &mut self.p2_cells,
            &mut self.shown_p2_track,
            &model.p2_track,
            self.tracks_initialized,
        );
        self.tracks_initialized = true;
    }
}

fn build_track_cells(container: &mut Gd<HBoxContainer>) -> Vec<Gd<Panel>> {
    let mut cells = Vec::with_capacity(FRAME_METER_LEN);
    for _ in 0..FRAME_METER_LEN {
        let mut cell = Panel::new_alloc();
        cell.set_custom_minimum_size(Vector2::new(4.0, 12.0));
        cell.set_h_size_flags(SizeFlags::EXPAND_FILL);
        cell.set_theme_type_variation(frame_cell_variation(FrameStateKind::Neutral));
        container.add_child(&cell.clone().upcast::<Node>());
        cells.push(cell);
    }
    cells
}

fn populate_legend(container: &mut Gd<HBoxContainer>) {
    for kind in LEGEND_STATES {
        let mut item = HBoxContainer::new_alloc();
        item.add_theme_constant_override("separation", 4);

        let mut swatch = Panel::new_alloc();
        swatch.set_custom_minimum_size(Vector2::new(10.0, 10.0));
        swatch.set_v_size_flags(SizeFlags::SHRINK_CENTER);
        swatch.set_theme_type_variation(frame_cell_variation(kind));

        let mut label = Label::new_alloc();
        label.set_theme_type_variation("LabLegendLabel");
        label.set_text(text::lab_legend_label(kind));

        item.add_child(&swatch.upcast::<Node>());
        item.add_child(&label.upcast::<Node>());
        container.add_child(&item.upcast::<Node>());
    }
}

fn sync_track(
    cells: &mut [Gd<Panel>],
    shown: &mut [FrameStateKind; FRAME_METER_LEN],
    next: &[FrameStateKind; FRAME_METER_LEN],
    initialized: bool,
) {
    for (idx, cell) in cells.iter_mut().enumerate() {
        let state = next[idx];
        if !initialized || shown[idx] != state {
            shown[idx] = state;
            cell.set_theme_type_variation(frame_cell_variation(state));
        }
    }
}

const fn advantage_variation(tone: AdvantageTone) -> &'static str {
    match tone {
        AdvantageTone::Positive => "LabAdvPositive",
        AdvantageTone::Negative => "LabAdvNegative",
        AdvantageTone::Even => "LabAdvEven",
        AdvantageTone::None => "LabAdvNone",
    }
}

const fn frame_cell_variation(state: FrameStateKind) -> &'static str {
    match state {
        FrameStateKind::Neutral => "FmNeutral",
        FrameStateKind::Movement => "FmMovement",
        FrameStateKind::Charge => "FmCharge",
        FrameStateKind::Startup => "FmStartup",
        FrameStateKind::Active => "FmActive",
        FrameStateKind::CancelWindow => "FmCancel",
        FrameStateKind::Recovery => "FmRecovery",
        FrameStateKind::Guard => "FmGuard",
        FrameStateKind::Blockstun => "FmBlockstun",
        FrameStateKind::Hitstun => "FmHitstun",
        FrameStateKind::Invulnerable => "FmInvuln",
        FrameStateKind::Hitstop => "FmHitstop",
    }
}

#[cfg(test)]
mod tests {
    use combat_core::{EffectId, MoveId};

    use super::*;

    #[test]
    fn lab_advantage_texts_and_tones_cover_positive_negative_zero_and_none() {
        assert_eq!(text::lab_advantage(Some(3)), "+3 a favor de J1");
        assert_eq!(
            AdvantageTone::from_advantage(Some(3)),
            AdvantageTone::Positive
        );

        assert_eq!(text::lab_advantage(Some(-4)), "-4 a favor de J2");
        assert_eq!(
            AdvantageTone::from_advantage(Some(-4)),
            AdvantageTone::Negative
        );

        assert_eq!(text::lab_advantage(Some(0)), "0 (parejo)");
        assert_eq!(AdvantageTone::from_advantage(Some(0)), AdvantageTone::Even);

        assert_eq!(text::lab_advantage(None), "--");
        assert_eq!(AdvantageTone::from_advantage(None), AdvantageTone::None);
    }

    #[test]
    fn lab_model_captures_tick_distance_fighters_effects_and_tracks() {
        let mut sim = ArenaSimulation::default_duel();
        let initial = LabModel::from_state(&sim, true, P2ControlMode::Manual2P, LabEvent::Ready);
        assert_eq!(initial.tick, sim.tick().0);
        assert!(initial.paused);
        assert_eq!(initial.p2_mode, P2ControlMode::Manual2P);
        assert!(initial.distance_centimeters > 0);
        assert_eq!(initial.p1.slot, FighterSlot::P1);
        assert_eq!(initial.p1.name, sim.p1().archetype.label());
        assert_eq!(initial.p1.hp, sim.p1().hp);
        assert_eq!(initial.p1.action, "Neutro");
        assert!(initial.p1.effects.is_empty());
        assert_eq!(initial.p2.slot, FighterSlot::P2);
        assert_eq!(initial.p2.name, sim.p2().archetype.label());
        assert_eq!(initial.advantage_tone, AdvantageTone::None);

        let mut fighter = *sim.p1();
        fighter.apply_effect(EffectId::Momentum);
        assert_eq!(text::lab_effects(&fighter), "IMPULSO 10.0 s");

        let _ = sim.step(combat_core::DualInputFrame::NEUTRAL);
        let after_step = LabModel::from_state(
            &sim,
            false,
            P2ControlMode::DummyStand,
            LabEvent::Combat(CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                defender: FighterSlot::P2,
                move_id: MoveId::Rush1,
                damage: 30,
                guard_broken: false,
            }),
        );
        assert_eq!(after_step.tick, 1);
        assert!(!after_step.paused);
        assert_eq!(
            text::lab_event(after_step.last_event),
            "J1 Rush1 impacta (-30 HP)"
        );
    }
}
