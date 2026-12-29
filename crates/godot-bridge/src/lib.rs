use combat_core::{SIMULATION_HZ, Tick};
use godot::classes::{INode3D, Node3D};
use godot::prelude::*;

struct CursedArenaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for CursedArenaExtension {}

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct SimulationBridgeNode {
    current_tick: Tick,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for SimulationBridgeNode {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            current_tick: Tick::default(),
            base,
        }
    }

    fn physics_process(&mut self, _delta: f64) {
        self.current_tick = self.current_tick.next();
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
        self.current_tick.0
    }
}
