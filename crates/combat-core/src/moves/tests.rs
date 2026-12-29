use super::*;
use crate::fighters::{FighterArchetype, fighter_spec};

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
        if let Some(window) = spec.technique_window {
            assert!(
                window.start_tick >= 1
                    && window.start_tick <= window.end_tick
                    && window.end_tick <= spec.total_ticks(),
                "{name}: technique window out of bounds"
            );
        }
        let mut owners = FighterArchetype::ALL
            .iter()
            .filter(|&&arch| {
                fighter_spec(arch)
                    .ground_techniques
                    .iter()
                    .any(|route| route.move_id == id)
            })
            .peekable();
        if owners.peek().is_some() {
            for &arch in owners {
                let max_energy = fighter_spec(arch).stats.max_energy;
                assert!((1..=max_energy).contains(&spec.energy_cost), "{name}");
            }
        } else {
            assert_eq!(spec.energy_cost, 0, "{name}");
        }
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

#[test]
fn validator_checks_technique_routes() {
    const TEST_MAX_ENERGY: u16 = 1000;
    let valid = [
        TechniqueRoute {
            direction: None,
            button: ButtonMask::HEAVY,
            move_id: MoveId::ShockwaveSlam,
        },
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::LIGHT,
            move_id: MoveId::GravityPullOrb,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
    ];
    assert_eq!(validate_technique_routes(&valid, TEST_MAX_ENERGY), Ok(()));

    let duplicate_plain = [
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::ShockwaveSlam,
        },
    ];
    assert!(validate_technique_routes(&duplicate_plain, TEST_MAX_ENERGY).is_err());

    let duplicate_directional = [
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::LIGHT,
            move_id: MoveId::ShockwaveSlam,
        },
    ];
    assert!(validate_technique_routes(&duplicate_directional, TEST_MAX_ENERGY).is_err());

    let plain_before_directional = [
        TechniqueRoute {
            direction: None,
            button: ButtonMask::LIGHT,
            move_id: MoveId::EchoSlab,
        },
        TechniqueRoute {
            direction: Some(RelDir::Toward),
            button: ButtonMask::LIGHT,
            move_id: MoveId::ShockwaveSlam,
        },
    ];
    assert!(validate_technique_routes(&plain_before_directional, TEST_MAX_ENERGY).is_err());

    let zero_cost = [TechniqueRoute {
        direction: None,
        button: ButtonMask::LIGHT,
        move_id: MoveId::Rush1,
    }];
    assert!(validate_technique_routes(&zero_cost, TEST_MAX_ENERGY).is_err());

    static OVER_BUDGET: MoveSpec = MoveSpec {
        energy_cost: TEST_MAX_ENERGY + 1,
        ..*move_spec(MoveId::EchoSlab)
    };
    let one_route = [TechniqueRoute {
        direction: None,
        button: ButtonMask::LIGHT,
        move_id: MoveId::EchoSlab,
    }];
    assert!(
        validate_technique_routes_with(
            &one_route,
            TEST_MAX_ENERGY,
            |_| &OVER_BUDGET,
            projectile_spec
        )
        .is_err()
    );

    static WRONG_PROJECTILE: ProjectileSpec = ProjectileSpec {
        move_id: MoveId::RepulsorBlast,
        ..*projectile_spec(ProjectileKind::EchoSlab)
    };
    assert!(
        validate_technique_routes_with(&one_route, TEST_MAX_ENERGY, move_spec, |_| {
            &WRONG_PROJECTILE
        })
        .is_err()
    );
}
