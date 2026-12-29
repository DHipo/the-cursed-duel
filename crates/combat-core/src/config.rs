use core::fmt;

/// Validation error returned when constructing a simulation from invalid configuration parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    InvalidArenaRadius,
    InvalidPushboxDimensions,
    InvalidSpeed,
    InvalidDurationTicks,
    InvalidGravity,
    InvalidCameraParameter,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArenaRadius => {
                f.write_str("arena radius must be finite and greater than 4 * pushbox_radius")
            }
            Self::InvalidPushboxDimensions => {
                f.write_str("pushbox radius and height must be finite and positive")
            }
            Self::InvalidSpeed => {
                f.write_str("movement speeds and impulses must be finite and > 0")
            }
            Self::InvalidDurationTicks => f.write_str("duration ticks must be greater than zero"),
            Self::InvalidGravity => f.write_str("gravity must be finite and greater than zero"),
            Self::InvalidCameraParameter => {
                f.write_str("camera configuration parameter is invalid")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Circular grounded arena dimensions (meters).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArenaConfig {
    pub radius: f32,
}

impl ArenaConfig {
    #[must_use]
    pub const fn default_duel() -> Self {
        Self { radius: 18.0 }
    }
}

/// Core physics and BT3-style locomotion tuning parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FighterPhysicsConfig {
    pub pushbox_radius: f32,
    pub pushbox_height: f32,
    pub walk_forward_speed: f32,
    pub walk_backward_speed: f32,
    pub strafe_speed: f32,
    pub sidestep_speed: f32,
    pub sidestep_ticks: u16,
    pub sidestep_recovery_ticks: u16,
    pub homing_dash_speed: f32,
    pub homing_dash_max_ticks: u16,
    pub homing_dash_stop_distance: f32,
    pub dash_recovery_ticks: u16,
    pub jump_impulse: f32,
    pub gravity: f32,
    pub air_drift_accel: f32,
    pub air_max_horizontal_speed: f32,
}

impl FighterPhysicsConfig {
    #[must_use]
    pub const fn default_duel() -> Self {
        Self {
            pushbox_radius: 0.45,
            pushbox_height: 1.80,
            walk_forward_speed: 6.5,
            walk_backward_speed: 5.0,
            strafe_speed: 5.8,
            sidestep_speed: 14.0,
            sidestep_ticks: 10,
            sidestep_recovery_ticks: 6,
            homing_dash_speed: 18.5,
            homing_dash_max_ticks: 36,
            homing_dash_stop_distance: 1.5,
            dash_recovery_ticks: 7,
            jump_impulse: 10.5,
            gravity: 28.0,
            air_drift_accel: 12.0,
            air_max_horizontal_speed: 7.5,
        }
    }
}

/// Over-the-shoulder lock-on camera parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraConfig {
    pub shoulder_offset_right: f32,
    pub back_distance: f32,
    pub height_offset: f32,
    pub close_range_extra_height: f32,
    pub target_focus_weight: f32,
    pub wall_margin: f32,
    pub min_eye_height: f32,
    pub smoothing_hz: f32,
}

impl CameraConfig {
    #[must_use]
    pub const fn default_duel() -> Self {
        Self {
            shoulder_offset_right: 1.15,
            back_distance: 4.2,
            height_offset: 1.85,
            close_range_extra_height: 0.75,
            target_focus_weight: 0.68,
            wall_margin: 0.60,
            min_eye_height: 0.80,
            smoothing_hz: 14.0,
        }
    }
}

/// Complete Stage 1.1 simulation configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimConfig {
    pub arena: ArenaConfig,
    pub fighter: FighterPhysicsConfig,
    pub camera: CameraConfig,
}

impl SimConfig {
    #[must_use]
    pub const fn default_duel() -> Self {
        Self {
            arena: ArenaConfig::default_duel(),
            fighter: FighterPhysicsConfig::default_duel(),
            camera: CameraConfig::default_duel(),
        }
    }

    /// Validates all numeric invariants before constructing an [`crate::ArenaSimulation`].
    pub fn validate(&self) -> Result<(), ConfigError> {
        let f = &self.fighter;
        if !is_positive_finite(f.pushbox_radius) || !is_positive_finite(f.pushbox_height) {
            return Err(ConfigError::InvalidPushboxDimensions);
        }
        if !is_positive_finite(self.arena.radius) || self.arena.radius <= f.pushbox_radius * 4.0 {
            return Err(ConfigError::InvalidArenaRadius);
        }
        let speeds = [
            f.walk_forward_speed,
            f.walk_backward_speed,
            f.strafe_speed,
            f.sidestep_speed,
            f.homing_dash_speed,
            f.homing_dash_stop_distance,
            f.jump_impulse,
            f.air_drift_accel,
            f.air_max_horizontal_speed,
        ];
        if speeds.into_iter().any(|v| !is_positive_finite(v)) {
            return Err(ConfigError::InvalidSpeed);
        }
        if f.sidestep_ticks == 0
            || f.sidestep_recovery_ticks == 0
            || f.homing_dash_max_ticks == 0
            || f.dash_recovery_ticks == 0
        {
            return Err(ConfigError::InvalidDurationTicks);
        }
        if !is_positive_finite(f.gravity) {
            return Err(ConfigError::InvalidGravity);
        }

        let c = &self.camera;
        if !c.shoulder_offset_right.is_finite()
            || !is_positive_finite(c.back_distance)
            || !is_positive_finite(c.height_offset)
            || !c.close_range_extra_height.is_finite()
            || c.close_range_extra_height < 0.0
            || !c.target_focus_weight.is_finite()
            || !(0.0..=1.0).contains(&c.target_focus_weight)
            || !c.wall_margin.is_finite()
            || c.wall_margin < 0.0
            || !is_positive_finite(c.min_eye_height)
            || !is_positive_finite(c.smoothing_hz)
        {
            return Err(ConfigError::InvalidCameraParameter);
        }

        Ok(())
    }
}

impl Default for SimConfig {
    fn default() -> Self {
        Self::default_duel()
    }
}

fn is_positive_finite(value: f32) -> bool {
    value.is_finite() && value > 0.0
}
