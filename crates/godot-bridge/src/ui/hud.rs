//! Scene-backed fight HUD root (`FightHud`) and center/bottom components (`Clock`, `Announcement`, `Notice`).

use godot::classes::{CanvasLayer, Control, Label, Node, Node3D, PackedScene, PanelContainer};
use godot::prelude::*;

use super::contract::{NodeSpec, require_node};
use super::fighter_panel::{BoostPrompt, FighterPanel};
use super::lab::{LabModel, LabOverlay};
use super::match_over::{MatchOverOverlay, MatchOverViewModel};
use super::model::{AnnouncementModel, HudModel, NoticeKind};
use super::pause::PauseOverlay;
use super::text;
use crate::session::PauseViewModel;

const FIGHT_HUD_SCENE: &str = "res://ui/fight_hud.tscn";

/// Round timer display bound to `%ClockLabel`.
pub struct Clock {
    label: Gd<Label>,
    shown_seconds: Option<u16>,
}

impl Clock {
    const LABEL: NodeSpec = NodeSpec {
        name: "ClockLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[Self::LABEL];

    #[must_use]
    pub fn bind(owner: &Gd<Node>) -> Option<Self> {
        let label = require_node::<Label>(owner, Self::LABEL)?;
        Some(Self {
            label,
            shown_seconds: None,
        })
    }

    pub fn sync(&mut self, seconds: u16) {
        if self.shown_seconds == Some(seconds) {
            return;
        }
        self.shown_seconds = Some(seconds);
        self.label.set_text(&seconds.to_string());
    }
}

/// Centre match/round/pause banner bound to `%AnnouncementPanel` and `%AnnouncementLabel`.
pub struct Announcement {
    panel: Gd<PanelContainer>,
    label: Gd<Label>,
    shown: Option<Option<AnnouncementModel>>,
}

impl Announcement {
    const PANEL: NodeSpec = NodeSpec {
        name: "AnnouncementPanel",
        class: "PanelContainer",
    };
    const LABEL: NodeSpec = NodeSpec {
        name: "AnnouncementLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[Self::PANEL, Self::LABEL];

    #[must_use]
    pub fn bind(owner: &Gd<Node>) -> Option<Self> {
        let mut panel = require_node::<PanelContainer>(owner, Self::PANEL)?;
        let label = require_node::<Label>(owner, Self::LABEL)?;
        panel.set_visible(false);
        Some(Self {
            panel,
            label,
            shown: None,
        })
    }

    pub fn sync(&mut self, announcement: Option<AnnouncementModel>) {
        if self.shown == Some(announcement) {
            return;
        }
        self.shown = Some(announcement);
        match announcement {
            Some(ann) => {
                self.label.set_text(&text::announcement(ann));
                self.panel.set_visible(true);
            }
            None => self.panel.set_visible(false),
        }
    }
}

/// Bottom status line for function-key changes bound to `%NoticePanel` and `%NoticeLabel`.
pub struct Notice {
    panel: Gd<PanelContainer>,
    label: Gd<Label>,
    shown: Option<Option<NoticeKind>>,
}

impl Notice {
    const PANEL: NodeSpec = NodeSpec {
        name: "NoticePanel",
        class: "PanelContainer",
    };
    const LABEL: NodeSpec = NodeSpec {
        name: "NoticeLabel",
        class: "Label",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[Self::PANEL, Self::LABEL];

    #[must_use]
    pub fn bind(owner: &Gd<Node>) -> Option<Self> {
        let mut panel = require_node::<PanelContainer>(owner, Self::PANEL)?;
        let label = require_node::<Label>(owner, Self::LABEL)?;
        panel.set_visible(false);
        Some(Self {
            panel,
            label,
            shown: None,
        })
    }

    pub fn sync(&mut self, notice: Option<NoticeKind>) {
        if self.shown == Some(notice) {
            return;
        }
        self.shown = Some(notice);
        match notice {
            Some(kind) => {
                self.label.set_text(&text::notice(kind));
                self.panel.set_visible(true);
            }
            None => self.panel.set_visible(false),
        }
    }
}

/// Instantiates `godot/ui/fight_hud.tscn` and drives every HUD component from its pure model.
pub struct FightHud {
    layer: Gd<CanvasLayer>,
    p1: Option<FighterPanel>,
    p2: Option<FighterPanel>,
    p1_boost: Option<BoostPrompt>,
    p2_boost: Option<BoostPrompt>,
    clock: Option<Clock>,
    announcement: Option<Announcement>,
    notice: Option<Notice>,
    lab: Option<LabOverlay>,
    pause: Option<PauseOverlay>,
    match_over: Option<MatchOverOverlay>,
    shown_visible: Option<bool>,
}

impl FightHud {
    const P1_PANEL: NodeSpec = NodeSpec {
        name: "P1Panel",
        class: "VBoxContainer",
    };
    const P2_PANEL: NodeSpec = NodeSpec {
        name: "P2Panel",
        class: "VBoxContainer",
    };
    const P1_BOOST: NodeSpec = NodeSpec {
        name: "P1BoostPrompt",
        class: "CenterContainer",
    };
    const P2_BOOST: NodeSpec = NodeSpec {
        name: "P2BoostPrompt",
        class: "CenterContainer",
    };
    const LAB_OVERLAY: NodeSpec = NodeSpec {
        name: "LabOverlay",
        class: "PanelContainer",
    };
    const PAUSE_OVERLAY: NodeSpec = NodeSpec {
        name: "PauseOverlay",
        class: "Control",
    };
    const MATCH_OVER_OVERLAY: NodeSpec = NodeSpec {
        name: "MatchOverOverlay",
        class: "Control",
    };

    #[cfg(test)]
    pub const CONTRACT: &[NodeSpec] = &[
        Self::P1_PANEL,
        Self::P2_PANEL,
        Self::P1_BOOST,
        Self::P2_BOOST,
        Self::LAB_OVERLAY,
        Self::PAUSE_OVERLAY,
        Self::MATCH_OVER_OVERLAY,
    ];

    #[must_use]
    pub fn build_and_attach(parent: &mut Gd<Node3D>) -> Option<Self> {
        let Ok(scene) = try_load::<PackedScene>(FIGHT_HUD_SCENE) else {
            godot_error!("HUD scene contract: failed to load {FIGHT_HUD_SCENE}");
            return None;
        };
        let Some(layer) = scene.try_instantiate_as::<CanvasLayer>() else {
            godot_error!("HUD scene contract: {FIGHT_HUD_SCENE} root is not a CanvasLayer");
            return None;
        };
        let root_node = layer.clone().upcast::<Node>();
        parent.add_child(&root_node);

        let p1 = require_node::<Control>(&root_node, Self::P1_PANEL).map(FighterPanel::bind);
        let p2 = require_node::<Control>(&root_node, Self::P2_PANEL).map(FighterPanel::bind);
        let p1_boost = require_node::<Node>(&root_node, Self::P1_BOOST)
            .and_then(|node| BoostPrompt::bind(&node));
        let p2_boost = require_node::<Node>(&root_node, Self::P2_BOOST)
            .and_then(|node| BoostPrompt::bind(&node));
        let clock = Clock::bind(&root_node);
        let announcement = Announcement::bind(&root_node);
        let notice = Notice::bind(&root_node);
        let lab = require_node::<PanelContainer>(&root_node, Self::LAB_OVERLAY)
            .and_then(LabOverlay::bind);
        let pause =
            require_node::<Control>(&root_node, Self::PAUSE_OVERLAY).and_then(PauseOverlay::bind);
        let match_over = require_node::<Control>(&root_node, Self::MATCH_OVER_OVERLAY)
            .and_then(MatchOverOverlay::bind);

        Some(Self {
            layer,
            p1,
            p2,
            p1_boost,
            p2_boost,
            clock,
            announcement,
            notice,
            lab,
            pause,
            match_over,
            shown_visible: None,
        })
    }

    pub fn set_visible(&mut self, visible: bool) {
        if self.shown_visible != Some(visible) {
            self.shown_visible = Some(visible);
            self.layer.set_visible(visible);
        }
    }

    pub fn sync(&mut self, model: &HudModel) {
        if let Some(p1) = self.p1.as_mut() {
            p1.sync(&model.p1);
        }
        if let Some(p2) = self.p2.as_mut() {
            p2.sync(&model.p2);
        }
        if let Some(boost) = self.p1_boost.as_mut() {
            boost.sync(model.p1.boost_prompt);
        }
        if let Some(boost) = self.p2_boost.as_mut() {
            boost.sync(model.p2.boost_prompt);
        }
        if let Some(clock) = self.clock.as_mut() {
            clock.sync(model.clock_seconds);
        }
        if let Some(announcement) = self.announcement.as_mut() {
            announcement.sync(model.announcement);
        }
        if let Some(notice) = self.notice.as_mut() {
            notice.sync(model.notice);
        }
    }

    pub fn sync_pause(&mut self, model: PauseViewModel) {
        if let Some(pause) = self.pause.as_mut() {
            pause.sync(model);
        }
    }

    pub fn sync_match_over(&mut self, model: MatchOverViewModel) {
        if let Some(match_over) = self.match_over.as_mut() {
            match_over.sync(model);
        }
    }

    pub fn sync_lab(&mut self, visible: bool, build_model: impl FnOnce() -> LabModel) {
        if let Some(lab) = self.lab.as_mut() {
            lab.sync(visible, build_model);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::ui::contract::verify_scene_file;
    use crate::ui::fighter_panel::{BoostPrompt, EffectList};
    use crate::ui::match_over::MatchOverOverlay;
    use crate::ui::pause::ControlsColumn;
    use crate::ui::select::{SelectScreen, SelectSideCard};

    fn godot_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("godot")
    }

    #[test]
    fn fight_hud_scene_matches_every_component_contract() {
        let mut expected = Vec::new();
        expected.extend_from_slice(FightHud::CONTRACT);
        expected.extend_from_slice(Clock::CONTRACT);
        expected.extend_from_slice(Announcement::CONTRACT);
        expected.extend_from_slice(Notice::CONTRACT);

        let result = verify_scene_file(&godot_root(), "ui/fight_hud.tscn", &expected);
        assert_eq!(result, Ok(()), "fight_hud.tscn contract failed: {result:?}");
    }

    #[test]
    fn fighter_panel_scene_matches_every_component_contract() {
        let mut expected = Vec::new();
        expected.extend_from_slice(FighterPanel::CONTRACT);
        expected.extend_from_slice(EffectList::CONTRACT);

        let result = verify_scene_file(&godot_root(), "ui/fighter_panel.tscn", &expected);
        assert_eq!(
            result,
            Ok(()),
            "fighter_panel.tscn contract failed: {result:?}"
        );
    }

    #[test]
    fn boost_prompt_scene_matches_component_contract() {
        let result =
            verify_scene_file(&godot_root(), "ui/boost_prompt.tscn", BoostPrompt::CONTRACT);
        assert_eq!(
            result,
            Ok(()),
            "boost_prompt.tscn contract failed: {result:?}"
        );
    }

    #[test]
    fn pause_match_over_and_controls_scenes_match_component_contracts() {
        let pause_res = verify_scene_file(
            &godot_root(),
            "ui/pause_overlay.tscn",
            PauseOverlay::CONTRACT,
        );
        assert_eq!(
            pause_res,
            Ok(()),
            "pause_overlay.tscn contract failed: {pause_res:?}"
        );

        let match_over_res = verify_scene_file(
            &godot_root(),
            "ui/match_over_overlay.tscn",
            MatchOverOverlay::CONTRACT,
        );
        assert_eq!(
            match_over_res,
            Ok(()),
            "match_over_overlay.tscn contract failed: {match_over_res:?}"
        );

        let col_res = verify_scene_file(
            &godot_root(),
            "ui/controls_column.tscn",
            ControlsColumn::CONTRACT,
        );
        assert_eq!(
            col_res,
            Ok(()),
            "controls_column.tscn contract failed: {col_res:?}"
        );
    }

    #[test]
    fn lab_overlay_scene_matches_component_contract() {
        let result = verify_scene_file(&godot_root(), "ui/lab_overlay.tscn", LabOverlay::CONTRACT);
        assert_eq!(
            result,
            Ok(()),
            "lab_overlay.tscn contract failed: {result:?}"
        );
    }

    #[test]
    fn select_scenes_match_component_contracts() {
        let screen_res = verify_scene_file(
            &godot_root(),
            "ui/select_screen.tscn",
            SelectScreen::CONTRACT,
        );
        assert_eq!(
            screen_res,
            Ok(()),
            "select_screen.tscn contract failed: {screen_res:?}"
        );

        let side_res = verify_scene_file(
            &godot_root(),
            "ui/select_side.tscn",
            SelectSideCard::CONTRACT,
        );
        assert_eq!(
            side_res,
            Ok(()),
            "select_side.tscn contract failed: {side_res:?}"
        );
    }
}
