use combat_core::*;

use crate::common::*;

#[test]
fn awakened_zone_discounts_technique_cost_and_boosts_energy_gain() {
    assert_eq!(effective_energy_cost(200, false), 200);
    assert_eq!(effective_energy_cost(200, true), 160);
    assert_eq!(scale_energy_gain(40, false), 40);
    assert_eq!(scale_energy_gain(40, true), 50);
}

#[test]
fn energy_regenerates_passively_without_holding_any_button() {
    let mut sim = ArenaSimulation::default_duel();
    step_n(&mut sim, 160, DualInputFrame::NEUTRAL);
    assert_eq!(sim.p1().energy, STARTING_ENERGY + 40);
    step_n(&mut sim, 6000, DualInputFrame::NEUTRAL);
    assert_eq!(sim.p1().energy, MAX_ENERGY);
}
