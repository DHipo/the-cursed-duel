use super::*;
use crate::arena::ArenaSimulation;
use crate::combat::ActionState;
use crate::effects::{EffectSpec, MOMENTUM, Modifier};
use crate::impact::{Consequence, Impact, Target};
use crate::input::{DualInputFrame, FighterSlot};

static RIVAL_MARK: EffectSpec = EffectSpec {
    label: "Marca",
    duration_ticks: 120,
    modifiers: &[Modifier::DamageTaken(20)],
};

static WEAKEN_BURDEN: EffectSpec = EffectSpec {
    label: "Carga",
    duration_ticks: 180,
    modifiers: &[Modifier::DamageDealt(-50)],
};

static TAX_EFFECT: EffectSpec = EffectSpec {
    label: "Costo",
    duration_ticks: 60,
    modifiers: &[Modifier::EnergyCost(50)],
};

static PLANT_IMPACT: Impact = Impact {
    damage: 100,
    ..Impact::DEFAULT
};

static ENERGY_RITUAL: RitualSpec = RitualSpec {
    label: "Ritual de energia",
    keys: &[BoostKeys::NEAR_B],
    uses_per_round: 2,
    price: Price::Energy(200),
    effects: &[
        Consequence::Apply(Target::Caster, &BLOOD_PACT_EFFECT),
        Consequence::Apply(Target::Rival, &RIVAL_MARK),
    ],
};

static BURDEN_RITUAL: RitualSpec = RitualSpec {
    label: "Ritual de carga",
    keys: &[BoostKeys::NEAR_A, BoostKeys::FAR_A],
    uses_per_round: 1,
    price: Price::Burden(&WEAKEN_BURDEN),
    effects: &[
        Consequence::Apply(Target::Rival, &RIVAL_MARK),
        Consequence::Plant {
            after: 5,
            impact: &PLANT_IMPACT,
        },
    ],
};

static LETHAL_RITUAL: RitualSpec = RitualSpec {
    label: "Sacrificio",
    keys: &[BoostKeys::FAR_B],
    uses_per_round: 1,
    price: Price::HealthPercent {
        percent: 15,
        minimum: 80,
    },
    effects: &[
        Consequence::Apply(Target::Rival, &RIVAL_MARK),
        Consequence::Energy(Target::Rival, -100),
        Consequence::Plant {
            after: 5,
            impact: &PLANT_IMPACT,
        },
    ],
};

static FREE_ENERGY_RITUAL: RitualSpec = RitualSpec {
    label: "Gratis",
    keys: &[BoostKeys::NEAR_A],
    uses_per_round: 1,
    price: Price::Energy(0),
    effects: &[Consequence::Apply(Target::Rival, &RIVAL_MARK)],
};

#[test]
fn blood_pact_is_valid_and_matches_spec() {
    assert_eq!(validate_ritual(&BLOOD_PACT), Ok(()));
    assert_eq!(BLOOD_PACT.label, "Pacto de sangre");
    assert_eq!(BLOOD_PACT.keys.len(), 1);
    assert!(BLOOD_PACT.keys[0].is_single());
    assert_eq!(BLOOD_PACT.uses_per_round, 1);
    assert_eq!(
        BLOOD_PACT.price,
        Price::HealthPercent {
            percent: 15,
            minimum: 80,
        }
    );
    assert_eq!(BLOOD_PACT_EFFECT.label, "Sangre");
    assert_eq!(BLOOD_PACT_EFFECT.duration_ticks, 600);
    assert_eq!(BLOOD_PACT_EFFECT.modifiers, &[Modifier::DamageDealt(30)]);
}

#[test]
fn validate_ritual_enforces_keys_uses_effects_and_health_percent() {
    const TWO_KEYS: [BoostKeys; 2] = [BoostKeys::NEAR_A, BoostKeys::FAR_A];
    const THREE_KEYS: [BoostKeys; 3] = [BoostKeys::NEAR_A, BoostKeys::NEAR_B, BoostKeys::FAR_B];
    const FOUR_KEYS: [BoostKeys; 4] = [
        BoostKeys::NEAR_A,
        BoostKeys::NEAR_B,
        BoostKeys::FAR_A,
        BoostKeys::FAR_B,
    ];
    const EMPTY_KEY: [BoostKeys; 1] = [BoostKeys::NONE];
    const CHORD_KEY: [BoostKeys; 1] = [BoostKeys::NEAR_A.with(BoostKeys::FAR_A)];

    assert_eq!(
        validate_ritual(&RitualSpec {
            keys: &TWO_KEYS,
            ..BLOOD_PACT
        }),
        Ok(())
    );
    assert_eq!(
        validate_ritual(&RitualSpec {
            keys: &THREE_KEYS,
            ..BLOOD_PACT
        }),
        Ok(())
    );
    assert_eq!(validate_ritual(&ENERGY_RITUAL), Ok(()));
    assert_eq!(validate_ritual(&BURDEN_RITUAL), Ok(()));
    assert_eq!(
        validate_ritual(&RitualSpec {
            price: Price::HealthPercent {
                percent: 1,
                minimum: 0,
            },
            ..BLOOD_PACT
        }),
        Ok(())
    );
    assert_eq!(
        validate_ritual(&RitualSpec {
            price: Price::HealthPercent {
                percent: 100,
                minimum: 0,
            },
            ..BLOOD_PACT
        }),
        Ok(())
    );

    assert!(
        validate_ritual(&RitualSpec {
            keys: &[],
            ..BLOOD_PACT
        })
        .is_err()
    );
    assert!(
        validate_ritual(&RitualSpec {
            keys: &FOUR_KEYS,
            ..BLOOD_PACT
        })
        .is_err()
    );
    assert!(
        validate_ritual(&RitualSpec {
            keys: &EMPTY_KEY,
            ..BLOOD_PACT
        })
        .is_err()
    );
    assert!(
        validate_ritual(&RitualSpec {
            keys: &CHORD_KEY,
            ..BLOOD_PACT
        })
        .is_err()
    );
    assert!(
        validate_ritual(&RitualSpec {
            uses_per_round: 0,
            ..BLOOD_PACT
        })
        .is_err()
    );
    assert!(
        validate_ritual(&RitualSpec {
            effects: &[],
            ..BLOOD_PACT
        })
        .is_err()
    );
    assert!(
        validate_ritual(&RitualSpec {
            price: Price::HealthPercent {
                percent: 0,
                minimum: 80,
            },
            ..BLOOD_PACT
        })
        .is_err()
    );
    assert!(
        validate_ritual(&RitualSpec {
            price: Price::HealthPercent {
                percent: 101,
                minimum: 80,
            },
            ..BLOOD_PACT
        })
        .is_err()
    );
}

#[test]
fn perform_ritual_health_percent_charges_current_hp_with_minimum_and_applies_effect() {
    let mut sim = ArenaSimulation::default_duel();
    assert!(sim.perform_ritual(FighterSlot::P1, &BLOOD_PACT));
    assert_eq!(sim.p1().hp, 850);
    assert_eq!(
        sim.p1().effect_ticks_left(&BLOOD_PACT_EFFECT),
        Some(BLOOD_PACT_EFFECT.duration_ticks)
    );
    assert_eq!(sim.p1().outgoing_damage(100), 130);

    // At 400 HP, 15% is 60 < minimum 80, so 80 is charged.
    sim.fighter_mut(FighterSlot::P2).hp = 400;
    assert!(sim.perform_ritual(FighterSlot::P2, &BLOOD_PACT));
    assert_eq!(sim.p2().hp, 320);
    assert_eq!(
        sim.p2().effect_ticks_left(&BLOOD_PACT_EFFECT),
        Some(BLOOD_PACT_EFFECT.duration_ticks)
    );
}

#[test]
fn perform_ritual_lethal_health_price_applies_effects_and_knocks_out_on_next_tick() {
    let mut sim = ArenaSimulation::default_duel();
    sim.fighter_mut(FighterSlot::P1).hp = 50;
    sim.fighter_mut(FighterSlot::P2).energy = 300;

    assert!(sim.perform_ritual(FighterSlot::P1, &LETHAL_RITUAL));
    assert_eq!(sim.p1().hp, 0);
    assert!(sim.p1().is_knocked_out());
    assert_eq!(
        sim.p2().effect_ticks_left(&RIVAL_MARK),
        Some(RIVAL_MARK.duration_ticks)
    );
    assert_eq!(sim.p2().energy, 200);
    assert!(sim.p2().has_planted_impact());

    // Once knocked out, another ritual is refused without changing state.
    let snapshot = sim.clone();
    assert!(!sim.perform_ritual(FighterSlot::P1, &LETHAL_RITUAL));
    assert_eq!(sim, snapshot);

    // Normal knockout path settles at the end of the next tick.
    let _ = sim.step(DualInputFrame::NEUTRAL);
    assert_eq!(sim.p1().action, ActionState::KnockedOut);
    assert_eq!(
        sim.p2().effect_ticks_left(&RIVAL_MARK),
        Some(RIVAL_MARK.duration_ticks - 1)
    );
}

#[test]
fn perform_ritual_energy_price_uses_cost_modifiers_and_is_atomic_when_unaffordable() {
    // Without modifiers: 199 < 200 fails with zero state change.
    let mut sim = ArenaSimulation::default_duel();
    sim.fighter_mut(FighterSlot::P1).energy = 199;
    let before = sim.clone();
    assert!(!sim.perform_ritual(FighterSlot::P1, &ENERGY_RITUAL));
    assert_eq!(sim, before);

    // With Momentum (-20% cost -> 160): 159 fails, 160 succeeds.
    sim.fighter_mut(FighterSlot::P1).apply_effect(&MOMENTUM);
    sim.fighter_mut(FighterSlot::P1).energy = 159;
    let before_momentum = sim.clone();
    assert!(!sim.perform_ritual(FighterSlot::P1, &ENERGY_RITUAL));
    assert_eq!(sim, before_momentum);

    sim.fighter_mut(FighterSlot::P1).energy = 160;
    assert!(sim.perform_ritual(FighterSlot::P1, &ENERGY_RITUAL));
    assert_eq!(sim.p1().energy, 0);
    assert_eq!(
        sim.p1().effect_ticks_left(&BLOOD_PACT_EFFECT),
        Some(BLOOD_PACT_EFFECT.duration_ticks)
    );
    assert_eq!(
        sim.p2().effect_ticks_left(&RIVAL_MARK),
        Some(RIVAL_MARK.duration_ticks)
    );

    // With +50% energy cost -> 300: 299 fails, 300 succeeds.
    let mut taxed = ArenaSimulation::default_duel();
    taxed.fighter_mut(FighterSlot::P1).apply_effect(&TAX_EFFECT);
    taxed.fighter_mut(FighterSlot::P1).energy = 299;
    let before_tax = taxed.clone();
    assert!(!taxed.perform_ritual(FighterSlot::P1, &ENERGY_RITUAL));
    assert_eq!(taxed, before_tax);

    taxed.fighter_mut(FighterSlot::P1).energy = 300;
    assert!(taxed.perform_ritual(FighterSlot::P1, &ENERGY_RITUAL));
    assert_eq!(taxed.p1().energy, 0);
}

#[test]
fn perform_ritual_burden_price_applies_before_consequences() {
    let mut sim = ArenaSimulation::default_duel();
    assert!(sim.perform_ritual(FighterSlot::P1, &BURDEN_RITUAL));
    assert_eq!(
        sim.p1().effect_ticks_left(&WEAKEN_BURDEN),
        Some(WEAKEN_BURDEN.duration_ticks)
    );
    assert_eq!(
        sim.p2().effect_ticks_left(&RIVAL_MARK),
        Some(RIVAL_MARK.duration_ticks)
    );
    let planted: Vec<_> = sim.p2().planted.iter().collect();
    assert_eq!(planted.len(), 1);
    assert_eq!(planted[0].damage, 50);
}

#[test]
fn perform_ritual_refuses_knocked_out_caster_for_every_price_kind() {
    for ritual in [&BLOOD_PACT, &FREE_ENERGY_RITUAL, &BURDEN_RITUAL] {
        let mut sim = ArenaSimulation::default_duel();
        let p1 = sim.fighter_mut(FighterSlot::P1);
        p1.hp = 0;
        p1.action = ActionState::KnockedOut;
        let before = sim.clone();
        assert!(!sim.perform_ritual(FighterSlot::P1, ritual));
        assert_eq!(sim, before);
    }
}
