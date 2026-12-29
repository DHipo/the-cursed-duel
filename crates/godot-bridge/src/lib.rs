mod hud_bars;
mod input_poller;
mod visuals;

use combat_core::{
    AiBrain, CombatEvent, FighterSlot, MatchSimulation, PlayerInputFrame, SIMULATION_HZ,
};
use godot::classes::{INode3D, InputEvent, Node3D};
use godot::prelude::*;

use crate::hud_bars::slot_label;
use crate::input_poller::{InputPoller, MatchupPreset, P2ControlMode};
use crate::visuals::ArenaVisuals;

struct CursedArenaExtension;

#[gdextension]
unsafe impl ExtensionLibrary for CursedArenaExtension {}

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct SimulationBridgeNode {
    game: MatchSimulation,
    input_poller: InputPoller,
    p2_mode: P2ControlMode,
    p2_brain: Option<AiBrain>,
    /// Seeds the AI, so every match plays differently but can be reproduced.
    matches_started: u32,
    matchup: MatchupPreset,
    paused: bool,
    last_event: String,
    visuals: Option<ArenaVisuals>,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for SimulationBridgeNode {
    fn init(base: Base<Node3D>) -> Self {
        let matchup = MatchupPreset::default();
        let (p1_arch, p2_arch) = matchup.archetypes();
        Self {
            game: MatchSimulation::new(p1_arch, p2_arch),
            input_poller: InputPoller::default(),
            p2_mode: P2ControlMode::default(),
            p2_brain: None,
            matches_started: 0,
            matchup,
            paused: false,
            last_event: "Ready".to_owned(),
            visuals: None,
            base,
        }
    }

    fn ready(&mut self) {
        let cfg = *self.game.arena().config();
        let mut parent = self.base().clone();
        let mut visuals = ArenaVisuals::build_and_attach(&mut parent, &cfg);
        visuals.sync(
            &self.game,
            self.paused,
            self.p2_mode,
            self.matchup,
            &self.last_event,
        );
        self.visuals = Some(visuals);
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        self.input_poller.latch(event);
    }

    fn physics_process(&mut self, _delta: f64) {
        let polled = self.input_poller.poll();

        if polled.debug.toggle_pause_just_pressed {
            self.paused = !self.paused;
        }
        if polled.debug.cycle_p2_mode_just_pressed {
            self.p2_mode = self.p2_mode.next();
            self.wake_p2_brain();
            self.last_event = format!("P2 mode -> {}", self.p2_mode.label());
        }
        if polled.debug.cycle_matchup_just_pressed {
            self.matchup = self.matchup.next();
            let (p1_arch, p2_arch) = self.matchup.archetypes();
            self.game.set_archetypes(p1_arch, p2_arch);
            self.wake_p2_brain();
            self.last_event = format!("Matchup -> {}", self.matchup.label());
        }

        if polled.debug.reset_just_pressed {
            self.game.restart();
            self.wake_p2_brain();
            self.last_event = "Match restarted".to_owned();
        } else if !self.paused || polled.debug.step_one_tick_just_pressed {
            let mut inputs = polled.fighters;
            inputs.p2 = self.p2_input(inputs.p2);
            let events = self.game.step(inputs);
            for event in events.iter() {
                self.last_event = format_event(event);
            }
        }

        if let Some(visuals) = self.visuals.as_mut() {
            if polled.debug.toggle_lab_text_just_pressed {
                visuals.toggle_lab_text();
            }
            visuals.sync(
                &self.game,
                self.paused,
                self.p2_mode,
                self.matchup,
                &self.last_event,
            );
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
        self.game.arena().tick().0
    }
}

impl SimulationBridgeNode {
    /// Gives P2 a fresh AI when its mode asks for one. Call it whenever a match or mode starts.
    fn wake_p2_brain(&mut self) {
        self.matches_started = self.matches_started.wrapping_add(1);
        self.p2_brain = match self.p2_mode {
            P2ControlMode::Ai(level) => Some(AiBrain::new(level, self.matches_started)),
            P2ControlMode::DummyStand | P2ControlMode::DummyAutoGuard | P2ControlMode::Manual2P => {
                None
            }
        };
    }

    /// Only called on ticks that are simulated, so a paused AI does not keep watching.
    fn p2_input(&mut self, manual: PlayerInputFrame) -> PlayerInputFrame {
        match (self.p2_mode, self.p2_brain.as_mut()) {
            (P2ControlMode::Manual2P, _) => manual,
            (P2ControlMode::DummyAutoGuard, _) => PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            },
            (P2ControlMode::Ai(_), Some(brain)) => {
                brain.decide_in_match(&self.game, FighterSlot::P2)
            }
            (P2ControlMode::Ai(_), None) | (P2ControlMode::DummyStand, _) => {
                PlayerInputFrame::NEUTRAL
            }
        }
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
        CombatEvent::TechniqueUsed {
            attacker,
            move_id,
            energy_spent,
        } => format!(
            "{} TECHNIQUE {} (-{energy_spent} CE)",
            slot_label(attacker),
            move_id.label()
        ),
        CombatEvent::InsufficientEnergy {
            fighter,
            required,
            current,
        } => format!("{} NO CE! ({current}/{required})", slot_label(fighter)),
        CombatEvent::CastBoosted { caster, power } => {
            format!("{} CAST {}!", slot_label(caster), power.label())
        }
        CombatEvent::BoostMissed { caster } => {
            format!("{} boost missed (power locked)", slot_label(caster))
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
        CombatEvent::CriticalFlash {
            attacker, damage, ..
        } => format!(
            "{} CRITICAL FLASH!! (-{damage} HP, ZONE ON!)",
            slot_label(attacker)
        ),
        CombatEvent::DelayedDetonation {
            attacker,
            damage,
            blocked,
            ..
        } => {
            if blocked {
                format!("{} ECHO CHIP (-{damage} HP)", slot_label(attacker))
            } else {
                format!("{} DELAYED ECHO! (-{damage} HP)", slot_label(attacker))
            }
        }
        CombatEvent::WallSlam { victim, damage } => {
            format!("WALL SLAM on {}! (-{damage} HP)", slot_label(victim))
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
