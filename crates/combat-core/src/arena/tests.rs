use super::actions::{try_eval_cancel_routes, try_eval_ground_starters};
use super::*;
use crate::combat::{AttackContact, HitstunKind};
use crate::fighters::brawler::ECHO_DETONATION;
use crate::fighters::{DEFAULT_GROUND_STARTERS, fighter_spec};
use crate::impact::PlantedImpact;
use crate::input::{LockOnMoveInput, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::moves::{MoveId, TechniqueRoute};
use crate::projectiles::MAX_ACTIVE_PROJECTILES;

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
    let echo = PlantedImpact {
        attacker: FighterSlot::P1,
        ticks_left: 1,
        impact: &ECHO_DETONATION,
        damage: ECHO_DETONATION.damage,
    };

    let mut by_echo = ArenaSimulation::default_duel();
    let p2 = by_echo.fighter_mut(FighterSlot::P2);
    p2.hp = 1;
    p2.planted.plant(echo);

    let mut by_chip = ArenaSimulation::default_duel();
    let p2 = by_chip.fighter_mut(FighterSlot::P2);
    p2.hp = 1;
    p2.planted.plant(echo);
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
    p2.planted.plant(PlantedImpact {
        attacker: FighterSlot::P1,
        ticks_left: 5,
        impact: &ECHO_DETONATION,
        damage: ECHO_DETONATION.damage,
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
    assert!(!sim.p2().has_planted_impact());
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

    let max_energy = fighter_spec(FighterArchetype::Brawler).stats.max_energy;
    let make_fighter = |energy| {
        let mut f = FighterState::with_archetype(
            FighterArchetype::Brawler,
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
    let rush1_routes = fighter_spec(FighterArchetype::Brawler).cancel_routes(MoveId::Rush1);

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

#[test]
fn two_planted_impacts_both_detonate_and_fifth_replaces_closest() {
    use crate::impact::{Impact, MAX_PLANTED_IMPACTS, Reaction};

    const fn planted_hit(damage: u16) -> Impact {
        Impact {
            damage,
            hitstop: 2,
            blockstun: 6,
            reaction: Reaction::Stun {
                kind: HitstunKind::Light,
                ticks: 8,
                push: 0.0,
                lift: 0.0,
            },
            ..Impact::DEFAULT
        }
    }

    static IMPACT_A: Impact = planted_hit(30);
    static IMPACT_B: Impact = planted_hit(45);
    static IMPACT_10: Impact = planted_hit(10);
    static IMPACT_20: Impact = planted_hit(20);
    static IMPACT_30: Impact = planted_hit(30);
    static IMPACT_40: Impact = planted_hit(40);
    static IMPACT_50: Impact = planted_hit(50);

    // Two different impacts planted a few ticks apart both detonate.
    let mut sim = ArenaSimulation::default_duel();
    let max_hp = sim.p2().hp;
    sim.fighter_mut(FighterSlot::P2)
        .planted
        .plant(PlantedImpact {
            attacker: FighterSlot::P1,
            ticks_left: 6,
            impact: &IMPACT_A,
            damage: IMPACT_A.damage,
        });
    step_n(&mut sim, 2, DualInputFrame::NEUTRAL);
    sim.fighter_mut(FighterSlot::P2)
        .planted
        .plant(PlantedImpact {
            attacker: FighterSlot::P1,
            ticks_left: 6,
            impact: &IMPACT_B,
            damage: IMPACT_B.damage,
        });
    assert_eq!(sim.p2().planted.len(), 2);

    let mut detonations = Vec::new();
    for _ in 0..20 {
        for event in sim.step(DualInputFrame::NEUTRAL).iter() {
            if let CombatEvent::DelayedDetonation {
                damage,
                blocked: false,
                ..
            } = event
            {
                detonations.push(damage);
            }
        }
    }
    assert_eq!(detonations, vec![30, 45]);
    assert_eq!(sim.p2().hp, max_hp - 75);
    assert!(!sim.p2().has_planted_impact());

    // Planting a fifth impact replaces the one closest to detonating (ticks_left = 3).
    let mut full = ArenaSimulation::default_duel();
    let full_hp = full.p2().hp;
    let p2 = full.fighter_mut(FighterSlot::P2);
    for (impact, ticks_left) in [
        (&IMPACT_10, 10),
        (&IMPACT_20, 3),
        (&IMPACT_30, 8),
        (&IMPACT_40, 6),
    ] {
        p2.planted.plant(PlantedImpact {
            attacker: FighterSlot::P1,
            ticks_left,
            impact,
            damage: impact.damage,
        });
    }
    assert_eq!(p2.planted.len(), MAX_PLANTED_IMPACTS);

    p2.planted.plant(PlantedImpact {
        attacker: FighterSlot::P1,
        ticks_left: 12,
        impact: &IMPACT_50,
        damage: IMPACT_50.damage,
    });
    assert_eq!(p2.planted.len(), MAX_PLANTED_IMPACTS);

    let mut fired = Vec::new();
    for _ in 0..30 {
        for event in full.step(DualInputFrame::NEUTRAL).iter() {
            if let CombatEvent::DelayedDetonation {
                damage,
                blocked: false,
                ..
            } = event
            {
                fired.push(damage);
            }
        }
    }
    assert_eq!(fired, vec![40, 30, 10, 50]);
    assert_eq!(full.p2().hp, full_hp - (40 + 30 + 10 + 50));
}

#[test]
fn planted_impact_applies_its_own_then_effect_on_rival_only_on_clean_hit() {
    use crate::effects::{EffectSpec, Modifier};
    use crate::impact::{Consequence, Impact, Reaction, Target};

    static MARK: EffectSpec = EffectSpec {
        label: "MARCA",
        duration_ticks: 40,
        modifiers: &[Modifier::DamageTaken(25)],
    };
    static PLANT_WITH_MARK: Impact = Impact {
        damage: 25,
        block_damage: 5,
        hitstop: 4,
        blockstun: 8,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 10,
            push: 0.0,
            lift: 0.0,
        },
        then: &[Consequence::Apply(Target::Rival, &MARK)],
        ..Impact::DEFAULT
    };

    // Unblocked detonation applies MARK to rival.
    let mut clean = ArenaSimulation::default_duel();
    clean
        .fighter_mut(FighterSlot::P2)
        .planted
        .plant(PlantedImpact {
            attacker: FighterSlot::P1,
            ticks_left: 2,
            impact: &PLANT_WITH_MARK,
            damage: PLANT_WITH_MARK.damage,
        });
    let _ = clean.step(DualInputFrame::NEUTRAL);
    assert_eq!(clean.p2().effect_ticks_left(&MARK), None);
    let evs = clean.step(DualInputFrame::NEUTRAL);
    assert!(evs.contains(&CombatEvent::DelayedDetonation {
        attacker: FighterSlot::P1,
        defender: FighterSlot::P2,
        damage: 25,
        blocked: false,
    }));
    assert_eq!(
        clean.p2().effect_ticks_left(&MARK),
        Some(MARK.duration_ticks)
    );

    // Blocked detonation does not apply MARK.
    let mut blocked = ArenaSimulation::default_duel();
    let p2 = blocked.fighter_mut(FighterSlot::P2);
    p2.action = ActionState::Guarding { blockstun_ticks: 0 };
    p2.planted.plant(PlantedImpact {
        attacker: FighterSlot::P1,
        ticks_left: 1,
        impact: &PLANT_WITH_MARK,
        damage: PLANT_WITH_MARK.damage,
    });
    let evs = blocked.step(p2_only(PlayerInputFrame {
        guard_down: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert!(evs.contains(&CombatEvent::DelayedDetonation {
        attacker: FighterSlot::P1,
        defender: FighterSlot::P2,
        damage: 5,
        blocked: true,
    }));
    assert_eq!(blocked.p2().effect_ticks_left(&MARK), None);
}

#[test]
fn consequences_apply_and_clamp_on_clean_hit_but_never_on_block_vanish_or_armor() {
    use super::impact::{ContactOutcome, Delivery, ImpactContact, PerfectUpgrade, resolve_impact};
    use crate::casting::CastPower;
    use crate::economy::{BLOCK_ENERGY_GAIN, VANISH_ENERGY_COST};
    use crate::effects::{EffectSpec, MOMENTUM, Modifier};
    use crate::impact::{Consequence, Impact, Reaction, Target};

    static CASTER_BUFF: EffectSpec = EffectSpec {
        label: "BUFF",
        duration_ticks: 30,
        modifiers: &[Modifier::Speed(10)],
    };
    static RIVAL_DEBUFF: EffectSpec = EffectSpec {
        label: "DEBUFF",
        duration_ticks: 30,
        modifiers: &[Modifier::DamageTaken(10)],
    };
    static GAIN_AND_DRAIN: Impact = Impact {
        damage: 20,
        hitstop: 4,
        blockstun: 8,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 10,
            push: 0.0,
            lift: 0.0,
        },
        then: &[
            Consequence::Apply(Target::Caster, &CASTER_BUFF),
            Consequence::Apply(Target::Rival, &RIVAL_DEBUFF),
            Consequence::Energy(Target::Caster, 200),
            Consequence::Energy(Target::Rival, -250),
        ],
        ..Impact::DEFAULT
    };
    static DRAIN_CASTER_FEED_RIVAL: Impact = Impact {
        then: &[
            Consequence::Energy(Target::Caster, -500),
            Consequence::Energy(Target::Rival, 500),
        ],
        ..GAIN_AND_DRAIN
    };

    let cfg = SimConfig::default_duel();
    let make_contact = |impact: &'static Impact, attacker: &FighterState| ImpactContact {
        delivery: Delivery::Body,
        attacker_slot: FighterSlot::P1,
        move_id: Some(MoveId::Rush1),
        impact,
        power: CastPower::Base,
        outgoing_damage_percent: attacker.outgoing_damage_percent(),
        prescaled_damage: None,
        perfect: PerfectUpgrade::None,
    };

    // Clean hit applies effects to both sides and raw (unscaled) energy changes.
    let mut sim = ArenaSimulation::default_duel();
    sim.p1.energy = 300;
    sim.p1.apply_effect(&MOMENTUM); // +25% EnergyGain must NOT scale Consequence::Energy.
    sim.p2.energy = 400;
    let mut events = CombatEvents::default();
    let outcome = resolve_impact(
        make_contact(&GAIN_AND_DRAIN, &sim.p1),
        &mut sim.p1,
        &mut sim.p2,
        10,
        &cfg,
        &mut events,
    );
    assert_eq!(outcome, ContactOutcome::Hit);
    assert_eq!(
        sim.p1.effect_ticks_left(&CASTER_BUFF),
        Some(CASTER_BUFF.duration_ticks)
    );
    assert_eq!(
        sim.p2.effect_ticks_left(&RIVAL_DEBUFF),
        Some(RIVAL_DEBUFF.duration_ticks)
    );
    assert_eq!(sim.p1.energy, 500);
    assert_eq!(sim.p2.energy, 150);

    // Clamps at both ends (max_energy ceiling and 0 floor) for both Caster and Rival.
    let mut clamp_a = ArenaSimulation::default_duel();
    let p1_max = clamp_a.p1.stats().max_energy;
    clamp_a.p1.energy = p1_max - 50;
    clamp_a.p2.energy = 100;
    let mut events = CombatEvents::default();
    let outcome = resolve_impact(
        make_contact(&GAIN_AND_DRAIN, &clamp_a.p1),
        &mut clamp_a.p1,
        &mut clamp_a.p2,
        10,
        &cfg,
        &mut events,
    );
    assert_eq!(outcome, ContactOutcome::Hit);
    assert_eq!(clamp_a.p1.energy, p1_max);
    assert_eq!(clamp_a.p2.energy, 0);

    let mut clamp_b = ArenaSimulation::default_duel();
    let p2_max = clamp_b.p2.stats().max_energy;
    clamp_b.p1.energy = 100;
    clamp_b.p2.energy = p2_max - 50;
    let mut events = CombatEvents::default();
    let outcome = resolve_impact(
        make_contact(&DRAIN_CASTER_FEED_RIVAL, &clamp_b.p1),
        &mut clamp_b.p1,
        &mut clamp_b.p2,
        10,
        &cfg,
        &mut events,
    );
    assert_eq!(outcome, ContactOutcome::Hit);
    assert_eq!(clamp_b.p1.energy, 0);
    assert_eq!(clamp_b.p2.energy, p2_max);

    // Blocked hit: no effects, no energy consequences.
    let mut blocked = ArenaSimulation::default_duel();
    blocked.p1.energy = 300;
    blocked.p2.energy = 400;
    blocked.p2.action = ActionState::Guarding { blockstun_ticks: 0 };
    let mut events = CombatEvents::default();
    let outcome = resolve_impact(
        make_contact(&GAIN_AND_DRAIN, &blocked.p1),
        &mut blocked.p1,
        &mut blocked.p2,
        10,
        &cfg,
        &mut events,
    );
    assert_eq!(outcome, ContactOutcome::Blocked);
    assert_eq!(blocked.p1.effect_ticks_left(&CASTER_BUFF), None);
    assert_eq!(blocked.p2.effect_ticks_left(&RIVAL_DEBUFF), None);
    assert_eq!(blocked.p1.energy, 300);
    assert_eq!(blocked.p2.energy, 400 + BLOCK_ENERGY_GAIN);

    // Vanished hit: no effects, no energy consequences.
    let mut vanished = ArenaSimulation::default_duel();
    vanished.p1.energy = 300;
    vanished.p2.energy = 400;
    vanished.p2.input_buffer.push(
        10,
        PlayerInputFrame {
            guard_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    );
    let mut events = CombatEvents::default();
    let outcome = resolve_impact(
        make_contact(&GAIN_AND_DRAIN, &vanished.p1),
        &mut vanished.p1,
        &mut vanished.p2,
        10,
        &cfg,
        &mut events,
    );
    assert_eq!(outcome, ContactOutcome::Vanished);
    assert_eq!(vanished.p1.effect_ticks_left(&CASTER_BUFF), None);
    assert_eq!(vanished.p2.effect_ticks_left(&RIVAL_DEBUFF), None);
    assert_eq!(vanished.p1.energy, 300);
    assert_eq!(vanished.p2.energy, 400 - VANISH_ENERGY_COST);

    // Armored hit: no effects, no energy consequences.
    let mut armored = ArenaSimulation::default_duel();
    armored.p1.energy = 300;
    armored.p2.energy = 400;
    armored.p2.action = ActionState::attack(MoveId::ShockwaveSlam);
    let mut events = CombatEvents::default();
    let outcome = resolve_impact(
        make_contact(&GAIN_AND_DRAIN, &armored.p1),
        &mut armored.p1,
        &mut armored.p2,
        10,
        &cfg,
        &mut events,
    );
    assert_eq!(outcome, ContactOutcome::Armored);
    assert_eq!(armored.p1.effect_ticks_left(&CASTER_BUFF), None);
    assert_eq!(armored.p2.effect_ticks_left(&RIVAL_DEBUFF), None);
    assert_eq!(armored.p1.energy, 300);
    assert_eq!(armored.p2.energy, 400);
}

#[test]
fn block_damage_on_body_and_projectile_hurts_through_guard_ignores_cast_power_and_knocks_out() {
    use super::impact::{ContactOutcome, Delivery, ImpactContact, PerfectUpgrade, resolve_impact};
    use crate::casting::CastPower;
    use crate::impact::{Impact, Reaction};
    use crate::projectiles::{Projectile, ProjectileShape, ProjectileSpec};

    static CHIP_IMPACT: Impact = Impact {
        damage: 50,
        block_damage: 20,
        hitstop: 5,
        blockstun: 10,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 10,
            push: 1.0,
            lift: 0.0,
        },
        ..Impact::DEFAULT
    };
    static CHIP_PROJECTILE: ProjectileSpec = ProjectileSpec {
        shape: ProjectileShape::Orb,
        speed: 25.0,
        homing_deg_per_tick: 0.0,
        radius: 0.6,
        lifetime_ticks: 55,
        on_hit: &CHIP_IMPACT,
    };

    let cfg = SimConfig::default_duel();
    for delivery in [Delivery::Body, Delivery::Projectile] {
        for power in [CastPower::Base, CastPower::Full] {
            let mut sim = ArenaSimulation::default_duel();
            let max_hp = sim.p2.hp;
            sim.p2.action = ActionState::Guarding { blockstun_ticks: 0 };
            let mut events = CombatEvents::default();
            let outcome = resolve_impact(
                ImpactContact {
                    delivery,
                    attacker_slot: FighterSlot::P1,
                    move_id: Some(MoveId::Rush1),
                    impact: &CHIP_IMPACT,
                    power,
                    outgoing_damage_percent: sim.p1.outgoing_damage_percent(),
                    prescaled_damage: None,
                    perfect: PerfectUpgrade::None,
                },
                &mut sim.p1,
                &mut sim.p2,
                10,
                &cfg,
                &mut events,
            );
            assert_eq!(outcome, ContactOutcome::Blocked, "{delivery:?} {power:?}");
            assert_eq!(
                sim.p2.hp,
                max_hp - 20,
                "{delivery:?} {power:?}: block_damage must not scale with CastPower"
            );
            assert!(events.contains(&CombatEvent::AttackBlocked {
                attacker: FighterSlot::P1,
                defender: FighterSlot::P2,
                move_id: MoveId::Rush1,
            }));
        }
    }

    // Body strike block_damage can knock out through guard.
    let mut body_ko = ArenaSimulation::default_duel();
    body_ko.p2.hp = 15;
    body_ko.p2.action = ActionState::Guarding { blockstun_ticks: 0 };
    let mut events = CombatEvents::default();
    let outcome = resolve_impact(
        ImpactContact {
            delivery: Delivery::Body,
            attacker_slot: FighterSlot::P1,
            move_id: Some(MoveId::Rush1),
            impact: &CHIP_IMPACT,
            power: CastPower::Full,
            outgoing_damage_percent: body_ko.p1.outgoing_damage_percent(),
            prescaled_damage: None,
            perfect: PerfectUpgrade::None,
        },
        &mut body_ko.p1,
        &mut body_ko.p2,
        10,
        &cfg,
        &mut events,
    );
    assert_eq!(outcome, ContactOutcome::Blocked);
    assert_eq!(body_ko.p2.hp, 0);
    let _ = body_ko.step(p2_only(PlayerInputFrame {
        guard_down: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert_eq!(body_ko.p2().action, ActionState::KnockedOut);

    // Projectile block_damage hurts through guard, ignores CastPower, and knocks out in arena step.
    let mut proj_ko = ArenaSimulation::default_duel();
    let p2_pos = proj_ko.p2.position;
    proj_ko.p2.hp = 15;
    proj_ko.p2.action = ActionState::Guarding { blockstun_ticks: 0 };
    let outgoing = proj_ko.p1.outgoing_damage_percent();
    proj_ko.projectiles_mut().spawn(Projectile {
        owner: FighterSlot::P1,
        source: MoveId::RepulsorBlast,
        spec: &CHIP_PROJECTILE,
        position: Vec3::new(p2_pos.x, 1.0, p2_pos.z + 0.1),
        velocity: Vec3::ZERO,
        radius: 0.6,
        damage: CastPower::Full.scale_damage(CHIP_IMPACT.damage),
        outgoing_damage_percent: outgoing,
        power: CastPower::Full,
        ticks_left: 10,
    });
    let evs = proj_ko.step(p2_only(PlayerInputFrame {
        guard_down: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert!(evs.contains(&CombatEvent::AttackBlocked {
        attacker: FighterSlot::P1,
        defender: FighterSlot::P2,
        move_id: MoveId::RepulsorBlast,
    }));
    assert_eq!(proj_ko.p2().hp, 0);
    assert_eq!(proj_ko.p2().action, ActionState::KnockedOut);
}

#[test]
fn delivery_rules_table_governs_every_contact_difference() {
    use super::impact::{
        ContactEvents, ContactOutcome, Delivery, DeliveryRules, GuardCoverage, ImpactContact,
        PerfectUpgrade, resolve_impact,
    };
    use crate::casting::CastPower;
    use crate::economy::BLOCK_ENERGY_GAIN;
    use crate::impact::{Impact, Reaction};

    static NORMAL: Impact = Impact {
        damage: 40,
        block_damage: 10,
        hitstop: 6,
        blockstun: 10,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 12,
            push: 0.0,
            lift: 0.0,
        },
        ..Impact::DEFAULT
    };
    static GUARD_BREAKER: Impact = Impact {
        breaks_guard: true,
        ..NORMAL
    };

    let table = [
        (
            Delivery::Body,
            DeliveryRules {
                can_just_frame_vanish: true,
                can_be_armored: true,
                guard_coverage: GuardCoverage::FrontOnly,
                attacker_hitstop: true,
                block_hitstop: true,
                block_energy_gain: true,
                reports_guard_break: true,
                events: ContactEvents::Attack,
            },
        ),
        (
            Delivery::Projectile,
            DeliveryRules {
                can_just_frame_vanish: true,
                can_be_armored: false,
                guard_coverage: GuardCoverage::FrontOnly,
                attacker_hitstop: false,
                block_hitstop: true,
                block_energy_gain: false,
                reports_guard_break: false,
                events: ContactEvents::Attack,
            },
        ),
        (
            Delivery::Planted,
            DeliveryRules {
                can_just_frame_vanish: false,
                can_be_armored: false,
                guard_coverage: GuardCoverage::AnySide,
                attacker_hitstop: false,
                block_hitstop: false,
                block_energy_gain: false,
                reports_guard_break: false,
                events: ContactEvents::Detonation,
            },
        ),
    ];

    let cfg = SimConfig::default_duel();
    let contact_for = |delivery: Delivery, impact: &'static Impact| ImpactContact {
        delivery,
        attacker_slot: FighterSlot::P1,
        move_id: match delivery {
            Delivery::Planted => None,
            Delivery::Body | Delivery::Projectile => Some(MoveId::Rush1),
        },
        impact,
        power: CastPower::Base,
        outgoing_damage_percent: 100,
        prescaled_damage: match delivery {
            Delivery::Planted => Some(impact.damage),
            Delivery::Body | Delivery::Projectile => None,
        },
        perfect: PerfectUpgrade::None,
    };

    for (delivery, expected) in table {
        assert_eq!(delivery.rules(), expected, "{delivery:?}");

        // 1. Invulnerable target is always ignored.
        let mut invuln = ArenaSimulation::default_duel();
        invuln.p2.action = ActionState::Knockdown { ticks_left: 10 };
        let mut events = CombatEvents::default();
        assert_eq!(
            resolve_impact(
                contact_for(delivery, &NORMAL),
                &mut invuln.p1,
                &mut invuln.p2,
                10,
                &cfg,
                &mut events,
            ),
            ContactOutcome::Ignored,
            "{delivery:?} invulnerable"
        );
        assert!(events.is_empty(), "{delivery:?} invulnerable events");

        // 2. Just-frame vanish.
        let mut jf = ArenaSimulation::default_duel();
        jf.p2.input_buffer.push(
            10,
            PlayerInputFrame {
                guard_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        );
        let mut events = CombatEvents::default();
        let outcome = resolve_impact(
            contact_for(delivery, &NORMAL),
            &mut jf.p1,
            &mut jf.p2,
            10,
            &cfg,
            &mut events,
        );
        if expected.can_just_frame_vanish {
            assert_eq!(outcome, ContactOutcome::Vanished, "{delivery:?} vanish");
        } else {
            assert_eq!(outcome, ContactOutcome::Hit, "{delivery:?} no vanish");
        }

        // 3. Super armor.
        let mut armor = ArenaSimulation::default_duel();
        let hp_before = armor.p2.hp;
        armor.p2.action = ActionState::attack(MoveId::ShockwaveSlam);
        let mut events = CombatEvents::default();
        let outcome = resolve_impact(
            contact_for(delivery, &NORMAL),
            &mut armor.p1,
            &mut armor.p2,
            10,
            &cfg,
            &mut events,
        );
        if expected.can_be_armored {
            assert_eq!(outcome, ContactOutcome::Armored, "{delivery:?} armor");
            assert_eq!(armor.p2.hp, hp_before - NORMAL.damage / 2);
        } else {
            assert_eq!(outcome, ContactOutcome::Hit, "{delivery:?} no armor");
            assert_eq!(armor.p2.hp, hp_before - NORMAL.damage);
        }

        // 4. Front guard: block hitstop, attacker hitstop, block energy, and event kind.
        let mut guard = ArenaSimulation::default_duel();
        let energy_before = guard.p2.energy;
        guard.p2.action = ActionState::Guarding { blockstun_ticks: 0 };
        let mut events = CombatEvents::default();
        let outcome = resolve_impact(
            contact_for(delivery, &NORMAL),
            &mut guard.p1,
            &mut guard.p2,
            10,
            &cfg,
            &mut events,
        );
        assert_eq!(outcome, ContactOutcome::Blocked, "{delivery:?} front guard");
        assert_eq!(
            guard.p2.hitstop_ticks,
            if expected.block_hitstop {
                NORMAL.hitstop
            } else {
                0
            },
            "{delivery:?} block hitstop"
        );
        assert_eq!(
            guard.p1.hitstop_ticks,
            if expected.block_hitstop && expected.attacker_hitstop {
                NORMAL.hitstop
            } else {
                0
            },
            "{delivery:?} attacker block hitstop"
        );
        assert_eq!(
            guard.p2.energy,
            if expected.block_energy_gain {
                energy_before + BLOCK_ENERGY_GAIN
            } else {
                energy_before
            },
            "{delivery:?} block energy"
        );
        match expected.events {
            ContactEvents::Attack => assert!(events.contains(&CombatEvent::AttackBlocked {
                attacker: FighterSlot::P1,
                defender: FighterSlot::P2,
                move_id: MoveId::Rush1,
            })),
            ContactEvents::Detonation => {
                assert!(events.contains(&CombatEvent::DelayedDetonation {
                    attacker: FighterSlot::P1,
                    defender: FighterSlot::P2,
                    damage: NORMAL.block_damage,
                    blocked: true,
                }))
            }
        }

        // 5. Back guard: FrontOnly is bypassed; AnySide still blocks.
        let mut back = ArenaSimulation::default_duel();
        back.p2.facing = -back.p2.facing;
        back.p2.action = ActionState::Guarding { blockstun_ticks: 0 };
        let mut events = CombatEvents::default();
        let outcome = resolve_impact(
            contact_for(delivery, &NORMAL),
            &mut back.p1,
            &mut back.p2,
            10,
            &cfg,
            &mut events,
        );
        match expected.guard_coverage {
            GuardCoverage::FrontOnly => {
                assert_eq!(outcome, ContactOutcome::Hit, "{delivery:?} back hit");
                assert!(events.contains(&CombatEvent::HitLanded {
                    attacker: FighterSlot::P1,
                    defender: FighterSlot::P2,
                    move_id: MoveId::Rush1,
                    damage: NORMAL.damage,
                    guard_broken: expected.reports_guard_break,
                }));
            }
            GuardCoverage::AnySide => {
                assert_eq!(outcome, ContactOutcome::Blocked, "{delivery:?} back guard");
            }
        }

        // 6. Clean hit: attacker hitstop and event kind.
        let mut clean = ArenaSimulation::default_duel();
        let mut events = CombatEvents::default();
        let outcome = resolve_impact(
            contact_for(delivery, &NORMAL),
            &mut clean.p1,
            &mut clean.p2,
            10,
            &cfg,
            &mut events,
        );
        assert_eq!(outcome, ContactOutcome::Hit, "{delivery:?} clean hit");
        assert_eq!(
            clean.p1.hitstop_ticks,
            if expected.attacker_hitstop {
                NORMAL.hitstop
            } else {
                0
            },
            "{delivery:?} attacker hit hitstop"
        );
        assert_eq!(clean.p2.hitstop_ticks, NORMAL.hitstop);
        match expected.events {
            ContactEvents::Attack => assert!(events.contains(&CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                defender: FighterSlot::P2,
                move_id: MoveId::Rush1,
                damage: NORMAL.damage,
                guard_broken: false,
            })),
            ContactEvents::Detonation => {
                assert!(events.contains(&CombatEvent::DelayedDetonation {
                    attacker: FighterSlot::P1,
                    defender: FighterSlot::P2,
                    damage: NORMAL.damage,
                    blocked: false,
                }))
            }
        }

        // 7. Guard-breaking impact against front guard.
        let mut breaker = ArenaSimulation::default_duel();
        breaker.p2.action = ActionState::Guarding { blockstun_ticks: 0 };
        let mut events = CombatEvents::default();
        let outcome = resolve_impact(
            contact_for(delivery, &GUARD_BREAKER),
            &mut breaker.p1,
            &mut breaker.p2,
            10,
            &cfg,
            &mut events,
        );
        assert_eq!(outcome, ContactOutcome::Hit, "{delivery:?} guard break");
        match expected.events {
            ContactEvents::Attack => assert!(events.contains(&CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                defender: FighterSlot::P2,
                move_id: MoveId::Rush1,
                damage: GUARD_BREAKER.damage,
                guard_broken: expected.reports_guard_break,
            })),
            ContactEvents::Detonation => {
                assert!(events.contains(&CombatEvent::DelayedDetonation {
                    attacker: FighterSlot::P1,
                    defender: FighterSlot::P2,
                    damage: GUARD_BREAKER.damage,
                    blocked: false,
                }))
            }
        }
    }
}

fn duel_at_distance(distance: f32) -> ArenaSimulation {
    let mut sim = ArenaSimulation::default_duel();
    let half = distance * 0.5;
    sim.p1.position = Vec3::new(0.0, 0.0, half);
    sim.p2.position = Vec3::new(0.0, 0.0, -half);
    sim.p1.facing = Vec2::new(0.0, -1.0);
    sim.p2.facing = Vec2::new(0.0, 1.0);
    sim
}

#[test]
fn double_strike_hits_twice_close_and_once_when_second_misses_range() {
    // Close (1.1m): inside both Strike 0 (2.15m) and Strike 1 (1.40m).
    let mut close = duel_at_distance(1.1);
    let max_hp = close.p2.hp;
    close.p1.action = ActionState::attack(MoveId::TestDoubleStrike);
    let mut close_hits = Vec::new();
    for _ in 0..25 {
        for ev in close.step(DualInputFrame::NEUTRAL).iter() {
            if let CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                move_id,
                damage,
                ..
            } = ev
            {
                close_hits.push((move_id, damage));
            }
        }
    }
    assert_eq!(
        close_hits,
        vec![
            (MoveId::TestDoubleStrike, 30),
            (MoveId::TestDoubleStrike, 55),
        ]
    );
    assert_eq!(close.p2.hp, max_hp - 85);

    // Mid (1.8m): inside Strike 0 (2.15m), outside Strike 1 (1.40m).
    let mut mid = duel_at_distance(1.8);
    let max_hp = mid.p2.hp;
    mid.p1.action = ActionState::attack(MoveId::TestDoubleStrike);
    let mut mid_hits = Vec::new();
    for _ in 0..25 {
        for ev in mid.step(DualInputFrame::NEUTRAL).iter() {
            if let CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                move_id,
                damage,
                ..
            } = ev
            {
                mid_hits.push((move_id, damage));
            }
        }
    }
    assert_eq!(mid_hits, vec![(MoveId::TestDoubleStrike, 30)]);
    assert_eq!(mid.p2.hp, max_hp - 30);
}

#[test]
fn double_strike_blocked_first_lands_second_and_hit_first_never_downgrades_contact() {
    // Blocked first strike, then P2 drops guard so second strike lands cleanly.
    let mut blocked_then_hit = duel_at_distance(1.1);
    let max_hp = blocked_then_hit.p2.hp;
    blocked_then_hit.p1.action = ActionState::attack(MoveId::TestDoubleStrike);
    blocked_then_hit.p2.action = ActionState::Guarding { blockstun_ticks: 0 };

    let mut blocked_first = false;
    let mut hit_second = false;
    for _ in 0..25 {
        let p2_input = if !blocked_first {
            PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            }
        } else {
            PlayerInputFrame::NEUTRAL
        };
        let evs = blocked_then_hit.step(p2_only(p2_input));
        if evs.contains(&CombatEvent::AttackBlocked {
            attacker: FighterSlot::P1,
            defender: FighterSlot::P2,
            move_id: MoveId::TestDoubleStrike,
        }) {
            blocked_first = true;
        }
        if evs.iter().any(|e| {
            matches!(
                e,
                CombatEvent::HitLanded {
                    attacker: FighterSlot::P1,
                    move_id: MoveId::TestDoubleStrike,
                    damage: 55,
                    ..
                }
            )
        }) {
            hit_second = true;
            assert!(matches!(
                blocked_then_hit.p1.action,
                ActionState::Attacking {
                    contact: AttackContact::HitConfirmed,
                    ..
                }
            ));
        }
    }
    assert!(blocked_first, "first strike must be blocked");
    assert!(hit_second, "second strike must land after first block");
    assert_eq!(blocked_then_hit.p2.hp, max_hp - 55);

    // Hit first strike, then P2 guards second strike -> contact must stay HitConfirmed.
    let mut hit_then_blocked = duel_at_distance(1.1);
    hit_then_blocked.p1.action = ActionState::attack(MoveId::TestDoubleStrike);
    let mut first_hit = false;
    let mut second_blocked = false;
    for _ in 0..25 {
        let p2_input = if first_hit {
            PlayerInputFrame {
                guard_down: true,
                ..PlayerInputFrame::NEUTRAL
            }
        } else {
            PlayerInputFrame::NEUTRAL
        };
        let evs = hit_then_blocked.step(p2_only(p2_input));
        if evs.iter().any(|e| {
            matches!(
                e,
                CombatEvent::HitLanded {
                    attacker: FighterSlot::P1,
                    move_id: MoveId::TestDoubleStrike,
                    damage: 30,
                    ..
                }
            )
        }) {
            first_hit = true;
        }
        if evs.contains(&CombatEvent::AttackBlocked {
            attacker: FighterSlot::P1,
            defender: FighterSlot::P2,
            move_id: MoveId::TestDoubleStrike,
        }) {
            second_blocked = true;
            assert!(
                matches!(
                    hit_then_blocked.p1.action,
                    ActionState::Attacking {
                        contact: AttackContact::HitConfirmed,
                        ..
                    }
                ),
                "later block must never downgrade HitConfirmed: {:?}",
                hit_then_blocked.p1.action
            );
        }
    }
    assert!(first_hit, "first strike must hit");
    assert!(second_blocked, "second strike must be blocked");
}

#[test]
fn strike_and_shot_both_land_up_close_and_only_projectile_lands_from_afar() {
    // Up close (1.2m): both the melee strike (40) and the projectile (50) connect.
    let mut close = duel_at_distance(1.2);
    let max_hp = close.p2.hp;
    close.p1.action = ActionState::attack(MoveId::TestStrikeAndShot);
    let mut close_hits = Vec::new();
    for _ in 0..40 {
        for ev in close.step(DualInputFrame::NEUTRAL).iter() {
            if let CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                move_id,
                damage,
                ..
            } = ev
            {
                close_hits.push((move_id, damage));
            }
        }
    }
    assert_eq!(
        close_hits,
        vec![
            (MoveId::TestStrikeAndShot, 40),
            (MoveId::TestStrikeAndShot, 50),
        ]
    );
    assert_eq!(close.p2.hp, max_hp - 90);

    // From afar (6.0m): strike whiffs, only projectile connects, credited to the same move.
    let mut far = duel_at_distance(6.0);
    let max_hp = far.p2.hp;
    far.p1.action = ActionState::attack(MoveId::TestStrikeAndShot);
    let mut far_hits = Vec::new();
    for _ in 0..45 {
        for ev in far.step(DualInputFrame::NEUTRAL).iter() {
            if let CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                move_id,
                damage,
                ..
            } = ev
            {
                far_hits.push((move_id, damage));
            }
        }
    }
    assert_eq!(far_hits, vec![(MoveId::TestStrikeAndShot, 50)]);
    assert_eq!(far.p2.hp, max_hp - 50);
}

#[test]
fn two_techniques_sharing_one_projectile_spec_each_credit_their_own_move() {
    use crate::moves::{Action, move_spec};

    let spec_a = move_spec(MoveId::TestSharedShotA)
        .actions
        .iter()
        .find_map(|a| match a.action {
            Action::Shoot(p) => Some(p),
            _ => None,
        });
    let spec_b = move_spec(MoveId::TestSharedShotB)
        .actions
        .iter()
        .find_map(|a| match a.action {
            Action::Shoot(p) => Some(p),
            _ => None,
        });
    assert!(matches!((spec_a, spec_b), (Some(a), Some(b)) if core::ptr::eq(a, b)));

    for move_id in [MoveId::TestSharedShotA, MoveId::TestSharedShotB] {
        let mut sim = duel_at_distance(5.0);
        sim.p1.action = ActionState::attack(move_id);
        let mut credited = Vec::new();
        for _ in 0..45 {
            for ev in sim.step(DualInputFrame::NEUTRAL).iter() {
                if let CombatEvent::HitLanded {
                    attacker: FighterSlot::P1,
                    move_id: ev_move,
                    ..
                } = ev
                {
                    credited.push(ev_move);
                }
            }
        }
        assert_eq!(credited, vec![move_id]);
    }
}

#[test]
fn trigger_applies_to_caster_and_rival_symmetrically_and_respects_hitstop_and_interruption() {
    use crate::moves::test_moves::{OTHER_BUFF, OTHER_DEBUFF, RIVAL_DEBUFF, SELF_BUFF};

    // 1. Single caster: fires once on tick 5, applying effects & energy to caster and rival.
    let mut single = duel_at_distance(5.0);
    single.p1.energy = 300;
    single.p2.energy = 300;
    single.p1.action = ActionState::attack(MoveId::TestTriggerA);
    // Tick 1 -> 2, 2 -> 3, 3 -> 4: before tick 5, nothing triggered yet.
    step_n(&mut single, 3, DualInputFrame::NEUTRAL);
    assert_eq!(single.p1.effect_ticks_left(&SELF_BUFF), None);
    assert_eq!(single.p2.effect_ticks_left(&RIVAL_DEBUFF), None);
    assert_eq!(single.p1.energy, 300);
    assert_eq!(single.p2.energy, 300);

    // Tick 4 -> 5: triggers fire once.
    let _ = single.step(DualInputFrame::NEUTRAL);
    assert_eq!(
        single.p1.effect_ticks_left(&SELF_BUFF),
        Some(SELF_BUFF.duration_ticks)
    );
    assert_eq!(
        single.p2.effect_ticks_left(&RIVAL_DEBUFF),
        Some(RIVAL_DEBUFF.duration_ticks)
    );
    assert_eq!(single.p1.energy, 500);
    assert_eq!(single.p2.energy, 150);

    // Next ticks do not re-trigger.
    step_n(&mut single, 3, DualInputFrame::NEUTRAL);
    assert_eq!(
        single.p1.effect_ticks_left(&SELF_BUFF),
        Some(SELF_BUFF.duration_ticks - 3)
    );
    assert_eq!(single.p1.energy, 500);
    assert_eq!(single.p2.energy, 150);

    // 2. Simultaneous triggers on both slots: swapping P1/P2 yields the exact mirrored state
    // (including energy clamping near max_energy, effect slot order, and planted damage).
    let mut ab = ArenaSimulation::default_duel();
    ab.set_archetypes(FighterArchetype::Brawler, FighterArchetype::Brawler);
    ab.p1.energy = 900;
    ab.p2.energy = 900;
    ab.p1.action = ActionState::attack(MoveId::TestTriggerA);
    ab.p2.action = ActionState::attack(MoveId::TestTriggerB);

    let mut ba = ArenaSimulation::default_duel();
    ba.set_archetypes(FighterArchetype::Brawler, FighterArchetype::Brawler);
    ba.p1.energy = 900;
    ba.p2.energy = 900;
    ba.p1.action = ActionState::attack(MoveId::TestTriggerB);
    ba.p2.action = ActionState::attack(MoveId::TestTriggerA);

    step_n(&mut ab, 5, DualInputFrame::NEUTRAL);
    step_n(&mut ba, 5, DualInputFrame::NEUTRAL);

    assert_eq!(
        ab.p1.effect_ticks_left(&SELF_BUFF),
        Some(SELF_BUFF.duration_ticks - 1)
    );
    assert_eq!(
        ab.p1.effect_ticks_left(&OTHER_DEBUFF),
        Some(OTHER_DEBUFF.duration_ticks - 1)
    );
    assert_eq!(
        ab.p2.effect_ticks_left(&OTHER_BUFF),
        Some(OTHER_BUFF.duration_ticks - 1)
    );
    assert_eq!(
        ab.p2.effect_ticks_left(&RIVAL_DEBUFF),
        Some(RIVAL_DEBUFF.duration_ticks - 1)
    );
    assert_eq!(ab.p1.effects, ba.p2.effects);
    assert_eq!(ab.p2.effects, ba.p1.effects);
    assert_eq!(ab.p1.energy, ba.p2.energy);
    assert_eq!(ab.p2.energy, ba.p1.energy);
    // Own gains come first and stop at 1000; then the rival drains: A loses 200, B loses 150.
    assert_eq!(ab.p1.energy, 800);
    assert_eq!(ab.p2.energy, 850);
    let ab_planted: Vec<_> = ab
        .p1
        .planted
        .iter()
        .map(|p| (p.ticks_left, p.damage))
        .collect();
    let ba_planted: Vec<_> = ba
        .p2
        .planted
        .iter()
        .map(|p| (p.ticks_left, p.damage))
        .collect();
    assert_eq!(ab_planted.len(), 1);
    assert_eq!(ab_planted, ba_planted);

    // 3. Delayed by hitstop: trigger does not fire while frozen, fires once after hitstop ends.
    let mut delayed = duel_at_distance(5.0);
    delayed.p1.energy = 300;
    delayed.p1.action = ActionState::attack(MoveId::TestTriggerA);
    step_n(&mut delayed, 3, DualInputFrame::NEUTRAL); // now at tick 4
    delayed.p1.hitstop_ticks = 3;
    for _ in 0..3 {
        let _ = delayed.step(DualInputFrame::NEUTRAL);
        assert_eq!(
            delayed.p1.effect_ticks_left(&SELF_BUFF),
            None,
            "trigger must not fire during hitstop"
        );
    }
    let _ = delayed.step(DualInputFrame::NEUTRAL);
    assert_eq!(
        delayed.p1.effect_ticks_left(&SELF_BUFF),
        Some(SELF_BUFF.duration_ticks)
    );
    assert_eq!(delayed.p1.energy, 500);

    // 4. Interrupted on the tick it would reach trigger: trigger does not fire.
    let mut interrupted = duel_at_distance(5.0);
    interrupted.p1.energy = 300;
    interrupted.p1.action = ActionState::attack(MoveId::TestTriggerA);
    step_n(&mut interrupted, 3, DualInputFrame::NEUTRAL); // now at tick 4
    interrupted.p1.planted.plant(PlantedImpact {
        attacker: FighterSlot::P2,
        ticks_left: 1,
        impact: &ECHO_DETONATION,
        damage: ECHO_DETONATION.damage,
    });
    let _ = interrupted.step(DualInputFrame::NEUTRAL);
    assert!(matches!(interrupted.p1.action, ActionState::Hitstun { .. }));
    assert_eq!(interrupted.p1.effect_ticks_left(&SELF_BUFF), None);
    assert_eq!(interrupted.p1.energy, 300);
}
