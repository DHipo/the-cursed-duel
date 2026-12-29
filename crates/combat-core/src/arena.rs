mod actions;
mod consequences;
mod hits;
mod impact;
mod movement;
mod projectiles;
mod techniques;
#[cfg(test)]
mod tests;
mod vanish;

use glam::{Vec2, Vec3};

use crate::Tick;
use crate::camera::CameraPose;
use crate::combat::{ActionState, CombatEvent, CombatEvents};
use crate::config::{ConfigError, SimConfig};
use crate::economy::ENERGY_REGEN_INTERVAL_TICKS;
use crate::fighters::FighterArchetype;
use crate::frame_meter::{FrameMeter, FrameStateKind};
use crate::input::{DualInputFrame, FighterSlot};
use crate::locomotion::{FighterState, resolve_lock_on_xz};
use crate::projectiles::ProjectilePool;
use crate::rituals::RitualSpec;
use actions::advance_fighter_tick;
use consequences::{perform_ritual, run_move_triggers};
use hits::resolve_combat_collisions;
use impact::tick_planted_impacts;
use movement::{clamp_fighter_to_arena, resolve_pushboxes};
use projectiles::step_and_resolve_projectiles;
use vanish::try_stun_cancel_vanish;

const SPAWN_HALF_SEPARATION: f32 = 3.5;

/// Deterministic arena simulation holding both asymmetric fighters, projectiles,
/// camera, and Frame Meter.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaSimulation {
    tick: Tick,
    config: SimConfig,
    p1_archetype: FighterArchetype,
    p2_archetype: FighterArchetype,
    p1: FighterState,
    p2: FighterState,
    projectiles: ProjectilePool,
    camera: CameraPose,
    frame_meter: FrameMeter,
}

impl ArenaSimulation {
    /// Creates a new validated arena simulation at tick 0 (`Brawler` vs `ArcaneZoner`).
    pub fn new(config: SimConfig) -> Result<Self, ConfigError> {
        Self::with_archetypes(
            config,
            FighterArchetype::Brawler,
            FighterArchetype::ArcaneZoner,
        )
    }

    /// Creates a validated arena simulation with explicit P1 and P2 archetypes.
    pub fn with_archetypes(
        config: SimConfig,
        p1_archetype: FighterArchetype,
        p2_archetype: FighterArchetype,
    ) -> Result<Self, ConfigError> {
        config.validate()?;
        let (p1, p2) = initial_fighters(p1_archetype, p2_archetype);
        let camera = CameraPose::initial(&p1, &p2, &config);
        Ok(Self {
            tick: Tick::default(),
            config,
            p1_archetype,
            p2_archetype,
            p1,
            p2,
            projectiles: ProjectilePool::new(),
            camera,
            frame_meter: FrameMeter::new(),
        })
    }

    /// Creates a standard 1v1 duel simulation using validated default tuning parameters.
    #[must_use]
    pub fn default_duel() -> Self {
        let config = SimConfig::default_duel();
        let p1_arch = FighterArchetype::Brawler;
        let p2_arch = FighterArchetype::ArcaneZoner;
        let (p1, p2) = initial_fighters(p1_arch, p2_arch);
        let camera = CameraPose::initial(&p1, &p2, &config);
        Self {
            tick: Tick::default(),
            config,
            p1_archetype: p1_arch,
            p2_archetype: p2_arch,
            p1,
            p2,
            projectiles: ProjectilePool::new(),
            camera,
            frame_meter: FrameMeter::new(),
        }
    }

    /// Changes matchup archetypes and cleanly resets the duel.
    pub fn set_archetypes(&mut self, p1_arch: FighterArchetype, p2_arch: FighterArchetype) {
        self.p1_archetype = p1_arch;
        self.p2_archetype = p2_arch;
        self.reset();
    }

    /// Resets positions, HP, energy, projectiles, echoes, buffers, Frame Meter, and tick counter.
    pub fn reset(&mut self) {
        let (p1, p2) = initial_fighters(self.p1_archetype, self.p2_archetype);
        self.p1 = p1;
        self.p2 = p2;
        self.projectiles.clear();
        self.camera = CameraPose::initial(&self.p1, &self.p2, &self.config);
        self.frame_meter.reset();
        self.tick = Tick::default();
    }

    /// Advances the arena by one fixed 60 Hz tick without port priority.
    pub fn step(&mut self, inputs: DualInputFrame) -> CombatEvents {
        let mut events = CombatEvents::default();
        let current_tick = self.tick.0;

        // Phase 1: Input ingestion (always runs even during hitstop so combos are never dropped).
        self.p1.input_buffer.push(current_tick, inputs.p1);
        self.p2.input_buffer.push(current_tick, inputs.p2);

        let p1_prev_pos = self.p1.position;
        let p2_prev_pos = self.p2.position;
        let p1_prev_fwd = self.p1.facing;
        let p2_prev_fwd = self.p2.facing;

        // Defensive Guard-Cancel / Hitstun Vanish (energy-gated).
        try_stun_cancel_vanish(
            FighterSlot::P1,
            &mut self.p1,
            p2_prev_pos,
            p2_prev_fwd,
            inputs.p1,
            &self.config,
            &mut events,
        );
        try_stun_cancel_vanish(
            FighterSlot::P2,
            &mut self.p2,
            p1_prev_pos,
            p1_prev_fwd,
            inputs.p2,
            &self.config,
            &mut events,
        );

        // Phase 2: Cooldowns, Momentum timer, delayed echoes & hitstop gate.
        self.p1.vanish_cooldown_ticks = self.p1.vanish_cooldown_ticks.saturating_sub(1);
        self.p2.vanish_cooldown_ticks = self.p2.vanish_cooldown_ticks.saturating_sub(1);

        let p1_frozen = if self.p1.hitstop_ticks > 0 {
            self.p1.hitstop_ticks -= 1;
            self.p1.input_buffer.freeze_age_for_hitstop();
            true
        } else {
            tick_energy_and_effects(&mut self.p1, current_tick);
            false
        };
        let p2_frozen = if self.p2.hitstop_ticks > 0 {
            self.p2.hitstop_ticks -= 1;
            self.p2.input_buffer.freeze_age_for_hitstop();
            true
        } else {
            tick_energy_and_effects(&mut self.p2, current_tick);
            false
        };

        if !p1_frozen {
            tick_planted_impacts(
                &mut self.p1,
                &mut self.p2,
                current_tick,
                &self.config,
                &mut events,
            );
        }
        if !p2_frozen {
            tick_planted_impacts(
                &mut self.p2,
                &mut self.p1,
                current_tick,
                &self.config,
                &mut events,
            );
        }

        // Phase 3 & 4: Action transitions, BT3 techniques, cancel DAG, kinematics & homing.
        if !p1_frozen {
            advance_fighter_tick(
                FighterSlot::P1,
                &mut self.p1,
                p2_prev_pos,
                inputs.p1,
                current_tick,
                &self.config.fighter,
                &mut self.projectiles,
                &mut events,
            );
        }
        if !p2_frozen {
            advance_fighter_tick(
                FighterSlot::P2,
                &mut self.p2,
                p1_prev_pos,
                inputs.p2,
                current_tick,
                &self.config.fighter,
                &mut self.projectiles,
                &mut events,
            );
        }

        if !matches!(self.p1.action, ActionState::Vanish { .. })
            && !matches!(self.p2.action, ActionState::Vanish { .. })
        {
            resolve_pushboxes(&mut self.p1, &mut self.p2, &self.config.fighter);
        }

        let max_fighter_radius = self.config.arena.radius - self.config.fighter.pushbox_radius;
        clamp_fighter_to_arena(
            FighterSlot::P1,
            &mut self.p1,
            max_fighter_radius,
            &mut events,
        );
        clamp_fighter_to_arena(
            FighterSlot::P2,
            &mut self.p2,
            max_fighter_radius,
            &mut events,
        );

        let p1_post = self.p1.position;
        let p2_post = self.p2.position;
        if should_auto_lock_facing(self.p1.action) {
            self.p1.facing = resolve_lock_on_xz(p1_post, p2_post, self.p1.facing);
        }
        if should_auto_lock_facing(self.p2.action) {
            self.p2.facing = resolve_lock_on_xz(p2_post, p1_post, self.p2.facing);
        }

        // Phase 5: Simultaneous move triggers, then melee & projectile collisions.
        run_move_triggers(&mut self.p1, !p1_frozen, &mut self.p2, !p2_frozen);
        resolve_combat_collisions(
            &mut self.p1,
            &mut self.p2,
            current_tick,
            &self.config,
            &mut events,
        );
        step_and_resolve_projectiles(
            &mut self.projectiles,
            &mut self.p1,
            &mut self.p2,
            current_tick,
            &self.config,
            &mut events,
        );

        settle_knock_out(&mut self.p1);
        settle_knock_out(&mut self.p2);

        // Phase 6: Frame Meter sampling, camera update, and tick increment.
        if events.iter().any(|e| {
            matches!(
                e,
                CombatEvent::HitLanded { .. }
                    | CombatEvent::PerfectHit { .. }
                    | CombatEvent::AttackBlocked { .. }
            )
        }) {
            self.frame_meter.p1_advantage = Some(
                i32::from(self.p2.busy_ticks_remaining())
                    - i32::from(self.p1.busy_ticks_remaining()),
            );
        }
        self.frame_meter
            .p1
            .record(FrameStateKind::from_fighter(&self.p1));
        self.frame_meter
            .p2
            .record(FrameStateKind::from_fighter(&self.p2));

        self.camera.step(&self.p1, &self.p2, &self.config);
        self.tick = self.tick.next();
        events
    }

    /// Pays `ritual.price` and applies `ritual.effects` through the shared consequence pipeline.
    /// Returns `false` with no state change when the caster is knocked out or cannot pay an
    /// `Energy` price.
    pub fn perform_ritual(&mut self, slot: FighterSlot, ritual: &'static RitualSpec) -> bool {
        let (caster, rival) = match slot {
            FighterSlot::P1 => (&mut self.p1, &mut self.p2),
            FighterSlot::P2 => (&mut self.p2, &mut self.p1),
        };
        perform_ritual(slot, caster, rival, ritual)
    }

    #[must_use]
    pub const fn tick(&self) -> Tick {
        self.tick
    }

    #[must_use]
    pub const fn config(&self) -> &SimConfig {
        &self.config
    }

    #[must_use]
    pub const fn p1(&self) -> &FighterState {
        &self.p1
    }

    #[must_use]
    pub const fn p2(&self) -> &FighterState {
        &self.p2
    }

    #[must_use]
    pub const fn fighter(&self, slot: FighterSlot) -> &FighterState {
        match slot {
            FighterSlot::P1 => &self.p1,
            FighterSlot::P2 => &self.p2,
        }
    }

    /// Direct state access so tests can set up a scenario without playing it out.
    #[cfg(test)]
    pub(crate) const fn fighter_mut(&mut self, slot: FighterSlot) -> &mut FighterState {
        match slot {
            FighterSlot::P1 => &mut self.p1,
            FighterSlot::P2 => &mut self.p2,
        }
    }

    #[cfg(test)]
    pub(crate) const fn projectiles_mut(&mut self) -> &mut ProjectilePool {
        &mut self.projectiles
    }

    #[must_use]
    pub const fn projectiles(&self) -> &ProjectilePool {
        &self.projectiles
    }

    #[must_use]
    pub const fn camera(&self) -> &CameraPose {
        &self.camera
    }

    #[must_use]
    pub const fn frame_meter(&self) -> &FrameMeter {
        &self.frame_meter
    }

    #[must_use]
    pub fn horizontal_distance(&self) -> f32 {
        Vec2::new(
            self.p2.position.x - self.p1.position.x,
            self.p2.position.z - self.p1.position.z,
        )
        .length()
    }
}

fn initial_fighters(
    p1_arch: FighterArchetype,
    p2_arch: FighterArchetype,
) -> (FighterState, FighterState) {
    let p1 = FighterState::with_archetype(
        p1_arch,
        Vec3::new(0.0, 0.0, SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, -1.0),
    );
    let p2 = FighterState::with_archetype(
        p2_arch,
        Vec3::new(0.0, 0.0, -SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, 1.0),
    );
    (p1, p2)
}

/// Drops a defeated fighter for good. Hitstun and Knockdown finish first, so the last hit still
/// throws the body around before it lands here.
fn settle_knock_out(fighter: &mut FighterState) {
    if !fighter.is_knocked_out() {
        return;
    }
    fighter.planted.clear();
    if matches!(
        fighter.action,
        ActionState::Hitstun { .. } | ActionState::Knockdown { .. }
    ) {
        return;
    }
    fighter.action = ActionState::KnockedOut;
    fighter.velocity = Vec3::ZERO;
    fighter.position.y = 0.0;
}

const fn should_auto_lock_facing(action: ActionState) -> bool {
    matches!(
        action,
        ActionState::Locomotion(_)
            | ActionState::Casting { .. }
            | ActionState::ChargingHeavy { .. }
            | ActionState::Vanish { .. }
    )
}

/// Advances active effects and passive energy regeneration.
fn tick_energy_and_effects(fighter: &mut FighterState, current_tick: u32) {
    fighter.tick_effects();
    if current_tick % ENERGY_REGEN_INTERVAL_TICKS == ENERGY_REGEN_INTERVAL_TICKS - 1 {
        let regen = fighter.stats().energy_regen;
        fighter.gain_energy(regen);
    }
}
