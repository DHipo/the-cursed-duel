use glam::{Vec2, Vec3};

use crate::Tick;
use crate::camera::CameraPose;
use crate::config::{ConfigError, FighterPhysicsConfig, SimConfig};
use crate::input::{DualInputFrame, FighterSlot};
use crate::locomotion::{FighterState, LocomotionState, advance_fighter, resolve_lock_on_xz};

const SPAWN_HALF_SEPARATION: f32 = 3.5;

/// Deterministic Stage 1.1 arena simulation holding both fighters and the lock-on camera.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaSimulation {
    tick: Tick,
    config: SimConfig,
    p1: FighterState,
    p2: FighterState,
    camera: CameraPose,
}

impl ArenaSimulation {
    /// Creates a new validated arena simulation at tick 0.
    pub fn new(config: SimConfig) -> Result<Self, ConfigError> {
        config.validate()?;
        let (p1, p2) = initial_fighters();
        let camera = CameraPose::initial(&p1, &p2, &config);
        Ok(Self {
            tick: Tick::default(),
            config,
            p1,
            p2,
            camera,
        })
    }

    /// Creates a standard 1v1 duel simulation using validated default tuning parameters.
    #[must_use]
    pub fn default_duel() -> Self {
        let config = SimConfig::default_duel();
        let (p1, p2) = initial_fighters();
        let camera = CameraPose::initial(&p1, &p2, &config);
        Self {
            tick: Tick::default(),
            config,
            p1,
            p2,
            camera,
        }
    }

    /// Resets positions, locomotion states, camera pose, and tick counter to spawn defaults.
    pub fn reset(&mut self) {
        let (p1, p2) = initial_fighters();
        self.p1 = p1;
        self.p2 = p2;
        self.camera = CameraPose::initial(&self.p1, &self.p2, &self.config);
        self.tick = Tick::default();
    }

    /// Advances the entire arena by one fixed 60 Hz tick without port priority.
    pub fn step(&mut self, inputs: DualInputFrame) {
        let p1_prev = self.p1.position;
        let p2_prev = self.p2.position;

        advance_fighter(&mut self.p1, p2_prev, inputs.p1, &self.config.fighter);
        advance_fighter(&mut self.p2, p1_prev, inputs.p2, &self.config.fighter);

        resolve_pushboxes(&mut self.p1, &mut self.p2, &self.config.fighter);

        let max_fighter_radius = self.config.arena.radius - self.config.fighter.pushbox_radius;
        clamp_fighter_to_arena(&mut self.p1, max_fighter_radius);
        clamp_fighter_to_arena(&mut self.p2, max_fighter_radius);

        let p1_post = self.p1.position;
        let p2_post = self.p2.position;
        self.p1.facing = resolve_lock_on_xz(p1_post, p2_post, self.p1.facing);
        self.p2.facing = resolve_lock_on_xz(p2_post, p1_post, self.p2.facing);

        self.camera.step(&self.p1, &self.p2, &self.config);
        self.tick = self.tick.next();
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

    #[must_use]
    pub const fn camera(&self) -> &CameraPose {
        &self.camera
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

fn initial_fighters() -> (FighterState, FighterState) {
    let p1 = FighterState::new(
        Vec3::new(0.0, 0.0, SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, -1.0),
    );
    let p2 = FighterState::new(
        Vec3::new(0.0, 0.0, -SPAWN_HALF_SEPARATION),
        Vec2::new(0.0, 1.0),
    );
    (p1, p2)
}

fn resolve_pushboxes(p1: &mut FighterState, p2: &mut FighterState, cfg: &FighterPhysicsConfig) {
    let vertically_overlapping = p1.position.y < p2.position.y + cfg.pushbox_height
        && p2.position.y < p1.position.y + cfg.pushbox_height;
    if !vertically_overlapping {
        return;
    }

    let min_sep = cfg.pushbox_radius * 2.0;
    let delta = Vec2::new(p2.position.x - p1.position.x, p2.position.z - p1.position.z);
    let dist = delta.length();

    if dist < min_sep {
        let axis = if dist > 1e-4 {
            delta / dist
        } else {
            p1.facing.normalize_or(Vec2::new(0.0, -1.0))
        };
        let half_overlap = (min_sep - dist) * 0.5;
        p1.position.x -= axis.x * half_overlap;
        p1.position.z -= axis.y * half_overlap;
        p2.position.x += axis.x * half_overlap;
        p2.position.z += axis.y * half_overlap;
    }

    let resolved_dist =
        Vec2::new(p2.position.x - p1.position.x, p2.position.z - p1.position.z).length();
    if resolved_dist <= cfg.homing_dash_stop_distance + 1e-4 {
        if matches!(p1.locomotion, LocomotionState::HomingDash { .. }) {
            p1.velocity = Vec3::ZERO;
            p1.locomotion = LocomotionState::DashRecovery {
                ticks_left: cfg.dash_recovery_ticks,
            };
        }
        if matches!(p2.locomotion, LocomotionState::HomingDash { .. }) {
            p2.velocity = Vec3::ZERO;
            p2.locomotion = LocomotionState::DashRecovery {
                ticks_left: cfg.dash_recovery_ticks,
            };
        }
    }
}

fn clamp_fighter_to_arena(fighter: &mut FighterState, max_radius: f32) {
    let pos_xz = Vec2::new(fighter.position.x, fighter.position.z);
    let len = pos_xz.length();
    if len <= max_radius {
        return;
    }

    let normal = pos_xz / len;
    let clamped = normal * max_radius;
    fighter.position.x = clamped.x;
    fighter.position.z = clamped.y;

    let outward_speed = fighter.velocity.x * normal.x + fighter.velocity.z * normal.y;
    if outward_speed > 0.0 {
        fighter.velocity.x -= normal.x * outward_speed;
        fighter.velocity.z -= normal.y * outward_speed;
    }

    if let LocomotionState::Airborne {
        velocity_xz,
        velocity_y,
    } = fighter.locomotion
    {
        let air_outward = velocity_xz.dot(normal);
        let adjusted_xz = if air_outward > 0.0 {
            velocity_xz - normal * air_outward
        } else {
            velocity_xz
        };
        fighter.locomotion = LocomotionState::Airborne {
            velocity_xz: adjusted_xz,
            velocity_y,
        };
    }
}
