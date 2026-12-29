use super::*;
use crate::moves::{
    CancelCondition, HEAVY_FULL_CHARGE_TICKS, HEAVY_MAX_HOLD_TICKS, move_spec,
    validate_cancel_routes, validate_starter_routes,
};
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
            if let Some(kind) = move_spec(technique.move_id).spawns_projectile() {
                assert_eq!(projectile_spec(kind).move_id, technique.move_id, "{name}");
            }
        }
        assert_eq!(
            validate_starter_routes(spec.ground_starters),
            Ok(()),
            "{name}"
        );
        assert_eq!(validate_starter_routes(spec.air_starters), Ok(()), "{name}");
        for entry in spec.combo_overrides {
            assert_eq!(
                validate_cancel_routes(move_spec(entry.from).total_ticks(), entry.routes),
                Ok(()),
                "{name} override {:?}",
                entry.from
            );
        }
        assert!(spec.technique_bias_percent <= 100, "{name}");
        assert!(spec.retreat_percent <= 100, "{name}");
    }
}

#[test]
fn combo_override_replaces_move_branch_per_fighter() {
    const CUSTOM_RUSH1: [CancelRoute; 1] = [CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHit,
        target: CancelTarget::Move(MoveId::SweepKick),
    }];
    const OVERRIDES: [ComboOverride; 1] = [ComboOverride {
        from: MoveId::Rush1,
        routes: &CUSTOM_RUSH1,
    }];
    let custom = FighterSpec {
        combo_overrides: &OVERRIDES,
        ..VESSEL_BRAWLER
    };
    assert_eq!(custom.cancel_routes(MoveId::Rush1), &CUSTOM_RUSH1);
    assert_eq!(
        custom.cancel_routes(MoveId::Rush2),
        move_spec(MoveId::Rush2).cancel_routes
    );
    assert_eq!(
        VESSEL_BRAWLER.cancel_routes(MoveId::Rush1),
        move_spec(MoveId::Rush1).cancel_routes
    );
}
