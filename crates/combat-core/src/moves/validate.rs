use crate::moves::{
    Action, CancelRoute, MoveId, MoveMotion, MoveSpec, StarterRoute, TechniqueRoute, move_spec,
};

/// Maximum distinct strikes per move (tracked by the `u8` bitmask `strikes_spent`).
const MAX_STRIKES_PER_MOVE: usize = 8;

/// Validates a move's timeline, action invariants, motion, cancel routes, and technique window.
pub fn validate_move_spec(spec: &MoveSpec) -> Result<(), &'static str> {
    if spec.total_ticks() == 0 {
        return Err("move has zero total ticks");
    }
    if !spec.turn_per_tick.is_finite() || spec.turn_per_tick < 0.0 {
        return Err("move turn_per_tick must be finite and non-negative");
    }
    match spec.motion {
        MoveMotion::Stationary => {}
        MoveMotion::StartupStep {
            speed,
            stop_distance,
        }
        | MoveMotion::Pursuit3D {
            speed,
            stop_distance,
        } => {
            if !speed.is_finite() || speed <= 0.0 {
                return Err("move motion speed must be finite and positive");
            }
            if !stop_distance.is_finite() || stop_distance < 0.0 {
                return Err("move stop_distance must be finite and non-negative");
            }
        }
    }

    if spec.active == 0 && !spec.actions.is_empty() {
        return Err("action scheduled on a move with zero active ticks");
    }
    let first_active = spec.startup.saturating_add(1);
    let last_active = spec.startup.saturating_add(spec.active);
    let mut prev_tick = 0_u16;
    let mut strike_count = 0_usize;

    for timed in spec.actions {
        if timed.tick < first_active || timed.tick > last_active {
            return Err("action tick outside active frames");
        }
        if timed.tick < prev_tick {
            return Err("move actions must be in non-decreasing tick order");
        }
        prev_tick = timed.tick;

        match timed.action {
            Action::Strike(area, impact) => {
                strike_count += 1;
                if strike_count > MAX_STRIKES_PER_MOVE {
                    return Err("move exceeds maximum strike count");
                }
                if !area.radius.is_finite() || area.radius <= 0.0 {
                    return Err("strike hitbox radius must be positive");
                }
                if let Some(charged) = impact.when_charged
                    && charged.damage < impact.damage
                {
                    return Err("charged impact deals less damage than uncharged");
                }
            }
            Action::Shoot(proj) => {
                if !proj.radius.is_finite() || proj.radius <= 0.0 {
                    return Err("projectile radius must be positive");
                }
                if proj.lifetime_ticks == 0 {
                    return Err("projectile lifetime must be positive");
                }
                if !proj.speed.is_finite() || proj.speed <= 0.0 {
                    return Err("projectile speed must be positive");
                }
            }
            Action::Trigger(_) => {}
        }
    }

    validate_cancel_routes(spec.total_ticks(), spec.cancel_routes)?;
    if let Some(window) = spec.technique_window
        && (window.start_tick < 1
            || window.start_tick > window.end_tick
            || window.end_tick > spec.total_ticks())
    {
        return Err("technique cancel window out of bounds");
    }
    Ok(())
}

/// Validates a fighter's grounded technique table: unique triggers, directional routes before
/// plain ones of the same button, and valid energy costs for `max_energy`.
pub fn validate_technique_routes(
    routes: &[TechniqueRoute],
    max_energy: u16,
) -> Result<(), &'static str> {
    validate_technique_routes_with(routes, max_energy, move_spec)
}

pub(super) fn validate_technique_routes_with(
    routes: &[TechniqueRoute],
    max_energy: u16,
    lookup_move: fn(MoveId) -> &'static MoveSpec,
) -> Result<(), &'static str> {
    for (i, a) in routes.iter().enumerate() {
        let spec = lookup_move(a.move_id);
        if spec.energy_cost < 1 || spec.energy_cost > max_energy {
            return Err("technique energy cost out of range");
        }
        for b in &routes[i + 1..] {
            if a.button != b.button {
                continue;
            }
            if a.direction.is_none() && b.direction.is_some() {
                return Err("plain technique route precedes directional route of the same button");
            }
            if a.direction == b.direction {
                return Err("duplicate technique trigger");
            }
        }
    }
    Ok(())
}

/// Validates that starter routes are ordered without shadowing or duplicate triggers.
pub fn validate_starter_routes(routes: &[StarterRoute]) -> Result<(), &'static str> {
    for (i, a) in routes.iter().enumerate() {
        for b in &routes[i + 1..] {
            if a.trigger.button() != b.trigger.button() {
                continue;
            }
            if a.trigger.specificity() < b.trigger.specificity() {
                return Err("lower-specificity starter route precedes higher-specificity route");
            }
            if a.trigger == b.trigger {
                return Err("duplicate starter trigger");
            }
        }
    }
    Ok(())
}

/// Validates cancel route windows and prevents shadowing or duplicate overlapping triggers.
pub fn validate_cancel_routes(
    total_ticks: u16,
    routes: &[CancelRoute],
) -> Result<(), &'static str> {
    for (i, a) in routes.iter().enumerate() {
        if a.start_tick < 1 || a.start_tick > a.end_tick || a.end_tick > total_ticks {
            return Err("cancel route window out of bounds");
        }
        for b in &routes[i + 1..] {
            if a.trigger.button() != b.trigger.button() {
                continue;
            }
            let overlaps = a.start_tick.max(b.start_tick) <= a.end_tick.min(b.end_tick);
            if !overlaps {
                continue;
            }
            if a.trigger.specificity() < b.trigger.specificity() {
                return Err("lower-specificity cancel route precedes higher-specificity route");
            }
            if a.trigger == b.trigger {
                return Err("duplicate cancel trigger on overlapping ticks");
            }
        }
    }
    Ok(())
}
