mod input_poller;
mod visuals;

use combat_core::{ArenaSimulation, SIMULATION_HZ};
use godot::classes::{INode3D, Node3D};
use godot::prelude::*;

use crate::input_poller::InputPoller;
use crate::visuals::ArenaVisuals;

struct CursedArenaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for CursedArenaExtension {}

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct SimulationBridgeNode {
    sim: ArenaSimulation,
    input_poller: InputPoller,
    paused: bool,
    visuals: Option<ArenaVisuals>,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for SimulationBridgeNode {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            sim: ArenaSimulation::default_duel(),
            input_poller: InputPoller::default(),
            paused: false,
            visuals: None,
            base,
        }
    }

    fn ready(&mut self) {
        let cfg = *self.sim.config();
        let mut parent = self.base().clone();
        let mut visuals = ArenaVisuals::build_and_attach(&mut parent, &cfg);
        visuals.sync(&self.sim, self.paused);
        self.visuals = Some(visuals);
    }

    fn physics_process(&mut self, _delta: f64) {
        let polled = self.input_poller.poll();

        if polled.debug.toggle_pause_just_pressed {
            self.paused = !self.paused;
        }
        if polled.debug.reset_just_pressed {
            self.sim.reset();
        } else if !self.paused || polled.debug.step_one_tick_just_pressed {
            self.sim.step(polled.fighters);
        }

        if let Some(visuals) = self.visuals.as_mut() {
            visuals.sync(&self.sim, self.paused);
        }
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
        self.sim.tick().0
    }
}
