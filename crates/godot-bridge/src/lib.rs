mod input_poller;
mod screen;
mod session;
mod ui;
mod visuals;

use combat_core::SIMULATION_HZ;
use godot::classes::{INode3D, InputEvent, Node3D};
use godot::prelude::*;

use crate::input_poller::InputPoller;
use crate::screen::{GameFlow, Screen};
use crate::ui::hud::FightHud;
use crate::ui::select::SelectScreen;
use crate::visuals::ArenaVisuals;

struct CursedArenaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for CursedArenaExtension {}

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct SimulationBridgeNode {
    flow: GameFlow,
    input_poller: InputPoller,
    visuals: Option<ArenaVisuals>,
    hud: Option<FightHud>,
    select: Option<SelectScreen>,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for SimulationBridgeNode {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            flow: GameFlow::new(),
            input_poller: InputPoller::default(),
            visuals: None,
            hud: None,
            select: None,
            base,
        }
    }

    fn ready(&mut self) {
        let cfg = *self.flow.session().game().arena().config();
        let mut parent = self.base().clone();
        self.visuals = Some(ArenaVisuals::build_and_attach(&mut parent, &cfg));
        self.hud = FightHud::build_and_attach(&mut parent);
        self.select = SelectScreen::build_and_attach(&mut parent);
        self.sync_outputs();
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        self.input_poller.latch(event);
    }

    fn physics_process(&mut self, _delta: f64) {
        let polled = self.input_poller.poll();
        self.flow.step(polled);
        self.sync_outputs();
    }
}

#[godot_api]
impl SimulationBridgeNode {
    #[func]
    pub fn simulation_hz(&self) -> u16 {
        SIMULATION_HZ
    }

    #[func]
    pub fn current_tick(&self) -> u32 {
        self.flow.session().game().arena().tick().0
    }
}

impl SimulationBridgeNode {
    fn sync_outputs(&mut self) {
        if let Some(visuals) = self.visuals.as_mut() {
            visuals.sync(self.flow.session().game().arena());
        }
        let in_fight = self.flow.screen() == Screen::Fight;
        if let Some(hud) = self.hud.as_mut() {
            hud.set_visible(in_fight);
            if in_fight {
                let session = self.flow.session();
                let model = session.hud_model();
                hud.sync(&model);
                hud.sync_pause(session.pause_model());
                hud.sync_match_over(session.match_over_model());
                let lab_visible = session.is_lab_visible();
                hud.sync_lab(lab_visible, || session.lab_model());
            }
        }
        if let Some(select) = self.select.as_mut() {
            select.sync(!in_fight, || self.flow.select_model());
        }
    }
}
