use glam::Vec3;

use super::*;
use crate::arena::ArenaSimulation;
use crate::combat::{ActionState, CombatEvent, HitstunKind};
use crate::economy::{
    BLOCK_ENERGY_GAIN, CRITICAL_FLASH_DAMAGE, ENERGY_REGEN_INTERVAL_TICKS, VANISH_ENERGY_COST,
    WALL_SLAM_BONUS_DAMAGE,
};
use crate::fighters::{FighterArchetype, FighterStats, PowerTier, fighter_spec};
use crate::input::{DualInputFrame, FighterSlot, LockOnMoveInput, PlayerInputFrame};
use crate::locomotion::LocomotionState;
use crate::moves::{HEAVY_FULL_CHARGE_TICKS, MoveId, move_spec};
use crate::projectiles::{DelayedEcho, ECHO_CHIP_DAMAGE, ECHO_DAMAGE};

fn standard_stats() -> FighterStats {
    fighter_spec(FighterArchetype::VesselBrawler).stats
}

fn step_n(sim: &mut ArenaSimulation, count: usize, inputs: DualInputFrame) {
    for _ in 0..count {
        let _ = sim.step(inputs);
    }
}

fn p1_only(p1: PlayerInputFrame) -> DualInputFrame {
    DualInputFrame {
        p1,
        p2: PlayerInputFrame::NEUTRAL,
    }
}

fn close_duel(p1: FighterArchetype, p2: FighterArchetype) -> ArenaSimulation {
    let mut sim = ArenaSimulation::default_duel();
    sim.set_archetypes(p1, p2);
    sim.fighter_mut(FighterSlot::P1).position = Vec3::new(0.0, 0.0, 0.6);
    sim.fighter_mut(FighterSlot::P2).position = Vec3::new(0.0, 0.0, -0.6);
    sim
}

fn land_p1_jab(sim: &mut ArenaSimulation) -> u16 {
    let hp_before = sim.p2().hp;
    let _ = sim.step(p1_only(PlayerInputFrame {
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    for _ in 0..15 {
        let _ = sim.step(DualInputFrame::NEUTRAL);
        if sim.p2().hp < hp_before {
            return hp_before - sim.p2().hp;
        }
    }
    0
}

#[test]
fn power_tier_is_ordered_from_low_to_apex() {
    let tiers = [
        PowerTier::Low,
        PowerTier::Modest,
        PowerTier::Standard,
        PowerTier::High,
        PowerTier::Apex,
    ];
    for pair in tiers.windows(2) {
        assert!(pair[0] < pair[1]);
    }
}

#[test]
fn modifier_totals_stacks_additively_clamps_zero_and_never_overflows() {
    let stats = FighterStats {
        damage_percent: 110,
        speed_percent: 120,
        ..standard_stats()
    };
    let stacked = ModifierTotals::from_modifiers(&[
        Modifier::DamageDealt(30),
        Modifier::DamageDealt(20),
        Modifier::DamageTaken(-25),
        Modifier::DamageTaken(10),
        Modifier::Speed(30),
        Modifier::Speed(-10),
        Modifier::EnergyGain(15),
        Modifier::EnergyGain(10),
        Modifier::EnergyCost(-10),
        Modifier::EnergyCost(-10),
        Modifier::Disable(Capability::Guard),
        Modifier::Disable(Capability::Dash),
    ]);
    // 110 + 30 + 20 = 160% -> 100 * 160 / 100 = 160.
    assert_eq!(stacked.outgoing_damage(stats, 100), 160);
    // 100 - 25 + 10 = 85%.
    assert_eq!(stacked.incoming_damage(100), 85);
    // 120 + 30 - 10 = 140% -> 1.4.
    assert!((stacked.speed_scale(stats) - 1.4).abs() < 1e-6);
    // 100 + 15 + 10 = 125%.
    assert_eq!(stacked.energy_gain(40), 50);
    // 100 - 10 - 10 = 80%.
    assert_eq!(stacked.energy_cost(200), 160);
    assert!(!stacked.can(Capability::Guard));
    assert!(!stacked.can(Capability::Dash));
    assert!(stacked.can(Capability::Vanish));
    assert!(stacked.can(Capability::Techniques));
    assert!(stacked.can(Capability::Jump));

    // Negative totals clamp cleanly to zero.
    let zeroed = ModifierTotals::from_modifiers(&[
        Modifier::DamageDealt(-300),
        Modifier::DamageTaken(-200),
        Modifier::Speed(-500),
        Modifier::EnergyGain(-200),
        Modifier::EnergyCost(-200),
    ]);
    assert_eq!(zeroed.outgoing_damage(stats, 100), 0);
    assert_eq!(zeroed.incoming_damage(100), 0);
    assert_eq!(zeroed.speed_scale(stats), 0.0);
    assert_eq!(zeroed.energy_gain(100), 0);
    assert_eq!(zeroed.energy_cost(100), 0);

    // Huge percentages saturate to u16::MAX without overflow.
    let huge = ModifierTotals::from_modifiers(&[
        Modifier::DamageDealt(i16::MAX),
        Modifier::DamageDealt(i16::MAX),
    ]);
    assert_eq!(huge.outgoing_damage(stats, u16::MAX), u16::MAX);

    // Zone integer rounding matches exact * 4 / 5 and * 5 / 4 for all values.
    let zone = ModifierTotals::from_modifiers(effect_spec(EffectId::Zone).modifiers);
    for base in 0..=1000_u16 {
        assert_eq!(zone.energy_cost(base), (base * 4) / 5);
        assert_eq!(zone.energy_gain(base), (base * 5) / 4);
    }
}

#[test]
fn active_effects_refresh_keeps_longer_duration() {
    let mut effects = ActiveEffects::new();
    assert_eq!(effects.apply(EffectId::Zone, 100), None);
    assert_eq!(effects.ticks_left(EffectId::Zone), Some(100));

    // Shorter refresh does not cut remaining duration.
    assert_eq!(effects.apply(EffectId::Zone, 40), None);
    assert_eq!(effects.ticks_left(EffectId::Zone), Some(100));
    assert_eq!(effects.len(), 1);

    // Longer refresh extends duration without adding a second slot.
    assert_eq!(effects.apply(EffectId::Zone, 250), None);
    assert_eq!(effects.ticks_left(EffectId::Zone), Some(250));
    assert_eq!(effects.len(), 1);
}

#[test]
fn active_effects_full_list_refreshes_existing_and_evicts_shortest_for_new() {
    let mut effects = ActiveEffects::new();
    let initial = [
        (EffectId::Zone, 50),
        (EffectId::TestDamageDealt, 30),
        (EffectId::TestDamageDealtExtra, 10),
        (EffectId::TestDamageTaken, 40),
        (EffectId::TestSpeed, 20),
        (EffectId::TestEnergyGain, 60),
        (EffectId::TestEnergyCost, 70),
        (EffectId::TestNoGuard, 80),
    ];
    assert_eq!(initial.len(), MAX_ACTIVE_EFFECTS);
    for (id, ticks) in initial {
        assert_eq!(effects.apply(id, ticks), None);
    }
    assert_eq!(effects.len(), MAX_ACTIVE_EFFECTS);

    // Refreshing an already-active effect when full succeeds without eviction.
    assert_eq!(effects.apply(EffectId::TestSpeed, 95), None);
    assert_eq!(effects.ticks_left(EffectId::TestSpeed), Some(95));
    assert_eq!(effects.len(), MAX_ACTIVE_EFFECTS);

    // Adding a brand-new effect when full evicts the shortest remaining one (10 ticks).
    assert_eq!(
        effects.apply(EffectId::TestNoJump, 45),
        Some(EffectId::TestDamageDealtExtra)
    );
    assert_eq!(effects.ticks_left(EffectId::TestDamageDealtExtra), None);
    assert_eq!(effects.ticks_left(EffectId::TestNoJump), Some(45));
    assert_eq!(effects.len(), MAX_ACTIVE_EFFECTS);
}

#[test]
fn damage_dealt_modifier_scales_melee_projectile_echo_and_critical_flash_after_ceiling() {
    // Melee (Rush1 base 45 -> +50% = 67).
    let mut melee = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    melee
        .fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestDamageDealt);
    assert_eq!(land_p1_jab(&mut melee), 67);

    // Charged Critical Flash (ceiling 245 -> +50% = 367, applied after ceiling).
    let mut flash = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    flash
        .fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestDamageDealt);
    let _ = flash.step(p1_only(PlayerInputFrame {
        heavy_just_pressed: true,
        heavy_down: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    step_n(
        &mut flash,
        19,
        p1_only(PlayerInputFrame {
            heavy_down: true,
            ..PlayerInputFrame::NEUTRAL
        }),
    );
    let mut flash_damage = None;
    for _ in 0..25 {
        let evs = flash.step(DualInputFrame::NEUTRAL);
        for e in evs.iter() {
            if let CombatEvent::CriticalFlash { damage, .. } = e {
                flash_damage = Some(damage);
            }
        }
    }
    assert_eq!(
        flash_damage,
        Some(apply_percent(CRITICAL_FLASH_DAMAGE, 150))
    );

    // Projectile + delayed echo: buff expires while in flight, proving it snapshots on throw.
    let mut proj = ArenaSimulation::default_duel();
    proj.set_archetypes(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let _ = proj.step(p1_only(PlayerInputFrame {
        technique_down: true,
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    while matches!(proj.p1().action, ActionState::Casting { .. }) {
        let _ = proj.step(DualInputFrame::NEUTRAL);
    }
    // EchoSlab spawns on move tick 8 (startup 7 + 1). Apply for 10 ticks so it is active on
    // throw and gone before the slab hits across 7 m (~21 ticks flight).
    proj.fighter_mut(FighterSlot::P1)
        .apply_effect_for(EffectId::TestDamageDealt, 10);
    let hp_before = proj.p2().hp;
    step_n(&mut proj, 60, DualInputFrame::NEUTRAL);
    assert_eq!(proj.p1().effect_ticks_left(EffectId::TestDamageDealt), None);
    let expected_slab = apply_percent(50, 150);
    let expected_echo = apply_percent(ECHO_DAMAGE, 150);
    assert_eq!(hp_before - proj.p2().hp, expected_slab + expected_echo);

    // Blocked echo chip also scales by outgoing damage.
    let mut chip = ArenaSimulation::default_duel();
    chip.fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestDamageDealt);
    let p2 = chip.fighter_mut(FighterSlot::P2);
    p2.action = ActionState::Guarding { blockstun_ticks: 0 };
    p2.pending_echo = Some(DelayedEcho {
        attacker: FighterSlot::P1,
        ticks_left: 1,
        damage: ECHO_DAMAGE,
    });
    let hp_before = chip.p2().hp;
    let _ = chip.step(DualInputFrame {
        p1: PlayerInputFrame::NEUTRAL,
        p2: PlayerInputFrame {
            guard_down: true,
            ..PlayerInputFrame::NEUTRAL
        },
    });
    assert_eq!(
        hp_before - chip.p2().hp,
        apply_percent(ECHO_CHIP_DAMAGE, 150)
    );
}

#[test]
fn stacking_two_damage_dealt_effects_adds_percentages_once() {
    let mut sim = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let p1 = sim.fighter_mut(FighterSlot::P1);
    p1.apply_effect(EffectId::TestDamageDealt); // +50%
    p1.apply_effect(EffectId::TestDamageDealtExtra); // +20%
    // Additive 170%: 45 * 170 / 100 = 76 (multiplicative would be 81).
    assert_eq!(land_p1_jab(&mut sim), 76);
}

#[test]
fn damage_taken_modifier_scales_melee_projectile_echo_and_wall_slam() {
    // Melee (Rush1 base 45 -> +50% = 67).
    let mut melee = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    melee
        .fighter_mut(FighterSlot::P2)
        .apply_effect(EffectId::TestDamageTaken);
    assert_eq!(land_p1_jab(&mut melee), 67);

    // Projectile (GravityPullOrb base 75 -> +50% = 112).
    let mut proj = ArenaSimulation::default_duel();
    proj.set_archetypes(
        FighterArchetype::ArcaneZoner,
        FighterArchetype::VesselBrawler,
    );
    let _ = proj.step(p1_only(PlayerInputFrame {
        technique_down: true,
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    while matches!(proj.p1().action, ActionState::Casting { .. }) {
        let _ = proj.step(DualInputFrame::NEUTRAL);
    }
    proj.fighter_mut(FighterSlot::P2)
        .apply_effect(EffectId::TestDamageTaken);
    let hp_before = proj.p2().hp;
    step_n(&mut proj, 60, DualInputFrame::NEUTRAL);
    assert_eq!(hp_before - proj.p2().hp, apply_percent(75, 150));

    // Delayed echo (ECHO_DAMAGE 60 -> +50% = 90).
    let mut echo = ArenaSimulation::default_duel();
    let p2 = echo.fighter_mut(FighterSlot::P2);
    p2.apply_effect(EffectId::TestDamageTaken);
    p2.pending_echo = Some(DelayedEcho {
        attacker: FighterSlot::P1,
        ticks_left: 1,
        damage: ECHO_DAMAGE,
    });
    let hp_before = echo.p2().hp;
    let _ = echo.step(DualInputFrame::NEUTRAL);
    assert_eq!(hp_before - echo.p2().hp, apply_percent(ECHO_DAMAGE, 150));

    // Wall slam (WALL_SLAM_BONUS_DAMAGE 35 -> +50% = 52).
    let mut wall = ArenaSimulation::default_duel();
    let p2 = wall.fighter_mut(FighterSlot::P2);
    p2.apply_effect(EffectId::TestDamageTaken);
    p2.position = Vec3::new(0.0, 0.0, -30.0);
    p2.action = ActionState::Hitstun {
        kind: HitstunKind::HeavyKnockback,
        ticks_left: 20,
        velocity: Vec3::new(0.0, 3.0, -18.0),
    };
    let hp_before = wall.p2().hp;
    let evs = wall.step(DualInputFrame::NEUTRAL);
    let expected = apply_percent(WALL_SLAM_BONUS_DAMAGE, 150);
    assert_eq!(hp_before - wall.p2().hp, expected);
    assert!(evs.contains(&CombatEvent::WallSlam {
        victim: FighterSlot::P2,
        damage: expected,
    }));
}

#[test]
fn speed_modifier_scales_walk_dash_and_sidestep_but_not_jump_gravity_or_knockback() {
    let measure = |buffed: bool, input_fn: &dyn Fn(usize) -> PlayerInputFrame, ticks: usize| {
        let mut sim = ArenaSimulation::default_duel();
        if buffed {
            sim.fighter_mut(FighterSlot::P1)
                .apply_effect(EffectId::TestSpeed);
        }
        let mut path_len = 0.0_f32;
        for t in 0..ticks {
            let prev = sim.p1().position;
            let _ = sim.step(p1_only(input_fn(t)));
            path_len += (sim.p1().position - prev).length();
        }
        (path_len, sim.p1().position.y)
    };

    // Walk forward: +50% speed -> 1.5x horizontal distance.
    let walk_in = |_| PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 1.0,
            strafe: 0.0,
        },
        ..PlayerInputFrame::NEUTRAL
    };
    let (base_walk, _) = measure(false, &walk_in, 10);
    let (fast_walk, _) = measure(true, &walk_in, 10);
    assert!(
        (fast_walk / base_walk - 1.5).abs() < 1e-4,
        "walk ratio: {fast_walk} / {base_walk}"
    );

    // Sidestep: +50% speed -> 1.5x lateral arc distance.
    let step_in = |t| PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 0.0,
            strafe: 1.0,
        },
        dash_just_pressed: t == 0,
        ..PlayerInputFrame::NEUTRAL
    };
    let (base_step, _) = measure(false, &step_in, 5);
    let (fast_step, _) = measure(true, &step_in, 5);
    assert!(
        (fast_step / base_step - 1.5).abs() < 1e-4,
        "sidestep ratio: {fast_step} / {base_step}"
    );

    // Homing dash: +50% speed -> 1.5x forward distance before stopping.
    let dash_in = |t| PlayerInputFrame {
        dash_just_pressed: t == 0,
        ..PlayerInputFrame::NEUTRAL
    };
    let (base_dash, _) = measure(false, &dash_in, 5);
    let (fast_dash, _) = measure(true, &dash_in, 5);
    assert!(
        (fast_dash / base_dash - 1.5).abs() < 1e-4,
        "dash ratio: {fast_dash} / {base_dash}"
    );

    // Jump height and gravity are NOT scaled.
    let jump_in = |t| PlayerInputFrame {
        jump_just_pressed: t == 0,
        ..PlayerInputFrame::NEUTRAL
    };
    let (_, base_y) = measure(false, &jump_in, 10);
    let (_, fast_y) = measure(true, &jump_in, 10);
    assert!(
        (base_y - fast_y).abs() < 1e-6,
        "jump y: {base_y} vs {fast_y}"
    );

    // Knockback is NOT scaled by victim's speed modifier.
    let knockback_dist = |buffed: bool| {
        let mut sim = close_duel(
            FighterArchetype::VesselBrawler,
            FighterArchetype::ArcaneZoner,
        );
        if buffed {
            sim.fighter_mut(FighterSlot::P2)
                .apply_effect(EffectId::TestSpeed);
        }
        let start = sim.p2().position;
        let _ = sim.step(p1_only(PlayerInputFrame {
            heavy_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        }));
        step_n(&mut sim, 40, DualInputFrame::NEUTRAL);
        sim.p2().position.distance(start)
    };
    let base_kb = knockback_dist(false);
    let fast_kb = knockback_dist(true);
    assert!(base_kb > 1.0);
    assert!(
        (base_kb - fast_kb).abs() < 1e-5,
        "kb: {base_kb} vs {fast_kb}"
    );
}

#[test]
fn energy_gain_and_cost_modifiers_act_through_real_inputs() {
    // EnergyGain (+50%): passive regen pulse gives 4 * 150 / 100 = 6.
    let mut regen = ArenaSimulation::default_duel();
    regen
        .fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestEnergyGain);
    let start_ce = regen.p1().energy;
    step_n(
        &mut regen,
        ENERGY_REGEN_INTERVAL_TICKS as usize,
        DualInputFrame::NEUTRAL,
    );
    assert_eq!(regen.p1().energy, start_ce + 6);

    // EnergyGain (+50%) on melee hit (Rush1 = 35 -> 52) and block (15 -> 22).
    let mut hit = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    hit.fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestEnergyGain);
    let start_ce = hit.p1().energy;
    assert!(land_p1_jab(&mut hit) > 0);
    assert_eq!(hit.p1().energy, start_ce + apply_percent(35, 150));

    let mut block = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    block
        .fighter_mut(FighterSlot::P2)
        .apply_effect(EffectId::TestEnergyGain);
    let p2_ce = block.p2().energy;
    let guard = PlayerInputFrame {
        guard_down: true,
        ..PlayerInputFrame::NEUTRAL
    };
    let _ = block.step(DualInputFrame {
        p1: PlayerInputFrame {
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
        p2: guard,
    });
    for _ in 0..10 {
        let evs = block.step(DualInputFrame {
            p1: PlayerInputFrame::NEUTRAL,
            p2: guard,
        });
        if evs
            .iter()
            .any(|e| matches!(e, CombatEvent::AttackBlocked { .. }))
        {
            break;
        }
    }
    assert_eq!(
        block.p2().energy,
        p2_ce + apply_percent(BLOCK_ENERGY_GAIN, 150)
    );

    // EnergyCost (+50%): EchoSlab (base 200 -> 300) and Vanish (base 150 -> 225).
    let mut cast = ArenaSimulation::default_duel();
    cast.fighter_mut(FighterSlot::P1).energy = 500;
    cast.fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestEnergyCost);
    let evs = cast.step(p1_only(PlayerInputFrame {
        technique_down: true,
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert!(evs.contains(&CombatEvent::TechniqueUsed {
        attacker: FighterSlot::P1,
        move_id: MoveId::EchoSlab,
        energy_spent: 300,
    }));
    assert_eq!(cast.p1().energy, 200);

    let mut vanish = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    vanish.fighter_mut(FighterSlot::P2).energy = 400;
    vanish
        .fighter_mut(FighterSlot::P2)
        .apply_effect(EffectId::TestEnergyCost);
    vanish.fighter_mut(FighterSlot::P2).action = ActionState::Hitstun {
        kind: HitstunKind::Light,
        ticks_left: 15,
        velocity: Vec3::ZERO,
    };
    let evs = vanish.step(DualInputFrame {
        p1: PlayerInputFrame::NEUTRAL,
        p2: PlayerInputFrame {
            guard_down: true,
            dash_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    });
    assert!(evs.contains(&CombatEvent::Vanished {
        defender: FighterSlot::P2,
        behind: FighterSlot::P1,
    }));
    assert_eq!(
        vanish.p2().energy,
        400 - apply_percent(VANISH_ENERGY_COST, 150)
    );
}

#[test]
fn effect_expires_on_exact_tick_and_zone_expiry_resets_flash_stacks() {
    let startup = move_spec(MoveId::Rush1).startup_ticks;
    // Rush1 connects on tick `startup + 1` of the move (first active tick).
    // Apply TestDamageDealt for `startup + 2` ticks -> active on impact tick.
    let mut still_active = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    still_active
        .fighter_mut(FighterSlot::P1)
        .apply_effect_for(EffectId::TestDamageDealt, startup + 2);
    assert_eq!(land_p1_jab(&mut still_active), 67);

    // Apply for `startup + 1` ticks -> expires on the exact impact tick -> normal 45 damage.
    let mut expired_exact = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    expired_exact
        .fighter_mut(FighterSlot::P1)
        .apply_effect_for(EffectId::TestDamageDealt, startup + 1);
    assert_eq!(land_p1_jab(&mut expired_exact), 45);

    // Zone expiry on the exact tick resets flash_stacks.
    let mut zone = ArenaSimulation::default_duel();
    let p1 = zone.fighter_mut(FighterSlot::P1);
    p1.apply_effect_for(EffectId::Zone, 5);
    p1.flash_stacks = 2;
    step_n(&mut zone, 4, DualInputFrame::NEUTRAL);
    assert_eq!(zone.p1().effect_ticks_left(EffectId::Zone), Some(1));
    assert_eq!(zone.p1().flash_stacks, 2);
    let _ = zone.step(DualInputFrame::NEUTRAL);
    assert_eq!(zone.p1().effect_ticks_left(EffectId::Zone), None);
    assert_eq!(zone.p1().flash_stacks, 0);
}

#[test]
fn disable_guard_blocks_starting_and_keeping_guard_while_finishing_blockstun() {
    let hold_guard = p1_only(PlayerInputFrame {
        guard_down: true,
        guard_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    });
    let keep_guard = p1_only(PlayerInputFrame {
        guard_down: true,
        ..PlayerInputFrame::NEUTRAL
    });

    // Cannot start guard from neutral.
    let mut start = ArenaSimulation::default_duel();
    start
        .fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestNoGuard);
    let _ = start.step(hold_guard);
    assert_eq!(
        start.p1().action,
        ActionState::Locomotion(LocomotionState::GroundedFree)
    );

    // Cannot keep guarding once disabled.
    let mut keep = ArenaSimulation::default_duel();
    let _ = keep.step(hold_guard);
    assert_eq!(
        keep.p1().action,
        ActionState::Guarding { blockstun_ticks: 0 }
    );
    keep.fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestNoGuard);
    let _ = keep.step(keep_guard);
    assert_eq!(
        keep.p1().action,
        ActionState::Locomotion(LocomotionState::GroundedFree)
    );

    // Blockstun already running finishes, then guard drops even if held.
    let mut stun = ArenaSimulation::default_duel();
    let p1 = stun.fighter_mut(FighterSlot::P1);
    p1.action = ActionState::Guarding { blockstun_ticks: 3 };
    p1.apply_effect(EffectId::TestNoGuard);
    let _ = stun.step(keep_guard);
    assert_eq!(
        stun.p1().action,
        ActionState::Guarding { blockstun_ticks: 2 }
    );
    let _ = stun.step(keep_guard);
    assert_eq!(
        stun.p1().action,
        ActionState::Guarding { blockstun_ticks: 1 }
    );
    let _ = stun.step(keep_guard);
    assert_eq!(
        stun.p1().action,
        ActionState::Locomotion(LocomotionState::GroundedFree)
    );
}

#[test]
fn disable_vanish_blocks_both_just_frame_and_stun_cancel_vanish() {
    // Just-Frame Vanish blocked.
    let mut jf = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    jf.fighter_mut(FighterSlot::P2)
        .apply_effect(EffectId::TestNoVanish);
    let _ = jf.step(p1_only(PlayerInputFrame {
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    step_n(&mut jf, 4, DualInputFrame::NEUTRAL);
    let mut vanished = false;
    let mut hit = false;
    for _ in 0..4 {
        let evs = jf.step(DualInputFrame {
            p1: PlayerInputFrame::NEUTRAL,
            p2: PlayerInputFrame {
                guard_just_pressed: true,
                ..PlayerInputFrame::NEUTRAL
            },
        });
        vanished |= evs
            .iter()
            .any(|e| matches!(e, CombatEvent::Vanished { .. }));
        hit |= evs
            .iter()
            .any(|e| matches!(e, CombatEvent::HitLanded { .. }));
    }
    assert!(!vanished);
    assert!(hit);

    // Stun-Cancel Vanish blocked.
    let mut sc = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let p2 = sc.fighter_mut(FighterSlot::P2);
    p2.energy = p2.stats().max_energy;
    p2.action = ActionState::Hitstun {
        kind: HitstunKind::Light,
        ticks_left: 15,
        velocity: Vec3::ZERO,
    };
    p2.apply_effect(EffectId::TestNoVanish);
    let evs = sc.step(DualInputFrame {
        p1: PlayerInputFrame::NEUTRAL,
        p2: PlayerInputFrame {
            guard_down: true,
            dash_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    });
    assert!(
        !evs.iter()
            .any(|e| matches!(e, CombatEvent::Vanished { .. }))
    );
    assert!(matches!(sc.p2().action, ActionState::Hitstun { .. }));
}

#[test]
fn disable_techniques_falls_through_to_normal_and_lets_running_cast_finish() {
    let tech_light = p1_only(PlayerInputFrame {
        technique_down: true,
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    });

    // From neutral with 0 energy and Techniques disabled: starts Rush1, no InsufficientEnergy.
    let mut neutral = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let p1 = neutral.fighter_mut(FighterSlot::P1);
    p1.energy = 0;
    p1.apply_effect(EffectId::TestNoTechniques);
    let evs = neutral.step(tech_light);
    assert!(matches!(
        neutral.p1().action,
        ActionState::Attacking {
            move_id: MoveId::Rush1,
            ..
        }
    ));
    assert!(!evs.iter().any(|e| matches!(
        e,
        CombatEvent::InsufficientEnergy { .. } | CombatEvent::TechniqueUsed { .. }
    )));

    // From Rush1 on-hit cancel window with 0 energy and Techniques disabled: cancels into Rush2.
    let mut cancel = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let _ = cancel.step(p1_only(PlayerInputFrame {
        light_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    for _ in 0..12 {
        let evs = cancel.step(DualInputFrame::NEUTRAL);
        if evs
            .iter()
            .any(|e| matches!(e, CombatEvent::HitLanded { .. }))
        {
            break;
        }
    }
    while cancel.p1().hitstop_ticks > 0 {
        let _ = cancel.step(DualInputFrame::NEUTRAL);
    }
    let p1 = cancel.fighter_mut(FighterSlot::P1);
    p1.energy = 0;
    p1.apply_effect(EffectId::TestNoTechniques);
    let evs = cancel.step(tech_light);
    assert!(matches!(
        cancel.p1().action,
        ActionState::Attacking {
            move_id: MoveId::Rush2,
            ..
        }
    ));
    assert!(!evs.iter().any(|e| matches!(
        e,
        CombatEvent::InsufficientEnergy { .. } | CombatEvent::TechniqueUsed { .. }
    )));

    // Already-running cast continues to completion when Techniques is disabled mid-cast.
    let mut running = ArenaSimulation::default_duel();
    let _ = running.step(tech_light);
    assert!(matches!(
        running.p1().action,
        ActionState::Casting {
            move_id: MoveId::EchoSlab,
            ..
        }
    ));
    running
        .fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestNoTechniques);
    while matches!(running.p1().action, ActionState::Casting { .. }) {
        let _ = running.step(DualInputFrame::NEUTRAL);
    }
    assert!(matches!(
        running.p1().action,
        ActionState::Attacking {
            move_id: MoveId::EchoSlab,
            ..
        }
    ));
}

#[test]
fn disable_jump_and_dash_make_those_presses_do_nothing() {
    // Jump disabled.
    let mut jump = ArenaSimulation::default_duel();
    jump.fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestNoJump);
    let _ = jump.step(p1_only(PlayerInputFrame {
        jump_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert_eq!(
        jump.p1().action,
        ActionState::Locomotion(LocomotionState::GroundedFree)
    );
    assert_eq!(jump.p1().position.y, 0.0);

    // Dash disabled blocks homing dash and sidestep.
    let mut dash = ArenaSimulation::default_duel();
    dash.fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestNoDash);
    let _ = dash.step(p1_only(PlayerInputFrame {
        dash_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert_eq!(
        dash.p1().action,
        ActionState::Locomotion(LocomotionState::GroundedFree)
    );
    let _ = dash.step(p1_only(PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 0.0,
            strafe: 1.0,
        },
        dash_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert_eq!(
        dash.p1().action,
        ActionState::Locomotion(LocomotionState::GroundedFree)
    );

    // Dash disabled also blocks LiftStrike -> AirPursuit cancel.
    let mut pursuit = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let _ = pursuit.step(p1_only(PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 1.0,
            strafe: 0.0,
        },
        heavy_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    for _ in 0..20 {
        let evs = pursuit.step(DualInputFrame::NEUTRAL);
        if evs
            .iter()
            .any(|e| matches!(e, CombatEvent::HitLanded { .. }))
        {
            break;
        }
    }
    while pursuit.p1().hitstop_ticks > 0 {
        let _ = pursuit.step(DualInputFrame::NEUTRAL);
    }
    pursuit
        .fighter_mut(FighterSlot::P1)
        .apply_effect(EffectId::TestNoDash);
    let _ = pursuit.step(p1_only(PlayerInputFrame {
        dash_just_pressed: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    assert!(matches!(
        pursuit.p1().action,
        ActionState::Attacking {
            move_id: MoveId::LiftStrike,
            ..
        }
    ));
}

#[test]
fn custom_fighter_stats_change_hp_energy_regen_damage_and_speed() {
    let custom = FighterStats {
        power: PowerTier::Apex,
        max_hp: 1500,
        damage_percent: 120,
        speed_percent: 125,
        max_energy: 1400,
        starting_energy: 500,
        energy_regen: 10,
    };

    // Custom HP, starting energy, regen pulse, and max energy cap.
    let mut sim = ArenaSimulation::default_duel();
    sim.fighter_mut(FighterSlot::P1).set_stats(custom);
    assert_eq!(sim.p1().hp, 1500);
    assert_eq!(sim.p1().energy, 500);
    step_n(
        &mut sim,
        ENERGY_REGEN_INTERVAL_TICKS as usize,
        DualInputFrame::NEUTRAL,
    );
    assert_eq!(sim.p1().energy, 510);
    step_n(&mut sim, 2000, DualInputFrame::NEUTRAL);
    assert_eq!(sim.p1().energy, 1400);

    // Custom damage_percent (120%): Rush1 45 -> 54, HeavySmash charged 175 -> 210.
    let mut dmg = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    dmg.fighter_mut(FighterSlot::P1).set_stats(custom);
    assert_eq!(land_p1_jab(&mut dmg), 54);

    let mut heavy = close_duel(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    heavy.fighter_mut(FighterSlot::P1).set_stats(custom);
    let hp_before = heavy.p2().hp;
    let _ = heavy.step(p1_only(PlayerInputFrame {
        heavy_just_pressed: true,
        heavy_down: true,
        ..PlayerInputFrame::NEUTRAL
    }));
    step_n(
        &mut heavy,
        usize::from(HEAVY_FULL_CHARGE_TICKS),
        p1_only(PlayerInputFrame {
            heavy_down: true,
            ..PlayerInputFrame::NEUTRAL
        }),
    );
    step_n(&mut heavy, 25, DualInputFrame::NEUTRAL);
    assert_eq!(hp_before - heavy.p2().hp, 210);

    // Custom speed_percent (125%): walk, sidestep, and dash are 1.25x faster.
    let measure_custom =
        |with_custom: bool, input_fn: &dyn Fn(usize) -> PlayerInputFrame, ticks: usize| {
            let mut s = ArenaSimulation::default_duel();
            if with_custom {
                s.fighter_mut(FighterSlot::P1).set_stats(custom);
            }
            let mut path_len = 0.0_f32;
            for t in 0..ticks {
                let prev = s.p1().position;
                let _ = s.step(p1_only(input_fn(t)));
                path_len += (s.p1().position - prev).length();
            }
            path_len
        };
    let walk_in = |_| PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 1.0,
            strafe: 0.0,
        },
        ..PlayerInputFrame::NEUTRAL
    };
    let step_in = |t| PlayerInputFrame {
        movement: LockOnMoveInput {
            forward: 0.0,
            strafe: 1.0,
        },
        dash_just_pressed: t == 0,
        ..PlayerInputFrame::NEUTRAL
    };
    let dash_in = |t| PlayerInputFrame {
        dash_just_pressed: t == 0,
        ..PlayerInputFrame::NEUTRAL
    };
    assert!(
        (measure_custom(true, &walk_in, 10) / measure_custom(false, &walk_in, 10) - 1.25).abs()
            < 1e-4
    );
    assert!(
        (measure_custom(true, &step_in, 5) / measure_custom(false, &step_in, 5) - 1.25).abs()
            < 1e-4
    );
    assert!(
        (measure_custom(true, &dash_in, 5) / measure_custom(false, &dash_in, 5) - 1.25).abs()
            < 1e-4
    );
}
