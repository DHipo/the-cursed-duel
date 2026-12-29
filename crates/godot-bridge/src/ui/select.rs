//! Pure character-selection view model and scene-backed `SelectScreen` / `SelectSideCard` components.

use combat_core::{
    FighterArchetype, FighterSelect, FighterSlot, FighterSpec, MatchupOutlook, PowerTier,
    SelectControl, fighter_spec, matchup, move_spec,
};
use godot::classes::control::SizeFlags;
use godot::classes::{
    CanvasLayer, GridContainer, HBoxContainer, Label, Node, Node3D, PackedScene, Panel,
    PanelContainer, ProgressBar, VBoxContainer,
};
use godot::global::{HorizontalAlignment, VerticalAlignment};
use godot::prelude::*;

use super::contract::{NodeSpec, require_node};
use super::menu::{ColumnSpec, MenuList, MenuStyle, RowPool};
use super::model::resource_ratio;
use super::text;
use crate::input_poller::{
    Buttons, MoveDir, P2ControlMode, bindings_for, joy_button_display_label, key_display_label,
};

const SELECT_SCREEN_SCENE: &str = "res://ui/select_screen.tscn";

pub const POWER_MARKS: usize = 5;

const HEALTH_BAR_SCALE: u16 = 2000;
const DAMAGE_BAR_SCALE: u16 = 200;
const SPEED_BAR_SCALE: u16 = 150;
const ENERGY_BAR_SCALE: u16 = 2000;

/// Selection state of one fighter card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideStatus {
    Choosing { by_p1_for_rival: bool },
    Confirmed,
    Waiting,
}

/// Banner indicating who is currently choosing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoosingPrompt {
    P1ChoosingOwn,
    P1ChoosingRival,
    BothChoosing,
    WaitingForP1,
    WaitingForP2,
    Ready,
}

/// One stat line on a fighter card.
#[derive(Debug, Clone, PartialEq)]
pub struct StatBarModel {
    pub label: &'static str,
    pub value_text: String,
    pub ratio: f64,
}

/// One technique entry on a fighter card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TechniqueSummary {
    pub name: &'static str,
    pub cost: u16,
}

/// Pure view model for one side of the character selection screen.
#[derive(Debug, Clone, PartialEq)]
pub struct FighterCardModel {
    pub slot: FighterSlot,
    pub name: &'static str,
    pub power: PowerTier,
    pub power_marks: u8,
    pub stats: [StatBarModel; 4],
    pub techniques: Vec<TechniqueSummary>,
    pub status: SideStatus,
}

impl FighterCardModel {
    #[must_use]
    pub fn from_spec(slot: FighterSlot, spec: &FighterSpec, status: SideStatus) -> Self {
        let stats = spec.stats;
        let techniques = spec
            .ground_techniques
            .iter()
            .map(|route| {
                let m = move_spec(route.move_id);
                TechniqueSummary {
                    name: m.label,
                    cost: m.energy_cost,
                }
            })
            .collect();
        Self {
            slot,
            name: spec.label,
            power: stats.power,
            power_marks: power_tier_marks(stats.power),
            stats: [
                StatBarModel {
                    label: text::stat_health_label(),
                    value_text: stats.max_hp.to_string(),
                    ratio: resource_ratio(stats.max_hp, HEALTH_BAR_SCALE),
                },
                StatBarModel {
                    label: text::stat_damage_label(),
                    value_text: text::stat_percent(stats.damage_percent),
                    ratio: resource_ratio(stats.damage_percent, DAMAGE_BAR_SCALE),
                },
                StatBarModel {
                    label: text::stat_speed_label(),
                    value_text: text::stat_percent(stats.speed_percent),
                    ratio: resource_ratio(stats.speed_percent, SPEED_BAR_SCALE),
                },
                StatBarModel {
                    label: text::stat_energy_label(),
                    value_text: stats.max_energy.to_string(),
                    ratio: resource_ratio(stats.max_energy, ENERGY_BAR_SCALE),
                },
            ],
            techniques,
            status,
        }
    }
}

const fn power_tier_marks(tier: PowerTier) -> u8 {
    match tier {
        PowerTier::Low => 1,
        PowerTier::Modest => 2,
        PowerTier::Standard => 3,
        PowerTier::High => 4,
        PowerTier::Apex => 5,
    }
}

/// Pure matchup warning model for the selection screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchupWarningModel {
    pub outlook: MatchupOutlook,
    pub text: String,
    pub panel_variation: &'static str,
    pub label_variation: &'static str,
}

#[must_use]
pub fn matchup_warning(p1: &FighterSpec, p2: &FighterSpec) -> Option<MatchupWarningModel> {
    let result = matchup(p1.stats.power, p2.stats.power);
    let stronger = result.stronger?;
    let (stronger_name, weaker_name) = match stronger {
        FighterSlot::P1 => (p1.label, p2.label),
        FighterSlot::P2 => (p2.label, p1.label),
    };
    let text = text::matchup_warning(result.outlook, stronger_name, weaker_name)?;
    let (panel_variation, label_variation) = match result.outlook {
        MatchupOutlook::Even => return None,
        MatchupOutlook::Favored => ("WarningPanelFavored", "WarningLabelFavored"),
        MatchupOutlook::Lopsided => ("WarningPanelLopsided", "WarningLabelLopsided"),
        MatchupOutlook::Hopeless => ("WarningPanelHopeless", "WarningLabelHopeless"),
    };
    Some(MatchupWarningModel {
        outlook: result.outlook,
        text,
        panel_variation,
        label_variation,
    })
}

/// One cell in the fighter roster grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RosterEntryModel {
    pub archetype: FighterArchetype,
    pub name: &'static str,
    pub p1_cursor: bool,
    pub p2_cursor: bool,
}

/// Complete pure view model for the character selection screen.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectViewModel {
    pub choosing: ChoosingPrompt,
    pub control: SelectControl,
    pub rival: P2ControlMode,
    pub roster: Vec<RosterEntryModel>,
    pub p1: FighterCardModel,
    pub p2: FighterCardModel,
    pub warning: Option<MatchupWarningModel>,
    pub keys_hint: String,
}

impl SelectViewModel {
    #[must_use]
    pub fn from_state(
        select: &FighterSelect,
        rival: P2ControlMode,
        pads_connected: [bool; 2],
    ) -> Self {
        let control = rival.select_control();
        let p1_arch = select.highlighted(FighterSlot::P1);
        let p2_arch = select.highlighted(FighterSlot::P2);
        let p1_spec = fighter_spec(p1_arch);
        let p2_spec = fighter_spec(p2_arch);

        let p1_status = side_status(select, control, FighterSlot::P1);
        let p2_status = side_status(select, control, FighterSlot::P2);
        let choosing = choosing_prompt(select, control);

        let roster = FighterArchetype::ALL
            .iter()
            .map(|&archetype| RosterEntryModel {
                archetype,
                name: fighter_spec(archetype).label,
                p1_cursor: archetype == p1_arch,
                p2_cursor: archetype == p2_arch,
            })
            .collect();

        Self {
            choosing,
            control,
            rival,
            roster,
            p1: FighterCardModel::from_spec(FighterSlot::P1, p1_spec, p1_status),
            p2: FighterCardModel::from_spec(FighterSlot::P2, p2_spec, p2_status),
            warning: matchup_warning(p1_spec, p2_spec),
            keys_hint: select_keys_hint(control, pads_connected),
        }
    }
}

#[must_use]
pub fn select_keys_hint(control: SelectControl, pads_connected: [bool; 2]) -> String {
    let p1 = bindings_for(FighterSlot::P1, pads_connected[0]);
    let p1_move = move_pair(p1.move_keys, MoveDir::Left, MoveDir::Right);
    let rival_pair = move_pair(p1.move_keys, MoveDir::Forward, MoveDir::Back);
    let p1_light = first_key(p1.keys, Buttons::LIGHT);
    let p1_jump = first_key(p1.keys, Buttons::JUMP);
    let p1_heavy = first_key(p1.keys, Buttons::HEAVY);
    let esc = key_display_label(godot::global::Key::ESCAPE);

    let any_pad =
        pads_connected[0] || (matches!(control, SelectControl::EachPlayer) && pads_connected[1]);
    let pad = any_pad.then(|| {
        let confirm = first_pad(p1.pad_buttons, Buttons::JUMP);
        let back = first_pad(p1.pad_buttons, Buttons::DASH);
        text::select_pad_hint(confirm, back)
    });

    match control {
        SelectControl::P1ChoosesBoth => {
            let confirm = format!("{p1_light} / {p1_jump}");
            let back = format!("{p1_heavy} / {esc}");
            text::select_hint_p1_only(&p1_move, &rival_pair, &confirm, &back, pad.as_deref())
        }
        SelectControl::EachPlayer => {
            let p2 = bindings_for(FighterSlot::P2, pads_connected[1]);
            let p2_move = move_pair(p2.move_keys, MoveDir::Left, MoveDir::Right);
            let p2_light = first_key(p2.keys, Buttons::LIGHT);
            let p2_jump = first_key(p2.keys, Buttons::JUMP);
            let p2_heavy = first_key(p2.keys, Buttons::HEAVY);
            let p1_confirm = format!("{p1_light}/{p1_jump}");
            let p1_back = format!("{p1_heavy}/{esc}");
            let p2_confirm = format!("{p2_light}/{p2_jump}");
            text::select_hint_two_players(text::TwoPlayerSelectHint {
                p1_move: &p1_move,
                rival_pair: &rival_pair,
                p1_confirm: &p1_confirm,
                p1_back: &p1_back,
                p2_move: &p2_move,
                p2_confirm: &p2_confirm,
                p2_back: p2_heavy,
                pad: pad.as_deref(),
            })
        }
    }
}

fn move_pair(table: &[(godot::global::Key, MoveDir)], first: MoveDir, second: MoveDir) -> String {
    let find = |dir| {
        table
            .iter()
            .find(|&&(_, d)| d == dir)
            .map_or("?", |&(k, _)| key_display_label(k))
    };
    format!("{}/{}", find(first), find(second))
}

fn first_key(table: &[(godot::global::Key, Buttons)], target: Buttons) -> &'static str {
    table
        .iter()
        .find(|&&(_, b)| b == target)
        .map_or("?", |&(k, _)| key_display_label(k))
}

fn first_pad(table: &[(godot::global::JoyButton, Buttons)], target: Buttons) -> &'static str {
    table
        .iter()
        .find(|&&(_, b)| b == target)
        .map_or("?", |&(btn, _)| joy_button_display_label(btn))
}

const fn side_status(
    select: &FighterSelect,
    control: SelectControl,
    slot: FighterSlot,
) -> SideStatus {
    if select.is_confirmed(slot) {
        SideStatus::Confirmed
    } else if select.is_choosing(slot) {
        SideStatus::Choosing {
            by_p1_for_rival: matches!(control, SelectControl::P1ChoosesBoth)
                && matches!(slot, FighterSlot::P2),
        }
    } else {
        SideStatus::Waiting
    }
}

const fn choosing_prompt(select: &FighterSelect, control: SelectControl) -> ChoosingPrompt {
    let p1_done = select.is_confirmed(FighterSlot::P1);
    let p2_done = select.is_confirmed(FighterSlot::P2);
    match (control, p1_done, p2_done) {
        (_, true, true) => ChoosingPrompt::Ready,
        (SelectControl::P1ChoosesBoth, false, _) => ChoosingPrompt::P1ChoosingOwn,
        (SelectControl::P1ChoosesBoth, true, false) => ChoosingPrompt::P1ChoosingRival,
        (SelectControl::EachPlayer, false, false) => ChoosingPrompt::BothChoosing,
        (SelectControl::EachPlayer, true, false) => ChoosingPrompt::WaitingForP2,
        (SelectControl::EachPlayer, false, true) => ChoosingPrompt::WaitingForP1,
    }
}

const TECH_COLUMNS: [ColumnSpec; 2] = [
    ColumnSpec {
        variation: "SelectTechNameLabel",
        align: HorizontalAlignment::LEFT,
        expand: true,
        min_width: 0.0,
    },
    ColumnSpec {
        variation: "ControlCostLabel",
        align: HorizontalAlignment::RIGHT,
        expand: false,
        min_width: 62.0,
    },
];

struct StatRowNodes {
    label: Gd<Label>,
    bar: Gd<ProgressBar>,
    value: Gd<Label>,
}

/// One side card bound to `godot/ui/select_side.tscn`.
pub struct SelectSideCard {
    root: Gd<PanelContainer>,
    side_tag: Gd<Label>,
    status_label: Gd<Label>,
    name_label: Gd<Label>,
    power_label: Gd<Label>,
    power_marks: [Gd<Panel>; POWER_MARKS],
    stats: [StatRowNodes; 4],
    tech_rows: RowPool<2>,
    shown: Option<FighterCardModel>,
}

impl SelectSideCard {
    const SIDE_TAG: NodeSpec = NodeSpec {
        name: "SideTagLabel",
        class: "Label",
    };
    const SIDE_STATUS: NodeSpec = NodeSpec {
        name: "SideStatusLabel",
        class: "Label",
    };
    const FIGHTER_NAME: NodeSpec = NodeSpec {
        name: "FighterNameLabel",
        class: "Label",
    };
    const POWER_LABEL: NodeSpec = NodeSpec {
        name: "PowerTierLabel",
        class: "Label",
    };
    const POWER_MARK_1: NodeSpec = NodeSpec {
        name: "PowerMark1",
        class: "Panel",
    };
    const POWER_MARK_2: NodeSpec = NodeSpec {
        name: "PowerMark2",
        class: "Panel",
    };
    const POWER_MARK_3: NodeSpec = NodeSpec {
        name: "PowerMark3",
        class: "Panel",
    };
    const POWER_MARK_4: NodeSpec = NodeSpec {
        name: "PowerMark4",
        class: "Panel",
    };
    const POWER_MARK_5: NodeSpec = NodeSpec {
        name: "PowerMark5",
        class: "Panel",
    };
    const STAT_1_LABEL: NodeSpec = NodeSpec {
        name: "Stat1Label",
        class: "Label",
    };
    const STAT_1_BAR: NodeSpec = NodeSpec {
        name: "Stat1Bar",
        class: "ProgressBar",
    };
    const STAT_1_VALUE: NodeSpec = NodeSpec {
        name: "Stat1Value",
        class: "Label",
    };
    const STAT_2_LABEL: NodeSpec = NodeSpec {
        name: "Stat2Label",
        class: "Label",
    };
    const STAT_2_BAR: NodeSpec = NodeSpec {
        name: "Stat2Bar",
        class: "ProgressBar",
    };
    const STAT_2_VALUE: NodeSpec = NodeSpec {
        name: "Stat2Value",
        class: "Label",
    };
    const STAT_3_LABEL: NodeSpec = NodeSpec {
        name: "Stat3Label",
        class: "Label",
    };
    const STAT_3_BAR: NodeSpec = NodeSpec {
        name: "Stat3Bar",
        class: "ProgressBar",
    };
    const STAT_3_VALUE: NodeSpec = NodeSpec {
        name: "Stat3Value",
        class: "Label",
    };
    const STAT_4_LABEL: NodeSpec = NodeSpec {
        name: "Stat4Label",
        class: "Label",
    };
    const STAT_4_BAR: NodeSpec = NodeSpec {
        name: "Stat4Bar",
        class: "ProgressBar",
    };
    const STAT_4_VALUE: NodeSpec = NodeSpec {
        name: "Stat4Value",
        class: "Label",
    };
    const TECH_HEADER: NodeSpec = NodeSpec {
        name: "SideTechniquesHeader",
        class: "Label",
    };
    const TECH_ROWS: NodeSpec = NodeSpec {
        name: "SideTechniqueRows",
        class: "VBoxContainer",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::SIDE_TAG,
        Self::SIDE_STATUS,
        Self::FIGHTER_NAME,
        Self::POWER_LABEL,
        Self::POWER_MARK_1,
        Self::POWER_MARK_2,
        Self::POWER_MARK_3,
        Self::POWER_MARK_4,
        Self::POWER_MARK_5,
        Self::STAT_1_LABEL,
        Self::STAT_1_BAR,
        Self::STAT_1_VALUE,
        Self::STAT_2_LABEL,
        Self::STAT_2_BAR,
        Self::STAT_2_VALUE,
        Self::STAT_3_LABEL,
        Self::STAT_3_BAR,
        Self::STAT_3_VALUE,
        Self::STAT_4_LABEL,
        Self::STAT_4_BAR,
        Self::STAT_4_VALUE,
        Self::TECH_HEADER,
        Self::TECH_ROWS,
    ];

    #[must_use]
    pub fn bind(root: Gd<PanelContainer>) -> Option<Self> {
        let owner = root.clone().upcast::<Node>();
        let side_tag = require_node::<Label>(&owner, Self::SIDE_TAG)?;
        let status_label = require_node::<Label>(&owner, Self::SIDE_STATUS)?;
        let name_label = require_node::<Label>(&owner, Self::FIGHTER_NAME)?;
        let power_label = require_node::<Label>(&owner, Self::POWER_LABEL)?;
        let power_marks = [
            require_node::<Panel>(&owner, Self::POWER_MARK_1)?,
            require_node::<Panel>(&owner, Self::POWER_MARK_2)?,
            require_node::<Panel>(&owner, Self::POWER_MARK_3)?,
            require_node::<Panel>(&owner, Self::POWER_MARK_4)?,
            require_node::<Panel>(&owner, Self::POWER_MARK_5)?,
        ];
        let stats = [
            StatRowNodes {
                label: require_node::<Label>(&owner, Self::STAT_1_LABEL)?,
                bar: require_node::<ProgressBar>(&owner, Self::STAT_1_BAR)?,
                value: require_node::<Label>(&owner, Self::STAT_1_VALUE)?,
            },
            StatRowNodes {
                label: require_node::<Label>(&owner, Self::STAT_2_LABEL)?,
                bar: require_node::<ProgressBar>(&owner, Self::STAT_2_BAR)?,
                value: require_node::<Label>(&owner, Self::STAT_2_VALUE)?,
            },
            StatRowNodes {
                label: require_node::<Label>(&owner, Self::STAT_3_LABEL)?,
                bar: require_node::<ProgressBar>(&owner, Self::STAT_3_BAR)?,
                value: require_node::<Label>(&owner, Self::STAT_3_VALUE)?,
            },
            StatRowNodes {
                label: require_node::<Label>(&owner, Self::STAT_4_LABEL)?,
                bar: require_node::<ProgressBar>(&owner, Self::STAT_4_BAR)?,
                value: require_node::<Label>(&owner, Self::STAT_4_VALUE)?,
            },
        ];
        let mut tech_header = require_node::<Label>(&owner, Self::TECH_HEADER)?;
        tech_header.set_text(text::control_techniques_header());
        let tech_box = require_node::<VBoxContainer>(&owner, Self::TECH_ROWS)?;

        Some(Self {
            root,
            side_tag,
            status_label,
            name_label,
            power_label,
            power_marks,
            stats,
            tech_rows: RowPool::new(tech_box, 8, TECH_COLUMNS),
            shown: None,
        })
    }

    pub fn sync(&mut self, model: &FighterCardModel) {
        if self.shown.as_ref() == Some(model) {
            return;
        }
        self.shown = Some(model.clone());

        self.side_tag.set_text(text::side_tag(model.slot));
        self.status_label
            .set_text(text::select_side_status(model.status));
        self.status_label
            .set_theme_type_variation(status_label_variation(model.status));
        self.root
            .set_theme_type_variation(side_card_variation(model.slot, model.status));

        self.name_label.set_text(model.name);
        self.power_label
            .set_text(text::power_tier_label(model.power));
        for (idx, mark) in self.power_marks.iter_mut().enumerate() {
            mark.set_theme_type_variation(if idx < usize::from(model.power_marks) {
                "PowerMarkFilled"
            } else {
                "PowerMarkEmpty"
            });
        }

        for (nodes, stat) in self.stats.iter_mut().zip(model.stats.iter()) {
            nodes.label.set_text(stat.label);
            nodes.bar.set_step(0.0);
            nodes.bar.set_max(1.0);
            nodes.bar.set_value(stat.ratio);
            nodes.value.set_text(&stat.value_text);
        }

        let costs: Vec<String> = model
            .techniques
            .iter()
            .map(|t| text::energy_cost(t.cost))
            .collect();
        let rows: Vec<[&str; 2]> = model
            .techniques
            .iter()
            .zip(costs.iter())
            .map(|(t, cost)| [t.name, cost.as_str()])
            .collect();
        self.tech_rows.sync(&rows);
    }
}

struct RosterCellNodes {
    panel: Gd<PanelContainer>,
    p1_tag: Gd<Label>,
    name: Gd<Label>,
    p2_tag: Gd<Label>,
}

/// Scene-backed character selection screen bound to `godot/ui/select_screen.tscn`.
pub struct SelectScreen {
    layer: Gd<CanvasLayer>,
    choosing_label: Gd<Label>,
    roster_cells: Vec<RosterCellNodes>,
    p1_card: Option<SelectSideCard>,
    p2_card: Option<SelectSideCard>,
    rival_list: MenuList<P2ControlMode>,
    warning_panel: Gd<PanelContainer>,
    warning_label: Gd<Label>,
    keys_hint_label: Gd<Label>,
    shown_visible: Option<bool>,
    shown_choosing: Option<ChoosingPrompt>,
    shown_roster: Vec<(bool, bool)>,
    shown_warning: Option<Option<MatchupWarningModel>>,
    shown_hint: Option<String>,
}

impl SelectScreen {
    const TITLE: NodeSpec = NodeSpec {
        name: "SelectTitleLabel",
        class: "Label",
    };
    const CHOOSING_STATUS: NodeSpec = NodeSpec {
        name: "ChoosingStatusLabel",
        class: "Label",
    };
    const ROSTER_GRID: NodeSpec = NodeSpec {
        name: "RosterGrid",
        class: "GridContainer",
    };
    const P1_SIDE: NodeSpec = NodeSpec {
        name: "P1SelectSide",
        class: "PanelContainer",
    };
    const RIVAL_HEADER: NodeSpec = NodeSpec {
        name: "RivalHeaderLabel",
        class: "Label",
    };
    const RIVAL_LIST: NodeSpec = NodeSpec {
        name: "RivalMenuList",
        class: "VBoxContainer",
    };
    const P2_SIDE: NodeSpec = NodeSpec {
        name: "P2SelectSide",
        class: "PanelContainer",
    };
    const WARNING_PANEL: NodeSpec = NodeSpec {
        name: "WarningPanel",
        class: "PanelContainer",
    };
    const WARNING_LABEL: NodeSpec = NodeSpec {
        name: "WarningLabel",
        class: "Label",
    };
    const KEYS_HINT: NodeSpec = NodeSpec {
        name: "SelectKeysHintLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::TITLE,
        Self::CHOOSING_STATUS,
        Self::ROSTER_GRID,
        Self::P1_SIDE,
        Self::RIVAL_HEADER,
        Self::RIVAL_LIST,
        Self::P2_SIDE,
        Self::WARNING_PANEL,
        Self::WARNING_LABEL,
        Self::KEYS_HINT,
    ];

    #[must_use]
    pub fn build_and_attach(parent: &mut Gd<Node3D>) -> Option<Self> {
        let Ok(scene) = try_load::<PackedScene>(SELECT_SCREEN_SCENE) else {
            godot_error!("Select scene contract: failed to load {SELECT_SCREEN_SCENE}");
            return None;
        };
        let Some(layer) = scene.try_instantiate_as::<CanvasLayer>() else {
            godot_error!("Select scene contract: {SELECT_SCREEN_SCENE} root is not a CanvasLayer");
            return None;
        };
        let root_node = layer.clone().upcast::<Node>();
        parent.add_child(&root_node);

        let mut title = require_node::<Label>(&root_node, Self::TITLE)?;
        title.set_text(text::select_title());
        let choosing_label = require_node::<Label>(&root_node, Self::CHOOSING_STATUS)?;
        let mut roster_grid = require_node::<GridContainer>(&root_node, Self::ROSTER_GRID)?;
        let p1_card = require_node::<PanelContainer>(&root_node, Self::P1_SIDE)
            .and_then(SelectSideCard::bind);
        let p2_card = require_node::<PanelContainer>(&root_node, Self::P2_SIDE)
            .and_then(SelectSideCard::bind);
        let mut rival_header = require_node::<Label>(&root_node, Self::RIVAL_HEADER)?;
        rival_header.set_text(text::select_rival_header());
        let mut rival_box = require_node::<VBoxContainer>(&root_node, Self::RIVAL_LIST)?;
        let mut warning_panel = require_node::<PanelContainer>(&root_node, Self::WARNING_PANEL)?;
        warning_panel.set_visible(false);
        let warning_label = require_node::<Label>(&root_node, Self::WARNING_LABEL)?;
        let keys_hint_label = require_node::<Label>(&root_node, Self::KEYS_HINT)?;

        let rival_list = MenuList::build(
            &mut rival_box,
            &P2ControlMode::SELECT_ORDER,
            text::p2_mode_label,
            MenuStyle::COMPACT,
        );

        let mut roster_cells = Vec::with_capacity(FighterArchetype::ALL.len());
        for &archetype in &FighterArchetype::ALL {
            let cell = build_roster_cell(&mut roster_grid, fighter_spec(archetype).label);
            roster_cells.push(cell);
        }

        Some(Self {
            layer,
            choosing_label,
            roster_cells,
            p1_card,
            p2_card,
            rival_list,
            warning_panel,
            warning_label,
            keys_hint_label,
            shown_visible: None,
            shown_choosing: None,
            shown_roster: Vec::new(),
            shown_warning: None,
            shown_hint: None,
        })
    }

    pub fn sync(&mut self, visible: bool, build_model: impl FnOnce() -> SelectViewModel) {
        if self.shown_visible != Some(visible) {
            self.shown_visible = Some(visible);
            self.layer.set_visible(visible);
        }
        if !visible {
            return;
        }
        let model = build_model();

        if self.shown_choosing != Some(model.choosing) {
            self.shown_choosing = Some(model.choosing);
            self.choosing_label
                .set_text(text::select_choosing_prompt(model.choosing));
        }

        let next_roster: Vec<(bool, bool)> = model
            .roster
            .iter()
            .map(|e| (e.p1_cursor, e.p2_cursor))
            .collect();
        if self.shown_roster != next_roster {
            self.shown_roster = next_roster;
            for (cell, entry) in self.roster_cells.iter_mut().zip(model.roster.iter()) {
                cell.p1_tag.set_visible(entry.p1_cursor);
                cell.p2_tag.set_visible(entry.p2_cursor);
                cell.panel.set_theme_type_variation(roster_cell_variation(
                    entry.p1_cursor,
                    entry.p2_cursor,
                ));
                cell.name.set_text(entry.name);
            }
        }

        if let Some(p1) = self.p1_card.as_mut() {
            p1.sync(&model.p1);
        }
        if let Some(p2) = self.p2_card.as_mut() {
            p2.sync(&model.p2);
        }

        self.rival_list.sync(model.rival);

        if self.shown_warning.as_ref() != Some(&model.warning) {
            self.shown_warning = Some(model.warning.clone());
            match &model.warning {
                Some(warning) => {
                    self.warning_panel
                        .set_theme_type_variation(warning.panel_variation);
                    self.warning_label
                        .set_theme_type_variation(warning.label_variation);
                    self.warning_label.set_text(&warning.text);
                    self.warning_panel.set_visible(true);
                }
                None => self.warning_panel.set_visible(false),
            }
        }

        if self.shown_hint.as_deref() != Some(model.keys_hint.as_str()) {
            self.shown_hint = Some(model.keys_hint.clone());
            self.keys_hint_label.set_text(&model.keys_hint);
        }
    }
}

fn build_roster_cell(grid: &mut Gd<GridContainer>, fighter_name: &str) -> RosterCellNodes {
    let mut panel = PanelContainer::new_alloc();
    panel.set_h_size_flags(SizeFlags::EXPAND_FILL);
    panel.set_custom_minimum_size(Vector2::new(0.0, 34.0));
    panel.set_theme_type_variation("RosterCell");

    let mut row = HBoxContainer::new_alloc();
    row.add_theme_constant_override("separation", 6);

    let mut p1_tag = Label::new_alloc();
    p1_tag.set_theme_type_variation("RosterCursorP1");
    p1_tag.set_text(text::side_tag(FighterSlot::P1));
    p1_tag.set_visible(false);

    let mut name = Label::new_alloc();
    name.set_h_size_flags(SizeFlags::EXPAND_FILL);
    name.set_horizontal_alignment(HorizontalAlignment::CENTER);
    name.set_vertical_alignment(VerticalAlignment::CENTER);
    name.set_clip_text(true);
    name.set_theme_type_variation("RosterNameLabel");
    name.set_text(fighter_name);

    let mut p2_tag = Label::new_alloc();
    p2_tag.set_theme_type_variation("RosterCursorP2");
    p2_tag.set_text(text::side_tag(FighterSlot::P2));
    p2_tag.set_visible(false);

    row.add_child(&p1_tag.clone().upcast::<Node>());
    row.add_child(&name.clone().upcast::<Node>());
    row.add_child(&p2_tag.clone().upcast::<Node>());
    panel.add_child(&row.upcast::<Node>());
    grid.add_child(&panel.clone().upcast::<Node>());

    RosterCellNodes {
        panel,
        p1_tag,
        name,
        p2_tag,
    }
}

const fn side_card_variation(slot: FighterSlot, status: SideStatus) -> &'static str {
    match status {
        SideStatus::Confirmed => "SelectCardConfirmed",
        SideStatus::Waiting => "SelectCardWaiting",
        SideStatus::Choosing { .. } => match slot {
            FighterSlot::P1 => "SelectCardActiveP1",
            FighterSlot::P2 => "SelectCardActiveP2",
        },
    }
}

const fn status_label_variation(status: SideStatus) -> &'static str {
    match status {
        SideStatus::Choosing { .. } => "SelectStatusChoosing",
        SideStatus::Confirmed => "SelectStatusConfirmed",
        SideStatus::Waiting => "SelectStatusWaiting",
    }
}

const fn roster_cell_variation(p1: bool, p2: bool) -> &'static str {
    match (p1, p2) {
        (true, true) => "RosterCellBoth",
        (true, false) => "RosterCellP1",
        (false, true) => "RosterCellP2",
        (false, false) => "RosterCell",
    }
}

#[cfg(test)]
mod tests {
    use combat_core::{
        AiProfile, BoostKeys, ButtonMask, DEFAULT_AIR_STARTERS, DEFAULT_GROUND_STARTERS,
        FighterStats, MoveId, RelDir, TechniqueRoute, TickWindow,
    };

    use super::*;

    const SIX_ROUTES: [TechniqueRoute; 6] = [
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::HEAVY,
            move_id: MoveId::ShockwaveSlam,
        },
        TechniqueRoute {
            direction: Some(RelDir::Away),
            button: ButtonMask::HEAVY,
            move_id: MoveId::RepulsorBlast,
        },
        TechniqueRoute {
            direction: Some(RelDir::Left),
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
        TechniqueRoute {
            direction: Some(RelDir::Right),
            button: ButtonMask::LIGHT,
            move_id: MoveId::GravityPullOrb,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::HEAVY,
            move_id: MoveId::ShockwaveSlam,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
    ];

    fn spec_with_tier(label: &'static str, power: PowerTier) -> FighterSpec {
        FighterSpec {
            label,
            stats: FighterStats {
                power,
                max_hp: 1000,
                damage_percent: 100,
                speed_percent: 100,
                max_energy: 1000,
                starting_energy: 300,
                energy_regen: 4,
            },
            homing_dash_speed_scale: 1.0,
            sidestep_speed_scale: 1.0,
            critical_flash_charge: TickWindow { start: 20, end: 22 },
            boost_sequence: [BoostKeys::NEAR_A, BoostKeys::FAR_A],
            ground_techniques: &SIX_ROUTES,
            ground_starters: &DEFAULT_GROUND_STARTERS,
            air_starters: &DEFAULT_AIR_STARTERS,
            combo_overrides: &[],
            ai_profile: AiProfile {
                preferred_distance: 3.0,
                aggression: 50,
                technique: 50,
                retreat: 50,
                risk: 50,
            },
        }
    }

    #[test]
    fn card_model_builds_every_real_fighter_from_spec() {
        for arch in FighterArchetype::ALL {
            let spec = fighter_spec(arch);
            let card = FighterCardModel::from_spec(
                FighterSlot::P1,
                spec,
                SideStatus::Choosing {
                    by_p1_for_rival: false,
                },
            );
            assert_eq!(card.name, spec.label);
            assert_eq!(card.power, spec.stats.power);
            assert!((1..=5).contains(&card.power_marks));
            assert_eq!(card.stats[0].label, "Salud");
            assert_eq!(card.stats[0].value_text, spec.stats.max_hp.to_string());
            assert_eq!(card.stats[1].label, "Daño");
            assert_eq!(
                card.stats[1].value_text,
                format!("{}%", spec.stats.damage_percent)
            );
            assert_eq!(card.stats[2].label, "Velocidad");
            assert_eq!(
                card.stats[2].value_text,
                format!("{}%", spec.stats.speed_percent)
            );
            assert_eq!(card.stats[3].label, "Energía");
            assert_eq!(card.stats[3].value_text, spec.stats.max_energy.to_string());
            for stat in &card.stats {
                assert!(
                    (0.0..=1.0).contains(&stat.ratio) && stat.ratio > 0.0,
                    "invalid ratio {} for {}",
                    stat.ratio,
                    stat.label
                );
            }
            assert_eq!(card.techniques.len(), spec.ground_techniques.len());
            for (route, tech) in spec.ground_techniques.iter().zip(card.techniques.iter()) {
                let m = move_spec(route.move_id);
                assert_eq!(tech.name, m.label);
                assert_eq!(tech.cost, m.energy_cost);
            }
        }
    }

    #[test]
    fn made_up_fighter_with_six_techniques_and_custom_stats_populates_card() {
        let mut spec = spec_with_tier("Hexa Caster", PowerTier::Apex);
        spec.stats.max_hp = 1400;
        spec.stats.damage_percent = 135;
        spec.stats.speed_percent = 120;
        spec.stats.max_energy = 1500;

        let card = FighterCardModel::from_spec(FighterSlot::P2, &spec, SideStatus::Confirmed);
        assert_eq!(card.name, "Hexa Caster");
        assert_eq!(card.power, PowerTier::Apex);
        assert_eq!(card.power_marks, 5);
        assert_eq!(text::power_tier_label(card.power), "Cima");
        assert_eq!(card.stats[0].value_text, "1400");
        assert_eq!(card.stats[1].value_text, "135%");
        assert_eq!(card.stats[2].value_text, "120%");
        assert_eq!(card.stats[3].value_text, "1500");
        assert_eq!(card.techniques.len(), 6);
        for (route, tech) in SIX_ROUTES.iter().zip(card.techniques.iter()) {
            let m = move_spec(route.move_id);
            assert_eq!(tech.name, m.label);
            assert_eq!(tech.cost, m.energy_cost);
        }
    }

    #[test]
    fn matchup_warnings_cover_all_four_outlooks_and_both_sides() {
        let weak_tiers = [
            (
                PowerTier::Standard,
                PowerTier::Standard,
                MatchupOutlook::Even,
            ),
            (
                PowerTier::Standard,
                PowerTier::High,
                MatchupOutlook::Favored,
            ),
            (PowerTier::Modest, PowerTier::High, MatchupOutlook::Lopsided),
            (PowerTier::Low, PowerTier::Apex, MatchupOutlook::Hopeless),
        ];

        for (t1, t2, expected_outlook) in weak_tiers {
            let p1_weak = spec_with_tier("Alpha", t1);
            let p2_strong = spec_with_tier("Beta", t2);
            let p1_strong = spec_with_tier("Alpha", t2);
            let p2_weak = spec_with_tier("Beta", t1);

            let p2_stronger = matchup_warning(&p1_weak, &p2_strong);
            let p1_stronger = matchup_warning(&p1_strong, &p2_weak);

            match expected_outlook {
                MatchupOutlook::Even => {
                    assert_eq!(p2_stronger, None);
                    assert_eq!(p1_stronger, None);
                }
                MatchupOutlook::Favored => {
                    let Some(w2) = p2_stronger else {
                        assert!(p2_stronger.is_some());
                        return;
                    };
                    let Some(w1) = p1_stronger else {
                        assert!(p1_stronger.is_some());
                        return;
                    };
                    assert_eq!(w2.outlook, MatchupOutlook::Favored);
                    assert_eq!(w2.text, "Beta tiene ventaja");
                    assert_eq!(w1.outlook, MatchupOutlook::Favored);
                    assert_eq!(w1.text, "Alpha tiene ventaja");
                    assert_eq!(w2.panel_variation, "WarningPanelFavored");
                }
                MatchupOutlook::Lopsided => {
                    let Some(w2) = p2_stronger else {
                        assert!(p2_stronger.is_some());
                        return;
                    };
                    let Some(w1) = p1_stronger else {
                        assert!(p1_stronger.is_some());
                        return;
                    };
                    assert_eq!(w2.outlook, MatchupOutlook::Lopsided);
                    assert_eq!(w2.text, "Beta tiene mucha ventaja");
                    assert_eq!(w1.text, "Alpha tiene mucha ventaja");
                    assert_ne!(w2.panel_variation, "WarningPanelFavored");
                    assert_eq!(w2.panel_variation, "WarningPanelLopsided");
                }
                MatchupOutlook::Hopeless => {
                    let Some(w2) = p2_stronger else {
                        assert!(p2_stronger.is_some());
                        return;
                    };
                    let Some(w1) = p1_stronger else {
                        assert!(p1_stronger.is_some());
                        return;
                    };
                    assert_eq!(w2.outlook, MatchupOutlook::Hopeless);
                    // Hopeless names the weaker fighter.
                    assert_eq!(w2.text, "Alpha no puede ganar esta pelea");
                    assert_eq!(w1.text, "Beta no puede ganar esta pelea");
                    assert_ne!(w2.panel_variation, "WarningPanelFavored");
                    assert_ne!(w2.panel_variation, "WarningPanelLopsided");
                    assert_eq!(w2.panel_variation, "WarningPanelHopeless");
                }
            }
        }
    }

    #[test]
    fn keys_hint_reflects_binding_tables_for_both_control_modes() {
        let p1_only = select_keys_hint(SelectControl::P1ChoosesBoth, [false, false]);
        assert!(p1_only.contains("A/D"));
        assert!(p1_only.contains("W/S"));
        assert!(p1_only.contains("J / Espacio"));
        assert!(p1_only.contains("K / Esc"));
        assert!(!p1_only.contains("J2:"));

        let two_p = select_keys_hint(SelectControl::EachPlayer, [false, false]);
        assert!(two_p.contains("A/D"));
        assert!(two_p.contains("←/→"));
        assert!(two_p.contains("7/Enter"));
        assert!(two_p.contains("8"));

        let with_pad = select_keys_hint(SelectControl::P1ChoosesBoth, [true, false]);
        assert!(with_pad.contains("Cruceta"));
        assert!(with_pad.contains("A"));
        assert!(with_pad.contains("B"));
    }

    #[test]
    fn all_five_power_tiers_have_spanish_names_and_ascending_marks() {
        let tiers = [
            (PowerTier::Low, 1, "Bajo"),
            (PowerTier::Modest, 2, "Moderado"),
            (PowerTier::Standard, 3, "Estándar"),
            (PowerTier::High, 4, "Alto"),
            (PowerTier::Apex, 5, "Cima"),
        ];
        for (tier, expected_marks, expected_name) in tiers {
            let spec = spec_with_tier("Test", tier);
            let card = FighterCardModel::from_spec(FighterSlot::P1, &spec, SideStatus::Waiting);
            assert_eq!(card.power_marks, expected_marks);
            assert_eq!(text::power_tier_label(tier), expected_name);
        }
    }
}
