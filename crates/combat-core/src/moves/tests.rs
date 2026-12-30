use super::validate::validate_technique_routes_with;
use super::*;
use crate::fighters::{FighterArchetype, fighter_spec};

#[test]
fn every_move_spec_is_valid() {
    for id in MoveId::ALL {
        let spec = move_spec(id);
        let name = spec.label;
        assert!(!name.is_empty(), "{id:?}");
        assert_eq!(validate_move_spec(spec), Ok(()), "{name}");
        assert!(spec.total_ticks() > 0, "{name}");
        assert!(spec.turn_per_tick >= 0.0, "{name}");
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
        for timed in spec.actions {
            if let Action::Strike(area, impact) = timed.action {
                assert!(area.radius > 0.0, "{name}");
                if let Some(charged) = impact.when_charged {
                    assert!(charged.damage >= impact.damage, "{name}");
                }
            }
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
                    .techniques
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
    assert!(validate_technique_routes_with(&one_route, TEST_MAX_ENERGY, |_| &OVER_BUDGET).is_err());
}

#[test]
fn validate_move_spec_rejects_bad_timelines_and_invalid_geometry() {
    use crate::impact::Impact;
    use crate::projectiles::{ProjectileShape, ProjectileSpec};

    static DUMMY_IMPACT: Impact = Impact::DEFAULT;
    static VALID_AREA: Area = Area {
        forward: 1.0,
        height: 1.0,
        radius: 0.5,
    };
    static ZERO_RADIUS_AREA: Area = Area {
        forward: 1.0,
        height: 1.0,
        radius: 0.0,
    };
    static NEG_RADIUS_AREA: Area = Area {
        forward: 1.0,
        height: 1.0,
        radius: -0.2,
    };
    static VALID_PROJ: ProjectileSpec = ProjectileSpec {
        shape: ProjectileShape::Orb,
        speed: 15.0,
        homing_deg_per_tick: 0.0,
        radius: 0.5,
        lifetime_ticks: 30,
        on_hit: &DUMMY_IMPACT,
    };
    static ZERO_RADIUS_PROJ: ProjectileSpec = ProjectileSpec {
        radius: 0.0,
        ..VALID_PROJ
    };
    static ZERO_LIFE_PROJ: ProjectileSpec = ProjectileSpec {
        lifetime_ticks: 0,
        ..VALID_PROJ
    };

    static BEFORE_ACTIVE: [TimedAction; 1] = [at(5, Action::Strike(VALID_AREA, &DUMMY_IMPACT))];
    static AFTER_ACTIVE: [TimedAction; 1] = [at(9, Action::Strike(VALID_AREA, &DUMMY_IMPACT))];
    static OUT_OF_ORDER: [TimedAction; 2] = [
        at(7, Action::Strike(VALID_AREA, &DUMMY_IMPACT)),
        at(6, Action::Shoot(&VALID_PROJ)),
    ];
    static SAME_TICK_VALID: [TimedAction; 2] = [
        at(6, Action::Strike(VALID_AREA, &DUMMY_IMPACT)),
        at(6, Action::Shoot(&VALID_PROJ)),
    ];
    static ZERO_STRIKE: [TimedAction; 1] = [at(6, Action::Strike(ZERO_RADIUS_AREA, &DUMMY_IMPACT))];
    static NEG_STRIKE: [TimedAction; 1] = [at(6, Action::Strike(NEG_RADIUS_AREA, &DUMMY_IMPACT))];
    static ZERO_PROJ_R: [TimedAction; 1] = [at(6, Action::Shoot(&ZERO_RADIUS_PROJ))];
    static ZERO_PROJ_LIFE: [TimedAction; 1] = [at(6, Action::Shoot(&ZERO_LIFE_PROJ))];

    let base = MoveSpec {
        label: "Valid",
        startup: 5,
        active: 3,
        recovery: 6,
        actions: &SAME_TICK_VALID,
        ..MoveSpec::DEFAULT
    };
    assert_eq!(validate_move_spec(&base), Ok(()));

    // Action on startup tick (<= startup).
    assert!(
        validate_move_spec(&MoveSpec {
            actions: &BEFORE_ACTIVE,
            ..base
        })
        .is_err()
    );
    // Action after active ticks (> startup + active = 8).
    assert!(
        validate_move_spec(&MoveSpec {
            actions: &AFTER_ACTIVE,
            ..base
        })
        .is_err()
    );
    // Action on a zero-active move.
    assert!(
        validate_move_spec(&MoveSpec {
            active: 0,
            actions: &BEFORE_ACTIVE,
            ..base
        })
        .is_err()
    );
    // Decreasing ticks in action list.
    assert!(
        validate_move_spec(&MoveSpec {
            actions: &OUT_OF_ORDER,
            ..base
        })
        .is_err()
    );
    // Non-positive strike or projectile radius and zero projectile lifetime.
    assert!(
        validate_move_spec(&MoveSpec {
            actions: &ZERO_STRIKE,
            ..base
        })
        .is_err()
    );
    assert!(
        validate_move_spec(&MoveSpec {
            actions: &NEG_STRIKE,
            ..base
        })
        .is_err()
    );
    assert!(
        validate_move_spec(&MoveSpec {
            actions: &ZERO_PROJ_R,
            ..base
        })
        .is_err()
    );
    assert!(
        validate_move_spec(&MoveSpec {
            actions: &ZERO_PROJ_LIFE,
            ..base
        })
        .is_err()
    );
}
