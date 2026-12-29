use super::*;
use crate::input_buffer::ButtonMask;
use crate::moves::{
    CancelCondition, CancelTarget, CancelTrigger, HEAVY_FULL_CHARGE_TICKS, HEAVY_MAX_HOLD_TICKS,
    move_spec, validate_cancel_routes, validate_starter_routes, validate_technique_routes,
};

#[test]
fn every_fighter_spec_is_valid() {
    for archetype in FighterArchetype::ALL {
        let spec = fighter_spec(archetype);
        let name = spec.label;
        assert!(!name.is_empty());
        assert!(spec.stats.max_hp > 0, "{name}");
        assert!(spec.stats.damage_percent > 0, "{name}");
        assert!(spec.stats.speed_percent > 0, "{name}");
        assert!(spec.stats.max_energy > 0, "{name}");
        assert!(
            spec.stats.starting_energy <= spec.stats.max_energy,
            "{name}"
        );
        assert!(spec.movement.dash_percent > 0, "{name}");
        assert!(spec.movement.sidestep_percent > 0, "{name}");

        let [first, second] = spec.boost_sequence;
        assert_ne!(first, second, "{name} needs two different boost keys");
        for key in spec.boost_sequence {
            assert!(!key.is_empty(), "{name}");
        }

        let window = spec.perfect_hit_charge;
        assert!(window.start <= window.end, "{name}");
        assert!(window.start > HEAVY_FULL_CHARGE_TICKS, "{name}");
        assert!(window.end < HEAVY_MAX_HOLD_TICKS, "{name}");

        assert_eq!(
            validate_technique_routes(spec.techniques, spec.stats.max_energy),
            Ok(()),
            "{name}"
        );
        assert_eq!(
            validate_starter_routes(spec.normals.ground_starters),
            Ok(()),
            "{name}"
        );
        assert_eq!(
            validate_starter_routes(spec.normals.air_starters),
            Ok(()),
            "{name}"
        );
        for entry in spec.normals.combo_overrides {
            assert_eq!(
                validate_cancel_routes(move_spec(entry.from).total_ticks(), entry.routes),
                Ok(()),
                "{name} override {:?}",
                entry.from
            );
        }
        let profile = spec.ai;
        assert!(
            profile.preferred_distance.is_finite() && profile.preferred_distance > 0.0,
            "{name}"
        );
        assert!(profile.aggression <= 100, "{name}");
        assert!(profile.technique <= 100, "{name}");
        assert!(profile.retreat <= 100, "{name}");
        assert!(profile.risk <= 100, "{name}");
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
    const CUSTOM_NORMALS: NormalMoves = NormalMoves {
        combo_overrides: &OVERRIDES,
        ..COMMON_NORMALS
    };
    let custom = FighterSpec {
        normals: &CUSTOM_NORMALS,
        ..brawler::SPEC
    };
    assert_eq!(custom.cancel_routes(MoveId::Rush1), &CUSTOM_RUSH1);
    assert_eq!(
        custom.cancel_routes(MoveId::Rush2),
        move_spec(MoveId::Rush2).cancel_routes
    );
    assert_eq!(
        brawler::SPEC.cancel_routes(MoveId::Rush1),
        move_spec(MoveId::Rush1).cancel_routes
    );
}

#[test]
fn movement_percents_match_original_float_scales_and_route_helpers_build_routes() {
    use crate::input_buffer::RelDir;
    use crate::moves::{TechniqueRoute, on, on_dir};

    assert_eq!(
        brawler::SPEC.movement.dash_scale().to_bits(),
        1.10_f32.to_bits()
    );
    assert_eq!(
        brawler::SPEC.movement.sidestep_scale().to_bits(),
        1.00_f32.to_bits()
    );
    assert_eq!(
        tactician::SPEC.movement.dash_scale().to_bits(),
        1.00_f32.to_bits()
    );
    assert_eq!(
        tactician::SPEC.movement.sidestep_scale().to_bits(),
        1.12_f32.to_bits()
    );

    assert_eq!(
        on(ButtonMask::HEAVY, MoveId::ShockwaveSlam),
        TechniqueRoute {
            direction: None,
            button: ButtonMask::HEAVY,
            move_id: MoveId::ShockwaveSlam,
        }
    );
    assert_eq!(
        on_dir(RelDir::Toward, ButtonMask::LIGHT, MoveId::EchoSlab),
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        }
    );
}
