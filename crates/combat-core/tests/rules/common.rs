use combat_core::*;

pub fn step_n(sim: &mut ArenaSimulation, count: usize, inputs: DualInputFrame) {
    for _ in 0..count {
        let _ = sim.step(inputs);
    }
}

pub fn p1_move(forward: f32, strafe: f32) -> DualInputFrame {
    DualInputFrame {
        p1: PlayerInputFrame {
            movement: LockOnMoveInput { forward, strafe },
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    }
}

pub fn close_range_duel() -> ArenaSimulation {
    let mut sim = ArenaSimulation::default_duel();
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            dash_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    step_n(&mut sim, 40, DualInputFrame::NEUTRAL);
    sim
}

pub fn close_range_with(p1_arch: FighterArchetype, p2_arch: FighterArchetype) -> ArenaSimulation {
    let mut sim = ArenaSimulation::default_duel();
    sim.set_archetypes(p1_arch, p2_arch);
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            dash_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    step_n(&mut sim, 40, DualInputFrame::NEUTRAL);
    sim
}

pub fn p1_tap_light() -> DualInputFrame {
    DualInputFrame {
        p1: PlayerInputFrame {
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    }
}

/// Lets a neutral technique finish its cast without boosting it.
pub fn finish_cast(sim: &mut ArenaSimulation) {
    while matches!(sim.p1().action, ActionState::Casting { .. }) {
        let _ = sim.step(DualInputFrame::NEUTRAL);
    }
}

pub fn current_move(state: &FighterState) -> Option<MoveId> {
    match state.action {
        ActionState::Attacking { move_id, .. }
        | ActionState::Casting { move_id, .. }
        | ActionState::ChargingHeavy { move_id, .. } => Some(move_id),
        _ => None,
    }
}

pub fn p1_only(p1: PlayerInputFrame) -> DualInputFrame {
    DualInputFrame {
        p1,
        p2: PlayerInputFrame::NEUTRAL,
    }
}

/// Steps from close range until P1's Rush1 connects and enters hitstop.
pub fn land_rush1_into_hitstop(
    p1_arch: FighterArchetype,
    p2_arch: FighterArchetype,
) -> ArenaSimulation {
    let mut sim = close_range_with(p1_arch, p2_arch);
    let _ = sim.step(p1_tap_light());
    let mut hit = false;
    for _ in 0..12 {
        let evs = sim.step(DualInputFrame::NEUTRAL);
        if evs.iter().any(|e| {
            matches!(
                e,
                CombatEvent::HitLanded {
                    attacker: FighterSlot::P1,
                    move_id: MoveId::Rush1,
                    ..
                }
            )
        }) {
            hit = true;
            break;
        }
    }
    assert!(hit, "{p1_arch:?} Rush1 did not connect");
    assert!(
        sim.p1().hitstop_ticks > 0,
        "{p1_arch:?} Rush1 did not enter hitstop"
    );
    sim
}
