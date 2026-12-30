//! Pure pause menu state machine and scene-backed `PauseOverlay` / `ControlsColumn` components.

use combat_core::{FighterArchetype, FighterSlot, fighter_spec};
use godot::classes::{Control, Label, Node, PanelContainer, VBoxContainer};
use godot::global::HorizontalAlignment;
use godot::prelude::*;

use super::contract::{NodeSpec, require_node};
use super::controls::{ControlRow, controls_for};
use super::menu::{ColumnSpec, MenuCursor, MenuList, MenuStyle, RowPool};
use super::text;
use crate::input_poller::{MenuCommands, bindings_for};
use crate::session::PauseViewModel;

/// Entries in the pause menu; adding an item is adding one variant here and its text in `ui/text.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseMenuItem {
    Continue,
    RestartMatch,
    ChooseFighters,
}

impl PauseMenuItem {
    pub const ALL: &'static [Self] = &[Self::Continue, Self::RestartMatch, Self::ChooseFighters];
}

/// Outcome of handling one tick of pause-menu input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    None,
    Continue,
    RestartMatch,
    ChooseFighters,
}

/// Pure pause-menu cursor state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PauseMenu {
    cursor: MenuCursor<PauseMenuItem>,
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl PauseMenu {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cursor: MenuCursor::new(PauseMenuItem::ALL),
        }
    }

    pub const fn reset(&mut self) {
        self.cursor.reset();
    }

    #[must_use]
    pub const fn selected(&self) -> PauseMenuItem {
        self.cursor.selected()
    }

    pub fn handle_input(&mut self, menu: MenuCommands, close_pressed: bool) -> PauseAction {
        if close_pressed {
            return PauseAction::Continue;
        }
        match self.cursor.step(
            menu.up_just_pressed,
            menu.down_just_pressed,
            menu.accept_just_pressed,
        ) {
            Some(PauseMenuItem::Continue) => PauseAction::Continue,
            Some(PauseMenuItem::RestartMatch) => PauseAction::RestartMatch,
            Some(PauseMenuItem::ChooseFighters) => PauseAction::ChooseFighters,
            None => PauseAction::None,
        }
    }
}

const BASIC_COLUMNS: [ColumnSpec; 2] = [
    ColumnSpec {
        variation: "ControlActionLabel",
        align: HorizontalAlignment::LEFT,
        expand: true,
        min_width: 0.0,
    },
    ColumnSpec {
        variation: "ControlKeysLabel",
        align: HorizontalAlignment::RIGHT,
        expand: false,
        min_width: 0.0,
    },
];

const TECH_COLUMNS: [ColumnSpec; 3] = [
    ColumnSpec {
        variation: "ControlActionLabel",
        align: HorizontalAlignment::LEFT,
        expand: true,
        min_width: 0.0,
    },
    ColumnSpec {
        variation: "ControlKeysLabel",
        align: HorizontalAlignment::RIGHT,
        expand: false,
        min_width: 0.0,
    },
    ColumnSpec {
        variation: "ControlCostLabel",
        align: HorizontalAlignment::RIGHT,
        expand: false,
        min_width: 62.0,
    },
];

/// One player's control sheet bound to an instance of `godot/ui/controls_column.tscn`.
pub struct ControlsColumn {
    root: Gd<PanelContainer>,
    header: Gd<Label>,
    boost_action: Gd<Label>,
    boost_keys: Gd<Label>,
    basic_rows: RowPool<2>,
    tech_rows: RowPool<3>,
    shown: Option<(FighterSlot, FighterArchetype, bool)>,
}

impl ControlsColumn {
    const HEADER: NodeSpec = NodeSpec {
        name: "ColumnHeader",
        class: "Label",
    };
    const BASIC_ROWS: NodeSpec = NodeSpec {
        name: "BasicRows",
        class: "VBoxContainer",
    };
    const TECHNIQUES_HEADER: NodeSpec = NodeSpec {
        name: "TechniquesHeader",
        class: "Label",
    };
    const TECHNIQUE_ROWS: NodeSpec = NodeSpec {
        name: "TechniqueRows",
        class: "VBoxContainer",
    };
    const BOOST_ACTION: NodeSpec = NodeSpec {
        name: "BoostActionLabel",
        class: "Label",
    };
    const BOOST_KEYS: NodeSpec = NodeSpec {
        name: "BoostKeysLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::HEADER,
        Self::BASIC_ROWS,
        Self::TECHNIQUES_HEADER,
        Self::TECHNIQUE_ROWS,
        Self::BOOST_ACTION,
        Self::BOOST_KEYS,
    ];

    #[must_use]
    pub fn bind(root: Gd<PanelContainer>) -> Option<Self> {
        let owner = root.clone().upcast::<Node>();
        let header = require_node::<Label>(&owner, Self::HEADER)?;
        let basic_box = require_node::<VBoxContainer>(&owner, Self::BASIC_ROWS)?;
        let mut tech_header = require_node::<Label>(&owner, Self::TECHNIQUES_HEADER)?;
        tech_header.set_text(text::control_techniques_header());
        let tech_box = require_node::<VBoxContainer>(&owner, Self::TECHNIQUE_ROWS)?;
        let boost_action = require_node::<Label>(&owner, Self::BOOST_ACTION)?;
        let boost_keys = require_node::<Label>(&owner, Self::BOOST_KEYS)?;
        Some(Self {
            root,
            header,
            boost_action,
            boost_keys,
            basic_rows: RowPool::new(basic_box, 8, BASIC_COLUMNS),
            tech_rows: RowPool::new(tech_box, 8, TECH_COLUMNS),
            shown: None,
        })
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.root.set_visible(visible);
    }

    pub fn sync(&mut self, slot: FighterSlot, archetype: FighterArchetype, pad_connected: bool) {
        let key = (slot, archetype, pad_connected);
        if self.shown == Some(key) {
            return;
        }
        self.shown = Some(key);

        let spec = fighter_spec(archetype);
        let sheet = controls_for(spec, bindings_for(slot, pad_connected));
        self.header
            .set_text(&text::fighter_panel_name(slot, spec.label));
        self.sync_basic_rows(&sheet.basic);
        self.sync_tech_rows(&sheet.techniques);
        self.boost_action.set_text(&sheet.boost.action);
        self.boost_keys.set_text(&sheet.boost.keys);
    }

    fn sync_basic_rows(&mut self, rows: &[ControlRow]) {
        let values: Vec<[&str; 2]> = rows
            .iter()
            .map(|r| [r.action.as_str(), r.keys.as_str()])
            .collect();
        self.basic_rows.sync(&values);
    }

    fn sync_tech_rows(&mut self, rows: &[ControlRow]) {
        let costs: Vec<String> = rows
            .iter()
            .map(|r| r.cost.map_or_else(String::new, text::energy_cost))
            .collect();
        let values: Vec<[&str; 3]> = rows
            .iter()
            .zip(costs.iter())
            .map(|(r, cost)| [r.action.as_str(), r.keys.as_str(), cost.as_str()])
            .collect();
        self.tech_rows.sync(&values);
    }
}

/// Modal pause screen bound to `godot/ui/pause_overlay.tscn`.
pub struct PauseOverlay {
    root: Gd<Control>,
    menu_list: MenuList<PauseMenuItem>,
    p1_column: Option<ControlsColumn>,
    p2_column: Option<ControlsColumn>,
    shown_visible: Option<bool>,
    shown_p2_visible: Option<bool>,
}

impl PauseOverlay {
    const TITLE: NodeSpec = NodeSpec {
        name: "PauseTitleLabel",
        class: "Label",
    };
    const MENU_LIST: NodeSpec = NodeSpec {
        name: "PauseMenuList",
        class: "VBoxContainer",
    };
    const MENU_HINT: NodeSpec = NodeSpec {
        name: "PauseMenuHintLabel",
        class: "Label",
    };
    const P1_COLUMN: NodeSpec = NodeSpec {
        name: "P1ControlsColumn",
        class: "PanelContainer",
    };
    const P2_COLUMN: NodeSpec = NodeSpec {
        name: "P2ControlsColumn",
        class: "PanelContainer",
    };
    const PERFECT_HIT_TIP: NodeSpec = NodeSpec {
        name: "PerfectHitTipLabel",
        class: "Label",
    };
    const VANISH_TIP: NodeSpec = NodeSpec {
        name: "VanishTipLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::TITLE,
        Self::MENU_LIST,
        Self::MENU_HINT,
        Self::P1_COLUMN,
        Self::P2_COLUMN,
        Self::PERFECT_HIT_TIP,
        Self::VANISH_TIP,
    ];

    #[must_use]
    pub fn bind(mut root: Gd<Control>) -> Option<Self> {
        root.set_visible(false);
        let owner = root.clone().upcast::<Node>();
        let mut title = require_node::<Label>(&owner, Self::TITLE)?;
        title.set_text(text::pause_title());

        let mut menu_list = require_node::<VBoxContainer>(&owner, Self::MENU_LIST)?;
        let mut menu_hint = require_node::<Label>(&owner, Self::MENU_HINT)?;
        menu_hint.set_text(text::pause_menu_hint());

        let p1_column =
            require_node::<PanelContainer>(&owner, Self::P1_COLUMN).and_then(ControlsColumn::bind);
        let p2_column =
            require_node::<PanelContainer>(&owner, Self::P2_COLUMN).and_then(ControlsColumn::bind);

        let mut perfect_hit_tip = require_node::<Label>(&owner, Self::PERFECT_HIT_TIP)?;
        perfect_hit_tip.set_text(text::pause_perfect_hit_tip());
        let mut vanish_tip = require_node::<Label>(&owner, Self::VANISH_TIP)?;
        vanish_tip.set_text(&text::pause_vanish_tip());

        let menu_list = MenuList::build(
            &mut menu_list,
            PauseMenuItem::ALL,
            text::pause_menu_item,
            MenuStyle::STANDARD,
        );

        Some(Self {
            root,
            menu_list,
            p1_column,
            p2_column,
            shown_visible: None,
            shown_p2_visible: None,
        })
    }

    pub fn sync(&mut self, model: PauseViewModel) {
        if self.shown_visible != Some(model.visible) {
            self.shown_visible = Some(model.visible);
            self.root.set_visible(model.visible);
        }
        if !model.visible {
            return;
        }

        self.menu_list.sync(model.selected);

        if let Some(p1) = self.p1_column.as_mut() {
            p1.sync(FighterSlot::P1, model.p1_archetype, model.pads_connected[0]);
        }
        if let Some(p2) = self.p2_column.as_mut() {
            if self.shown_p2_visible != Some(model.p2_is_human) {
                self.shown_p2_visible = Some(model.p2_is_human);
                p2.set_visible(model.p2_is_human);
            }
            if model.p2_is_human {
                p2.sync(FighterSlot::P2, model.p2_archetype, model.pads_connected[1]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up() -> MenuCommands {
        MenuCommands {
            up_just_pressed: true,
            ..MenuCommands::default()
        }
    }

    fn down() -> MenuCommands {
        MenuCommands {
            down_just_pressed: true,
            ..MenuCommands::default()
        }
    }

    fn accept() -> MenuCommands {
        MenuCommands {
            accept_just_pressed: true,
            ..MenuCommands::default()
        }
    }

    #[test]
    fn menu_moves_down_and_up_and_wraps_at_both_ends() {
        let mut menu = PauseMenu::new();
        assert_eq!(menu.selected(), PauseMenuItem::Continue);

        assert_eq!(menu.handle_input(down(), false), PauseAction::None);
        assert_eq!(menu.selected(), PauseMenuItem::RestartMatch);

        assert_eq!(menu.handle_input(down(), false), PauseAction::None);
        assert_eq!(menu.selected(), PauseMenuItem::ChooseFighters);

        // Down past the last entry wraps to the first.
        assert_eq!(menu.handle_input(down(), false), PauseAction::None);
        assert_eq!(menu.selected(), PauseMenuItem::Continue);

        // Up past the first entry wraps to the last.
        assert_eq!(menu.handle_input(up(), false), PauseAction::None);
        assert_eq!(menu.selected(), PauseMenuItem::ChooseFighters);

        assert_eq!(menu.handle_input(up(), false), PauseAction::None);
        assert_eq!(menu.selected(), PauseMenuItem::RestartMatch);

        assert_eq!(menu.handle_input(up(), false), PauseAction::None);
        assert_eq!(menu.selected(), PauseMenuItem::Continue);
    }

    #[test]
    fn accept_returns_the_selected_entry_and_close_always_continues() {
        let mut menu = PauseMenu::new();
        assert_eq!(menu.handle_input(accept(), false), PauseAction::Continue);

        menu.handle_input(down(), false);
        assert_eq!(menu.selected(), PauseMenuItem::RestartMatch);
        assert_eq!(
            menu.handle_input(accept(), false),
            PauseAction::RestartMatch
        );

        menu.handle_input(down(), false);
        assert_eq!(menu.selected(), PauseMenuItem::ChooseFighters);
        assert_eq!(
            menu.handle_input(accept(), false),
            PauseAction::ChooseFighters
        );

        // Esc / F1 / Start always continues even when ChooseFighters is highlighted.
        assert_eq!(
            menu.handle_input(MenuCommands::default(), true),
            PauseAction::Continue
        );

        menu.reset();
        assert_eq!(menu.selected(), PauseMenuItem::Continue);
    }
}
