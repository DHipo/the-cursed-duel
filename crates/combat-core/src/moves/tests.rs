use super::*;

#[test]
fn every_move_spec_is_valid() {
    for id in MoveId::ALL {
        let spec = move_spec(id);
        let name = spec.label;
        assert!(!name.is_empty(), "{id:?}");
        assert!(spec.total_ticks() > 0, "{name}");
        assert!(spec.startup_homing_deg_per_tick >= 0.0, "{name}");
        match &spec.motion {
            MoveMotion::Stationary => {}
            MoveMotion::StartupStep {
                speed,
                stop_distance,
            }
            | MoveMotion::Pursuit3D {
                speed,
                stop_distance,
            } => {
                assert!(*speed > 0.0, "{name}");
                assert!(*stop_distance >= 0.0, "{name}");
            }
        }
        if let Some(strike) = spec.melee() {
            assert!(strike.hitbox_radius > 0.0, "{name}");
            assert!(strike.charged_damage >= strike.base_damage, "{name}");
        }
        assert_eq!(
            validate_cancel_routes(spec.total_ticks(), spec.cancel_routes),
            Ok(()),
            "{name}"
        );
    }
}

#[test]
fn validator_rejects_generic_route_shadowing_directional_route() {
    let bad = [
        CancelRoute {
            start_tick: 6,
            end_tick: 15,
            trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
            condition: CancelCondition::OnHitOrBlock,
            target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
        },
        CancelRoute {
            start_tick: 6,
            end_tick: 15,
            trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
            condition: CancelCondition::OnHitOrBlock,
            target: CancelTarget::Move(MoveId::LiftStrike),
        },
    ];
    assert!(validate_cancel_routes(18, &bad).is_err());

    let out_of_bounds = [CancelRoute {
        start_tick: 6,
        end_tick: 25,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHit,
        target: CancelTarget::Move(MoveId::Rush2),
    }];
    assert!(validate_cancel_routes(18, &out_of_bounds).is_err());
}
