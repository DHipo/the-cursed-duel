use combat_core::*;

use crate::common::*;

#[test]
fn momentum_discounts_technique_cost_and_boosts_energy_gain() {
    let base = ModifierTotals::new();
    let momentum = ModifierTotals::from_modifiers(effect_spec(EffectId::Momentum).modifiers);
    assert_eq!(base.energy_cost(200), 200);
    assert_eq!(momentum.energy_cost(200), 160);
    assert_eq!(base.energy_gain(40), 40);
    assert_eq!(momentum.energy_gain(40), 50);
}

#[test]
fn energy_regenerates_passively_without_holding_any_button() {
    let mut sim = ArenaSimulation::default_duel();
    let stats = sim.p1().stats();
    step_n(&mut sim, 160, DualInputFrame::NEUTRAL);
    assert_eq!(
        sim.p1().energy,
        stats.starting_energy + 10 * stats.energy_regen
    );
    step_n(&mut sim, 6000, DualInputFrame::NEUTRAL);
    assert_eq!(sim.p1().energy, stats.max_energy);
}
