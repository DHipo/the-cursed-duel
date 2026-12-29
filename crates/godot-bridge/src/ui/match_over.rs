//! Pure match-over menu state and scene-backed `MatchOverOverlay` component.

use combat_core::{FighterArchetype, FighterSlot};
use godot::classes::{Control, Label, Node, VBoxContainer};
use godot::prelude::*;

use super::contract::{NodeSpec, require_node};
use super::menu::{MenuCursor, MenuList, MenuStyle};
use super::text;
use crate::input_poller::MenuCommands;

/// Entries in the match-over menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchOverMenuItem {
    Rematch,
    ChooseFighters,
}

impl MatchOverMenuItem {
    pub const ALL: &'static [Self] = &[Self::Rematch, Self::ChooseFighters];
}

/// Snapshot of state needed by the match-over overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchOverViewModel {
    pub visible: bool,
    pub winner: Option<(FighterSlot, FighterArchetype)>,
    pub selected: MatchOverMenuItem,
}

/// Pure match-over menu cursor state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchOverMenu {
    cursor: MenuCursor<MatchOverMenuItem>,
}

impl Default for MatchOverMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl MatchOverMenu {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cursor: MenuCursor::new(MatchOverMenuItem::ALL),
        }
    }

    pub const fn reset(&mut self) {
        self.cursor.reset();
    }

    #[must_use]
    pub const fn selected(&self) -> MatchOverMenuItem {
        self.cursor.selected()
    }

    pub fn handle_input(&mut self, menu: MenuCommands) -> Option<MatchOverMenuItem> {
        self.cursor.step(
            menu.up_just_pressed,
            menu.down_just_pressed,
            menu.accept_just_pressed,
        )
    }
}

/// Modal match-over menu bound to `godot/ui/match_over_overlay.tscn`.
pub struct MatchOverOverlay {
    root: Gd<Control>,
    title: Gd<Label>,
    menu_list: MenuList<MatchOverMenuItem>,
    shown_visible: Option<bool>,
    shown_winner: Option<Option<(FighterSlot, FighterArchetype)>>,
}

impl MatchOverOverlay {
    const TITLE: NodeSpec = NodeSpec {
        name: "MatchOverTitleLabel",
        class: "Label",
    };
    const MENU_LIST: NodeSpec = NodeSpec {
        name: "MatchOverMenuList",
        class: "VBoxContainer",
    };
    const MENU_HINT: NodeSpec = NodeSpec {
        name: "MatchOverHintLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[Self::TITLE, Self::MENU_LIST, Self::MENU_HINT];

    #[must_use]
    pub fn bind(mut root: Gd<Control>) -> Option<Self> {
        root.set_visible(false);
        let owner = root.clone().upcast::<Node>();
        let title = require_node::<Label>(&owner, Self::TITLE)?;
        let mut menu_box = require_node::<VBoxContainer>(&owner, Self::MENU_LIST)?;
        let mut hint = require_node::<Label>(&owner, Self::MENU_HINT)?;
        hint.set_text(text::match_over_menu_hint());

        let menu_list = MenuList::build(
            &mut menu_box,
            MatchOverMenuItem::ALL,
            text::match_over_menu_item,
            MenuStyle::STANDARD,
        );

        Some(Self {
            root,
            title,
            menu_list,
            shown_visible: None,
            shown_winner: None,
        })
    }

    pub fn sync(&mut self, model: MatchOverViewModel) {
        if self.shown_visible != Some(model.visible) {
            self.shown_visible = Some(model.visible);
            self.root.set_visible(model.visible);
        }
        if !model.visible {
            return;
        }
        if self.shown_winner != Some(model.winner) {
            self.shown_winner = Some(model.winner);
            if let Some((slot, archetype)) = model.winner {
                self.title
                    .set_text(&text::match_over_title(slot, archetype));
            }
        }
        self.menu_list.sync(model.selected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn match_over_menu_cycles_between_rematch_and_choose_fighters() {
        let mut menu = MatchOverMenu::new();
        assert_eq!(menu.selected(), MatchOverMenuItem::Rematch);
        assert_eq!(
            menu.handle_input(accept()),
            Some(MatchOverMenuItem::Rematch)
        );

        assert_eq!(menu.handle_input(down()), None);
        assert_eq!(menu.selected(), MatchOverMenuItem::ChooseFighters);
        assert_eq!(
            menu.handle_input(accept()),
            Some(MatchOverMenuItem::ChooseFighters)
        );

        menu.reset();
        assert_eq!(menu.selected(), MatchOverMenuItem::Rematch);
    }
}
