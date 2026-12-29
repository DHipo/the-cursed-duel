use super::*;
use crate::moves::{HEAVY_FULL_CHARGE_TICKS, HEAVY_MAX_HOLD_TICKS, move_spec};
use crate::projectiles::projectile_spec;

#[test]
fn every_fighter_spec_is_valid() {
    for archetype in FighterArchetype::ALL {
        let spec = fighter_spec(archetype);
        let name = spec.label;
        assert!(!name.is_empty());
        assert!(spec.homing_dash_speed_scale > 0.0, "{name}");
        assert!(spec.sidestep_speed_scale > 0.0, "{name}");

        let [first, second] = spec.boost_sequence;
        assert_ne!(first, second, "{name} needs two different boost keys");
        for key in spec.boost_sequence {
            assert!(!key.is_empty(), "{name}");
        }

        let window = spec.critical_flash_charge;
        assert!(window.start <= window.end, "{name}");
        assert!(window.start > HEAVY_FULL_CHARGE_TICKS, "{name}");
        assert!(window.end < HEAVY_MAX_HOLD_TICKS, "{name}");

        assert_ne!(spec.primary.move_id, spec.secondary.move_id, "{name}");
        for technique in [spec.primary, spec.secondary] {
            assert!(technique.energy_cost <= MAX_ENERGY, "{name}");
            // A projectile has to report the technique that throws it.
            if let Some(kind) = move_spec(technique.move_id).spawns_projectile {
                assert_eq!(projectile_spec(kind).move_id, technique.move_id, "{name}");
            }
        }
        assert!(spec.technique_bias_percent <= 100, "{name}");
        assert!(spec.retreat_percent <= 100, "{name}");
    }
}
