mod input_poller;
mod visuals;

use combat_core::{ArenaSimulation, CombatEvent, FighterSlot, PlayerInputFrame, SIMULATION_HZ};
use godot::classes::{INode3D, Node3D};
use godot::prelude::*;

use crate::input_poller::{InputPoller, P2ControlMode};
use crate::visuals::ArenaVisuals;

struct CursedArenaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for CursedArenaExtension {}

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct SimulationBridgeNode {
    sim: ArenaSimulation,
    input_poller: InputPoller,
    p2_mode: P2ControlMode,
    paused: bool,
    last_event: String,
    visuals: Option<ArenaVisuals>,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for SimulationBridgeNode {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            sim: ArenaSimulation::default_duel(),
            input_poller: InputPoller::default(),
            p2_mode: P2ControlMode::DummyStand,
            paused: false,
            last_event: "Ready".to_owned(),
            visuals: None,
            base,
        }
    }

    fn ready(&mut self) {
        let cfg = *self.sim.config();
        let mut parent = self.base().clone();
        let mut visuals = ArenaVisuals::build_and_attach(&mut parent, &cfg);
        visuals.sync(&self.sim, self.paused, self.p2_mode, &self.last_event);
        self.visuals = Some(visuals);
    }

    fn physics_process(&mut self, _delta: f64) {
        let mut polled = self.input_poller.poll();

        if polled.debug.toggle_pause_just_pressed {
            self.paused = !self.paused;
        }
        if polled.debug.cycle_p2_mode_just_pressed {
            self.p2_mode = self.p2_mode.next();
            self.last_event = format!("P2 mode -> {}", self.p2_mode.label());
        }

        match self.p2_mode {
            P2ControlMode::DummyStand => polled.fighters.p2 = PlayerInputFrame::NEUTRAL,
            P2ControlMode::DummyAutoGuard => {
                polled.fighters.p2 = PlayerInputFrame {
                    guard_down: true,
                    ..PlayerInputFrame::NEUTRAL
                };
            }
            P2ControlMode::Manual2P => {}
        }

        if polled.debug.reset_just_pressed {
            self.sim.reset();
            self.last_event = "Arena reset".to_owned();
        } else if !self.paused || polled.debug.step_one_tick_just_pressed {
            let events = self.sim.step(polled.fighters);
            for event in events.iter() {
                self.last_event = format_event(event);
            }
        }

        if let Some(visuals) = self.visuals.as_mut() {
            visuals.sync(&self.sim, self.paused, self.p2_mode, &self.last_event);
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

fn slot_label(slot: FighterSlot) -> &'static str {
    match slot {
        FighterSlot::P1 => "P1",
        FighterSlot::P2 => "P2",
    }
}

fn format_event(event: CombatEvent) -> String {
    match event {
        CombatEvent::MoveStarted {
            attacker,
            move_id,
            charged,
        } => {
            if charged {
                format!("{} {} (CHARGED)", slot_label(attacker), move_id.label())
            } else {
                format!("{} {}", slot_label(attacker), move_id.label())
            }
        }
        CombatEvent::HitLanded {
            attacker,
            move_id,
            damage,
            guard_broken,
            ..
        } => {
            if guard_broken {
                format!(
                    "{} {} -> GUARD BREAK (-{damage} HP)",
                    slot_label(attacker),
                    move_id.label()
                )
            } else {
                format!(
                    "{} {} HIT (-{damage} HP)",
                    slot_label(attacker),
                    move_id.label()
                )
            }
        }
        CombatEvent::AttackBlocked {
            attacker, move_id, ..
        } => format!("{} {} BLOCKED", slot_label(attacker), move_id.label()),
        CombatEvent::Vanished { defender, behind } => {
            format!(
                "{} VANISH behind {}!",
                slot_label(defender),
                slot_label(behind)
            )
        }
        CombatEvent::Clashed => "CLASH!".to_owned(),
    }
}
