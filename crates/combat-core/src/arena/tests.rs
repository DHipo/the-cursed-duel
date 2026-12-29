use super::actions::{try_eval_cancel_routes, try_eval_ground_starters};
use super::*;
use crate::combat::{AttackContact, HitstunKind};
use crate::fighters::{DEFAULT_GROUND_STARTERS, fighter_spec};
use crate::input::{LockOnMoveInput, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::moves::{MoveId, TechniqueRoute};
use crate::projectiles::{DelayedEcho, ECHO_DAMAGE, MAX_ACTIVE_PROJECTILES};

fn step_n(sim: &mut ArenaSimulation, count: usize, inputs: DualInputFrame) {
    for _ in 0..count {
        let _ = sim.step(inputs);
    }
}

fn p2_only(p2: PlayerInputFrame) -> DualInputFrame {
    DualInputFrame {
        p1: PlayerInputFrame::NEUTRAL,
        p2,
    }
}

/// P1 jabs a nearly defeated P2 at point-blank range.
fn jab_the_last_health_away() -> ArenaSimulation {
    let mut sim = ArenaSimulation::default_duel();
    sim.fighter_mut(FighterSlot::P1).position.z = 0.6;
    let p2 = sim.fighter_mut(FighterSlot::P2);
    p2.position.z = -0.6;
    p2.hp = 10;
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    for _ in 0..30 {
        if sim.p2().hp == 0 {
            break;
        }
        let _ = sim.step(DualInputFrame::NEUTRAL);
    }
    assert_eq!(sim.p2().hp, 0, "the jab must connect");
    sim
}

#[test]
fn fighter_at_zero_hp_ends_up_knocked_out_and_stays_down() {
    let mut sim = jab_the_last_health_away();
    assert!(sim.p2().is_knocked_out());
    step_n(&mut sim, 300, DualInputFrame::NEUTRAL);
    assert_eq!(sim.p2().action, ActionState::KnockedOut);
    assert_eq!(sim.p2().position.y, 0.0);
    assert!(!sim.p1().is_knocked_out());
}

#[test]
fn knocked_out_fighter_ignores_inputs_and_hits() {
    let mut sim = jab_the_last_health_away();
    step_n(&mut sim, 60, DualInputFrame::NEUTRAL);
    let everything = PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 1.0,
            strafe: 0.0,
        },
        jump_just_pressed: true,
        dash_just_pressed: true,
        light_just_pressed: true,
        heavy_just_pressed: true,
        heavy_down: true,
        guard_just_pressed: true,
        guard_down: true,
        technique_down: true,
        ..PlayerInputFrame::NEUTRAL
    };
    for _ in 0..60 {
        let events = sim.step(DualInputFrame {
            p1: PlayerInputFrame {
                light_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
            p2: everything,
        });
        assert_eq!(sim.p2().action, ActionState::KnockedOut);
        assert!(sim.p2().is_invulnerable());
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, CombatEvent::HitLanded { .. }))
        );
    }
}

#[test]
fn defeated_fighter_cannot_vanish_out_of_the_final_hit() {
    let mut sim = jab_the_last_health_away();
    let max_energy = sim.p2().stats().max_energy;
    sim.fighter_mut(FighterSlot::P2).energy = max_energy;
    let escape = p2_only(PlayerInputFrame {
        guard_down: true,
        guard_just_pressed: true,
        dash_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    });
    for _ in 0..40 {
        let events = sim.step(escape);
        assert!(events.is_empty(), "no vanish may be attempted at 0 HP");
    }
    assert_eq!(sim.p2().action, ActionState::KnockedOut);
}

#[test]
fn delayed_echo_wall_slam_and_blocked_chip_can_knock_out() {
    let echo = Some(DelayedEcho {
        attacker: FighterSlot::P1,
        ticks_left: 1,
        damage: ECHO_DAMAGE,
    });

    let mut by_echo = ArenaSimulation::default_duel();
    let p2 = by_echo.fighter_mut(FighterSlot::P2);
    p2.hp = 1;
    p2.pending_echo = echo;

    let mut by_chip = ArenaSimulation::default_duel();
    let p2 = by_chip.fighter_mut(FighterSlot::P2);
    p2.hp = 1;
    p2.pending_echo = echo;
    p2.action = ActionState::Guarding { blockstun_ticks: 9 };

    let mut by_wall = ArenaSimulation::default_duel();
    let p2 = by_wall.fighter_mut(FighterSlot::P2);
    p2.hp = 1;
    p2.position = Vec3::new(0.0, 0.0, -30.0);
    p2.action = ActionState::Hitstun {
        kind: HitstunKind::HeavyKnockback,
        ticks_left: 20,
        velocity: Vec3::new(0.0, 3.0, -18.0),
    };

    for (cause, mut sim) in [("echo", by_echo), ("chip", by_chip), ("wall", by_wall)] {
        step_n(&mut sim, 120, DualInputFrame::NEUTRAL);
        assert_eq!(sim.p2().hp, 0, "{cause}");
        assert_eq!(sim.p2().action, ActionState::KnockedOut, "{cause}");
    }
}

#[test]
fn survivor_can_still_move_after_the_knock_out() {
    let mut sim = jab_the_last_health_away();
    step_n(&mut sim, 60, DualInputFrame::NEUTRAL);
    let before = sim.p1().position;
    step_n(
        &mut sim,
        30,
        DualInputFrame {
            p1: PlayerInputFrame {
                movement: LockOnMoveInput {
                    forward: -1.0,
                    strafe: 0.0,
                },
                ..PlayerInputFrame::NEUTRAL
            },
            p2: PlayerInputFrame::NEUTRAL,
        },
    );
    assert!(sim.p1().position.distance(before) > 1.0);
}

#[test]
fn clash_next_to_the_wall_keeps_both_fighters_inside() {
    let mut sim = ArenaSimulation::default_duel();
    let limit = sim.config.arena.radius - sim.config.fighter.pushbox_radius;
    sim.p1.position = Vec3::new(0.0, 0.0, limit);
    sim.p2.position = Vec3::new(0.0, 0.0, limit - 1.1);
    for fighter in [&mut sim.p1, &mut sim.p2] {
        fighter.action = ActionState::attack(MoveId::Rush1);
    }
    let mut clashed = false;
    for _ in 0..10 {
        clashed |= sim
            .step(DualInputFrame::NEUTRAL)
            .contains(&CombatEvent::Clashed);
        for fighter in [sim.p1(), sim.p2()] {
            let radius = fighter.position.x.hypot(fighter.position.z);
            assert!(radius <= limit + 1e-3, "{radius} > {limit}");
        }
    }
    assert!(clashed);
}

#[test]
fn event_buffer_fits_the_busiest_tick() {
    // Upper bound per fighter: a vanish attempt, an echo, a refused technique plus the move that
    // comes out instead, a wall slam, and a melee result. Projectiles add one event each.
    let per_fighter = 6;
    let mut events = CombatEvents::default();
    for _ in 0..per_fighter * 2 + MAX_ACTIVE_PROJECTILES {
        events.push(CombatEvent::Clashed);
    }
    assert_eq!(events.dropped(), 0);
    events.push(CombatEvent::Clashed);
    assert_eq!(events.dropped(), 1);
}

#[test]
fn lethal_hit_clears_pending_echo_immediately() {
    let mut sim = ArenaSimulation::default_duel();
    sim.fighter_mut(FighterSlot::P1).position.z = 0.6;
    let p2 = sim.fighter_mut(FighterSlot::P2);
    p2.position.z = -0.6;
    p2.hp = 10;
    p2.pending_echo = Some(DelayedEcho {
        attacker: FighterSlot::P1,
        ticks_left: 5,
        damage: ECHO_DAMAGE,
    });
    let _ = sim.step(DualInputFrame {
        p1: PlayerInputFrame {
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: PlayerInputFrame::NEUTRAL,
    });
    for _ in 0..30 {
        if sim.p2().hp == 0 {
            break;
        }
        let _ = sim.step(DualInputFrame::NEUTRAL);
    }
    assert_eq!(sim.p2().hp, 0);
    assert!(matches!(sim.p2().action, ActionState::Hitstun { .. }));
    assert!(sim.p2().pending_echo.is_none());
    for _ in 0..20 {
        let events = sim.step(DualInputFrame::NEUTRAL);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, CombatEvent::DelayedDetonation { .. }))
        );
    }
}

#[test]
fn directional_and_plain_techniques_both_work_from_neutral_and_cancel() {
    const TABLE: [TechniqueRoute; 2] = [
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::LIGHT,
            move_id: MoveId::ShockwaveSlam,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
    ];
    let plain_press = PlayerInputFrame {
        technique_down: true,
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    };
    let toward_press = PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 1.0,
            strafe: 0.0,
        },
        ..plain_press
    };

    let max_energy = fighter_spec(FighterArchetype::VesselBrawler)
        .stats
        .max_energy;
    let make_fighter = |energy| {
        let mut f = FighterState::with_archetype(
            FighterArchetype::VesselBrawler,
            Vec3::ZERO,
            Vec2::new(0.0, -1.0),
        );
        f.energy = energy;
        f
    };

    // Free movement: plain picks EchoSlab, toward picks ShockwaveSlam.
    let mut f = make_fighter(max_energy);
    f.input_buffer.push(1, plain_press);
    let mut events = CombatEvents::default();
    let action = try_eval_ground_starters(
        FighterSlot::P1,
        &mut f,
        &TABLE,
        &DEFAULT_GROUND_STARTERS,
        plain_press,
        1,
        &mut events,
    );
    assert!(matches!(
        action,
        Some(ActionState::Casting {
            move_id: MoveId::EchoSlab,
            ..
        })
    ));

    let mut f = make_fighter(max_energy);
    f.input_buffer.push(1, toward_press);
    let mut events = CombatEvents::default();
    let action = try_eval_ground_starters(
        FighterSlot::P1,
        &mut f,
        &TABLE,
        &DEFAULT_GROUND_STARTERS,
        toward_press,
        1,
        &mut events,
    );
    assert!(matches!(
        action,
        Some(ActionState::Casting {
            move_id: MoveId::ShockwaveSlam,
            ..
        })
    ));

    // Cancel from Rush1: plain picks EchoSlab, toward picks ShockwaveSlam (instant).
    let rush1_routes = fighter_spec(FighterArchetype::VesselBrawler).cancel_routes(MoveId::Rush1);

    let mut f = make_fighter(max_energy);
    f.input_buffer.push(1, plain_press);
    let mut events = CombatEvents::default();
    let action = try_eval_cancel_routes(
        FighterSlot::P1,
        &mut f,
        MoveId::Rush1,
        6,
        AttackContact::HitConfirmed,
        &TABLE,
        rush1_routes,
        plain_press,
        1,
        &mut events,
    );
    assert!(matches!(
        action,
        Some(ActionState::Attacking {
            move_id: MoveId::EchoSlab,
            tick: 1,
            ..
        })
    ));

    let mut f = make_fighter(max_energy);
    f.input_buffer.push(1, toward_press);
    let mut events = CombatEvents::default();
    let action = try_eval_cancel_routes(
        FighterSlot::P1,
        &mut f,
        MoveId::Rush1,
        6,
        AttackContact::HitConfirmed,
        &TABLE,
        rush1_routes,
        toward_press,
        1,
        &mut events,
    );
    assert!(matches!(
        action,
        Some(ActionState::Attacking {
            move_id: MoveId::ShockwaveSlam,
            tick: 1,
            ..
        })
    ));

    // Buffered direction is preserved even when evaluated on a later neutral tick.
    let mut f = make_fighter(max_energy);
    f.input_buffer.push(1, toward_press);
    f.input_buffer.push(2, PlayerInputFrame::NEUTRAL);
    let mut events = CombatEvents::default();
    let action = try_eval_cancel_routes(
        FighterSlot::P1,
        &mut f,
        MoveId::Rush1,
        6,
        AttackContact::HitConfirmed,
        &TABLE,
        rush1_routes,
        PlayerInputFrame::NEUTRAL,
        2,
        &mut events,
    );
    assert!(matches!(
        action,
        Some(ActionState::Attacking {
            move_id: MoveId::ShockwaveSlam,
            tick: 1,
            ..
        })
    ));

    // Unaffordable directional technique consumes the press, emits InsufficientEnergy,
    // and starts nothing else that tick.
    let mut f = make_fighter(250);
    f.input_buffer.push(1, toward_press);
    let mut events = CombatEvents::default();
    let action = try_eval_ground_starters(
        FighterSlot::P1,
        &mut f,
        &TABLE,
        &DEFAULT_GROUND_STARTERS,
        toward_press,
        1,
        &mut events,
    );
    assert_eq!(action, None);
    assert!(events.iter().any(|e| matches!(
        e,
        CombatEvent::InsufficientEnergy {
            fighter: FighterSlot::P1,
            required: 280,
            current: 250,
        }
    )));
    assert!(
        !f.input_buffer
            .has_unconsumed_press(1, 8, ButtonMask::LIGHT, None)
    );
}
