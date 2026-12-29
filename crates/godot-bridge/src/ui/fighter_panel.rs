//! Per-side fighter HUD components: `FighterPanel`, `EffectList`, and `BoostPrompt`.

use combat_core::{FighterSlot, MAX_ACTIVE_EFFECTS, ROUNDS_TO_WIN};
use godot::classes::{Control, HBoxContainer, Label, Node, Panel, PanelContainer, ProgressBar};
use godot::global::HorizontalAlignment;
use godot::prelude::*;

use super::contract::{NodeSpec, require_node};
use super::model::{
    BoostKeyState, BoostPromptModel, CalloutKind, EffectModel, FighterHudModel, resource_ratio,
};
use super::text;

/// Displays active timed effects as themed badges inside `%EffectList`.
pub struct EffectList {
    container: Gd<HBoxContainer>,
    badges: Vec<(Gd<PanelContainer>, Gd<Label>)>,
    shown: [Option<EffectModel>; MAX_ACTIVE_EFFECTS],
    shown_len: usize,
    initialized: bool,
}

impl EffectList {
    const CONTAINER: NodeSpec = NodeSpec {
        name: "EffectList",
        class: "HBoxContainer",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[Self::CONTAINER];

    #[must_use]
    pub fn bind(owner: &Gd<Node>) -> Option<Self> {
        let mut container = require_node::<HBoxContainer>(owner, Self::CONTAINER)?;
        container.set_visible(false);
        Some(Self {
            container,
            badges: Vec::new(),
            shown: [None; MAX_ACTIVE_EFFECTS],
            shown_len: 0,
            initialized: false,
        })
    }

    pub fn sync(&mut self, effects: impl Iterator<Item = EffectModel>) {
        let mut next = [None; MAX_ACTIVE_EFFECTS];
        let mut next_len = 0;
        for effect in effects {
            if next_len < MAX_ACTIVE_EFFECTS {
                next[next_len] = Some(effect);
                next_len += 1;
            }
        }
        if self.initialized
            && self.shown_len == next_len
            && self.shown[..next_len] == next[..next_len]
        {
            return;
        }
        self.initialized = true;
        self.shown = next;
        self.shown_len = next_len;

        self.container.set_visible(next_len > 0);
        while self.badges.len() < next_len {
            let mut badge = PanelContainer::new_alloc();
            badge.set_theme_type_variation("EffectBadge");
            let mut label = Label::new_alloc();
            label.set_theme_type_variation("EffectLabel");
            label.set_horizontal_alignment(HorizontalAlignment::CENTER);
            badge.add_child(&label.clone().upcast::<Node>());
            self.container.add_child(&badge.clone().upcast::<Node>());
            self.badges.push((badge, label));
        }

        for (idx, (badge, label)) in self.badges.iter_mut().enumerate() {
            if let Some(effect) = next.get(idx).copied().flatten() {
                label.set_text(&text::effect(effect));
                badge.set_visible(true);
            } else {
                badge.set_visible(false);
            }
        }
    }
}

/// Displays the two-key casting boost sequence for human-controlled fighters.
pub struct BoostPrompt {
    container: Gd<HBoxContainer>,
    boxes: [Gd<PanelContainer>; 2],
    labels: [Gd<Label>; 2],
    shown: Option<Option<BoostPromptModel>>,
}

impl BoostPrompt {
    const CONTAINER: NodeSpec = NodeSpec {
        name: "BoostPrompt",
        class: "HBoxContainer",
    };
    const KEY_1: NodeSpec = NodeSpec {
        name: "BoostKey1",
        class: "PanelContainer",
    };
    const KEY_1_LABEL: NodeSpec = NodeSpec {
        name: "BoostKey1Label",
        class: "Label",
    };
    const KEY_2: NodeSpec = NodeSpec {
        name: "BoostKey2",
        class: "PanelContainer",
    };
    const KEY_2_LABEL: NodeSpec = NodeSpec {
        name: "BoostKey2Label",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::CONTAINER,
        Self::KEY_1,
        Self::KEY_1_LABEL,
        Self::KEY_2,
        Self::KEY_2_LABEL,
    ];

    #[must_use]
    pub fn bind(owner: &Gd<Node>) -> Option<Self> {
        let mut container = require_node::<HBoxContainer>(owner, Self::CONTAINER)?;
        let key_1 = require_node::<PanelContainer>(owner, Self::KEY_1)?;
        let key_1_label = require_node::<Label>(owner, Self::KEY_1_LABEL)?;
        let key_2 = require_node::<PanelContainer>(owner, Self::KEY_2)?;
        let key_2_label = require_node::<Label>(owner, Self::KEY_2_LABEL)?;
        container.set_visible(false);
        Some(Self {
            container,
            boxes: [key_1, key_2],
            labels: [key_1_label, key_2_label],
            shown: None,
        })
    }

    pub fn sync(&mut self, prompt: Option<BoostPromptModel>) {
        if self.shown == Some(prompt) {
            return;
        }
        self.shown = Some(prompt);

        let Some(prompt) = prompt else {
            self.container.set_visible(false);
            return;
        };
        self.container.set_visible(true);
        for (idx, key) in prompt.keys.iter().enumerate() {
            self.labels[idx].set_text(key.label);
            self.boxes[idx].set_theme_type_variation(boost_box_variation(key.state));
            self.labels[idx].set_theme_type_variation(boost_label_variation(key.state));
        }
    }
}

const fn boost_box_variation(state: BoostKeyState) -> &'static str {
    match state {
        BoostKeyState::Waiting => "BoostKeyWaiting",
        BoostKeyState::Active => "BoostKeyActive",
        BoostKeyState::Pressed => "BoostKeyPressed",
        BoostKeyState::Missed => "BoostKeyMissed",
    }
}

const fn boost_label_variation(state: BoostKeyState) -> &'static str {
    match state {
        BoostKeyState::Waiting => "BoostKeyLabelWaiting",
        BoostKeyState::Active => "BoostKeyLabelActive",
        BoostKeyState::Pressed => "BoostKeyLabelPressed",
        BoostKeyState::Missed => "BoostKeyLabelMissed",
    }
}

const fn callout_panel_variation(kind: CalloutKind) -> &'static str {
    match kind {
        CalloutKind::CriticalFlash | CalloutKind::GuardBroken | CalloutKind::WallSlam => {
            "CalloutPanelCritical"
        }
        CalloutKind::InsufficientEnergy | CalloutKind::BoostMissed => "CalloutPanelWarn",
        CalloutKind::TechniqueBoosted | CalloutKind::FullPower | CalloutKind::Vanish => {
            "CalloutPanel"
        }
    }
}

/// One side of the fight HUD, bound to an instance of `godot/ui/fighter_panel.tscn`.
pub struct FighterPanel {
    name_label: Option<Gd<Label>>,
    health_bar: Option<Gd<ProgressBar>>,
    energy_bar: Option<Gd<ProgressBar>>,
    round_marks: Option<[Gd<Panel>; ROUNDS_TO_WIN as usize]>,
    combo: Option<(Gd<PanelContainer>, Gd<Label>)>,
    callout: Option<(Gd<PanelContainer>, Gd<Label>)>,
    effects: Option<EffectList>,
    shown_name: Option<(FighterSlot, &'static str)>,
    shown_health: Option<(u16, u16, bool)>,
    shown_energy: Option<(u16, u16, bool)>,
    shown_wins: Option<u8>,
    shown_combo: Option<Option<u16>>,
    shown_callout: Option<Option<CalloutKind>>,
}

impl FighterPanel {
    const NAME_LABEL: NodeSpec = NodeSpec {
        name: "NameLabel",
        class: "Label",
    };
    const HEALTH_BAR: NodeSpec = NodeSpec {
        name: "HealthBar",
        class: "ProgressBar",
    };
    const ENERGY_BAR: NodeSpec = NodeSpec {
        name: "EnergyBar",
        class: "ProgressBar",
    };
    const ROUND_MARKS: NodeSpec = NodeSpec {
        name: "RoundMarks",
        class: "HBoxContainer",
    };
    const ROUND_MARK_1: NodeSpec = NodeSpec {
        name: "RoundMark1",
        class: "Panel",
    };
    const ROUND_MARK_2: NodeSpec = NodeSpec {
        name: "RoundMark2",
        class: "Panel",
    };
    const COMBO_PANEL: NodeSpec = NodeSpec {
        name: "ComboPanel",
        class: "PanelContainer",
    };
    const COMBO_LABEL: NodeSpec = NodeSpec {
        name: "ComboLabel",
        class: "Label",
    };
    const CALLOUT_PANEL: NodeSpec = NodeSpec {
        name: "CalloutPanel",
        class: "PanelContainer",
    };
    const CALLOUT_LABEL: NodeSpec = NodeSpec {
        name: "CalloutLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::NAME_LABEL,
        Self::HEALTH_BAR,
        Self::ENERGY_BAR,
        Self::ROUND_MARKS,
        Self::ROUND_MARK_1,
        Self::ROUND_MARK_2,
        Self::COMBO_PANEL,
        Self::COMBO_LABEL,
        Self::CALLOUT_PANEL,
        Self::CALLOUT_LABEL,
    ];

    #[must_use]
    pub fn bind(root: Gd<Control>) -> Self {
        let rtl = root.is_layout_rtl();
        let alignment = if rtl {
            HorizontalAlignment::RIGHT
        } else {
            HorizontalAlignment::LEFT
        };
        let owner = root.upcast::<Node>();

        let mut name_label = require_node::<Label>(&owner, Self::NAME_LABEL);
        if let Some(label) = name_label.as_mut() {
            label.set_horizontal_alignment(alignment);
        }

        let health_bar = require_node::<ProgressBar>(&owner, Self::HEALTH_BAR);
        let energy_bar = require_node::<ProgressBar>(&owner, Self::ENERGY_BAR);

        let _round_marks_box = require_node::<HBoxContainer>(&owner, Self::ROUND_MARKS);
        let round_marks = require_node::<Panel>(&owner, Self::ROUND_MARK_1)
            .zip(require_node::<Panel>(&owner, Self::ROUND_MARK_2))
            .map(|(m1, m2)| [m1, m2]);

        let mut combo = require_node::<PanelContainer>(&owner, Self::COMBO_PANEL)
            .zip(require_node::<Label>(&owner, Self::COMBO_LABEL));
        if let Some((panel, label)) = combo.as_mut() {
            label.set_horizontal_alignment(HorizontalAlignment::CENTER);
            panel.set_visible(false);
        }

        let mut callout = require_node::<PanelContainer>(&owner, Self::CALLOUT_PANEL)
            .zip(require_node::<Label>(&owner, Self::CALLOUT_LABEL));
        if let Some((panel, label)) = callout.as_mut() {
            label.set_horizontal_alignment(HorizontalAlignment::CENTER);
            panel.set_visible(false);
        }

        let effects = EffectList::bind(&owner);

        Self {
            name_label,
            health_bar,
            energy_bar,
            round_marks,
            combo,
            callout,
            effects,
            shown_name: None,
            shown_health: None,
            shown_energy: None,
            shown_wins: None,
            shown_combo: None,
            shown_callout: None,
        }
    }

    pub fn sync(&mut self, model: &FighterHudModel) {
        let name_key = (model.slot, model.name);
        if self.shown_name != Some(name_key) {
            self.shown_name = Some(name_key);
            if let Some(label) = self.name_label.as_mut() {
                label.set_text(&text::fighter_panel_name(model.slot, model.name));
            }
        }

        let health_key = (model.hp, model.max_hp, model.low_health);
        if self.shown_health != Some(health_key) {
            self.shown_health = Some(health_key);
            if let Some(bar) = self.health_bar.as_mut() {
                sync_bar(
                    bar,
                    model.hp,
                    model.max_hp,
                    if model.low_health {
                        "HealthBarLow"
                    } else {
                        "HealthBar"
                    },
                );
            }
        }

        let energy_key = (model.energy, model.max_energy, model.full_energy);
        if self.shown_energy != Some(energy_key) {
            self.shown_energy = Some(energy_key);
            if let Some(bar) = self.energy_bar.as_mut() {
                sync_bar(
                    bar,
                    model.energy,
                    model.max_energy,
                    if model.full_energy {
                        "EnergyBarFull"
                    } else {
                        "EnergyBar"
                    },
                );
            }
        }

        if self.shown_wins != Some(model.round_wins) {
            self.shown_wins = Some(model.round_wins);
            if let Some(marks) = self.round_marks.as_mut() {
                for (index, mark) in marks.iter_mut().enumerate() {
                    mark.set_theme_type_variation(if index < usize::from(model.round_wins) {
                        "RoundMarkWon"
                    } else {
                        "RoundMarkEmpty"
                    });
                }
            }
        }

        if self.shown_combo != Some(model.combo_hits) {
            self.shown_combo = Some(model.combo_hits);
            if let Some((panel, label)) = self.combo.as_mut() {
                match model.combo_hits {
                    Some(hits) => {
                        label.set_text(&text::combo_hits(hits));
                        panel.set_visible(true);
                    }
                    None => panel.set_visible(false),
                }
            }
        }

        if self.shown_callout != Some(model.callout) {
            self.shown_callout = Some(model.callout);
            if let Some((panel, label)) = self.callout.as_mut() {
                match model.callout {
                    Some(kind) => {
                        panel.set_theme_type_variation(callout_panel_variation(kind));
                        label.set_text(text::callout(kind));
                        panel.set_visible(true);
                    }
                    None => panel.set_visible(false),
                }
            }
        }

        if let Some(effects) = self.effects.as_mut() {
            effects.sync(model.effects());
        }
    }
}

fn sync_bar(bar: &mut Gd<ProgressBar>, value: u16, max: u16, variation: &str) {
    bar.set_step(0.0);
    bar.set_max(1.0);
    bar.set_value(resource_ratio(value, max));
    bar.set_theme_type_variation(variation);
}
