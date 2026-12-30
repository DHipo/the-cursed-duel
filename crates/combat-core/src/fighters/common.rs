use super::NormalMoves;
use crate::combat::HitstunKind;
use crate::impact::{Impact, Reaction};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::moves::{
    Action, Area, CancelCondition, CancelRoute, CancelTarget, CancelTrigger, CancelWindow, MoveId,
    MoveMotion, MoveSpec, StarterRoute, at,
};

pub(super) const DEFAULT_STEP_STOP_DISTANCE: f32 = 1.05;

pub(super) const fn step(speed: f32) -> MoveMotion {
    MoveMotion::StartupStep {
        speed,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    }
}

const GROUND_NORMAL: MoveSpec = MoveSpec {
    can_perfect_hit: true,
    ..MoveSpec::DEFAULT
};

const AIR_NORMAL: MoveSpec = MoveSpec {
    airborne: true,
    ..GROUND_NORMAL
};

/// Default physical starters and empty cancel overrides shared by standard fighters.
pub const COMMON_NORMALS: NormalMoves = NormalMoves {
    ground_starters: &DEFAULT_GROUND_STARTERS,
    air_starters: &DEFAULT_AIR_STARTERS,
    combo_overrides: &[],
};

/// Default grounded starter routes shared by BT3-style fighters.
pub const DEFAULT_GROUND_STARTERS: [StarterRoute; 4] = [
    StarterRoute {
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    StarterRoute {
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        target: CancelTarget::Move(MoveId::SweepKick),
    },
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
    },
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        target: CancelTarget::Move(MoveId::Rush1),
    },
];

/// Default airborne starter routes shared by BT3-style fighters.
pub const DEFAULT_AIR_STARTERS: [StarterRoute; 2] = [
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        target: CancelTarget::Move(MoveId::AirSmashDown),
    },
    StarterRoute {
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        target: CancelTarget::Move(MoveId::AirRush1),
    },
];

const RUSH1_CANCELS: [CancelRoute; 4] = [
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::SweepKick),
    },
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
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::Rush2),
    },
];

const RUSH2_CANCELS: [CancelRoute; 4] = [
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::SweepKick),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 17,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::Rush3),
    },
];

const RUSH3_CANCELS: [CancelRoute; 4] = [
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::DirButton(RelDir::Toward, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::LiftStrike),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::DirButton(RelDir::Away, ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::SweepKick),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::ChargeableMove(MoveId::HeavySmash),
    },
    CancelRoute {
        start_tick: 8,
        end_tick: 20,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHit,
        target: CancelTarget::Move(MoveId::RushFinisher),
    },
];

const LIFT_STRIKE_CANCELS: [CancelRoute; 1] = [CancelRoute {
    start_tick: 10,
    end_tick: 26,
    trigger: CancelTrigger::AnyButton(ButtonMask::DASH),
    condition: CancelCondition::OnHit,
    target: CancelTarget::Move(MoveId::AirPursuit),
}];

const AIR_PURSUIT_CANCELS: [CancelRoute; 2] = [
    CancelRoute {
        start_tick: 7,
        end_tick: 14,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::Always,
        target: CancelTarget::Move(MoveId::AirSmashDown),
    },
    CancelRoute {
        start_tick: 7,
        end_tick: 14,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::Always,
        target: CancelTarget::Move(MoveId::AirRush1),
    },
];

const AIR_RUSH1_CANCELS: [CancelRoute; 2] = [
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::AirSmashDown),
    },
    CancelRoute {
        start_tick: 6,
        end_tick: 15,
        trigger: CancelTrigger::AnyButton(ButtonMask::LIGHT),
        condition: CancelCondition::OnHitOrBlock,
        target: CancelTarget::Move(MoveId::AirRush2),
    },
];

const AIR_RUSH2_CANCELS: [CancelRoute; 1] = [CancelRoute {
    start_tick: 7,
    end_tick: 16,
    trigger: CancelTrigger::AnyButton(ButtonMask::HEAVY),
    condition: CancelCondition::OnHitOrBlock,
    target: CancelTarget::Move(MoveId::AirSmashDown),
}];

const RUSH1_IMPACT: Impact = Impact {
    damage: 45,
    hitstop: 5,
    blockstun: 11,
    energy_on_hit: 35,
    reaction: Reaction::Stun {
        kind: HitstunKind::Light,
        ticks: 16,
        push: 3.0,
        lift: 0.0,
    },
    ..Impact::DEFAULT
};

const RUSH2_IMPACT: Impact = Impact {
    damage: 55,
    hitstop: 6,
    blockstun: 12,
    energy_on_hit: 40,
    reaction: Reaction::Stun {
        kind: HitstunKind::Light,
        ticks: 18,
        push: 3.2,
        lift: 0.0,
    },
    ..Impact::DEFAULT
};

const RUSH3_IMPACT: Impact = Impact {
    damage: 70,
    hitstop: 7,
    blockstun: 13,
    energy_on_hit: 45,
    reaction: Reaction::Stun {
        kind: HitstunKind::Light,
        ticks: 21,
        push: 3.8,
        lift: 0.0,
    },
    ..Impact::DEFAULT
};

const RUSH_FINISHER_IMPACT: Impact = Impact {
    damage: 110,
    hitstop: 11,
    blockstun: 14,
    energy_on_hit: 55,
    reaction: Reaction::Stun {
        kind: HitstunKind::HeavyKnockback,
        ticks: 28,
        push: 13.5,
        lift: 3.2,
    },
    ..Impact::DEFAULT
};

const HEAVY_SMASH_NORMAL: Impact = Impact {
    damage: 120,
    hitstop: 10,
    blockstun: 15,
    energy_on_hit: 55,
    reaction: Reaction::Stun {
        kind: HitstunKind::HeavyKnockback,
        ticks: 32,
        push: 15.0,
        lift: 3.8,
    },
    ..Impact::DEFAULT
};

const HEAVY_SMASH_CHARGED: Impact = Impact {
    damage: 175,
    hitstop: 15,
    breaks_guard: true,
    ..HEAVY_SMASH_NORMAL
};

const HEAVY_SMASH_IMPACT: Impact = Impact {
    when_charged: Some(&HEAVY_SMASH_CHARGED),
    ..HEAVY_SMASH_NORMAL
};

const LIFT_STRIKE_IMPACT: Impact = Impact {
    damage: 95,
    hitstop: 11,
    blockstun: 10,
    energy_on_hit: 45,
    reaction: Reaction::Stun {
        kind: HitstunKind::Launched,
        ticks: 44,
        push: 2.0,
        lift: 12.0,
    },
    ..Impact::DEFAULT
};

const SWEEP_KICK_IMPACT: Impact = Impact {
    damage: 90,
    hitstop: 9,
    blockstun: 11,
    energy_on_hit: 45,
    reaction: Reaction::Knockdown { ticks: 26 },
    ..Impact::DEFAULT
};

const AIR_RUSH1_IMPACT: Impact = Impact {
    damage: 50,
    hitstop: 5,
    blockstun: 10,
    energy_on_hit: 35,
    reaction: Reaction::Stun {
        kind: HitstunKind::Launched,
        ticks: 24,
        push: 1.6,
        lift: 4.5,
    },
    ..Impact::DEFAULT
};

const AIR_RUSH2_IMPACT: Impact = Impact {
    damage: 65,
    hitstop: 6,
    blockstun: 11,
    energy_on_hit: 40,
    reaction: Reaction::Stun {
        kind: HitstunKind::Launched,
        ticks: 26,
        push: 1.8,
        lift: 4.8,
    },
    ..Impact::DEFAULT
};

const AIR_SMASH_DOWN_IMPACT: Impact = Impact {
    damage: 125,
    hitstop: 13,
    blockstun: 14,
    energy_on_hit: 50,
    reaction: Reaction::Stun {
        kind: HitstunKind::MeteorSlam,
        ticks: 30,
        push: 6.0,
        lift: -16.0,
    },
    ..Impact::DEFAULT
};

pub(crate) static RUSH1_SPEC: MoveSpec = MoveSpec {
    label: "Rush1",
    startup: 5,
    active: 3,
    recovery: 10,
    turn_per_tick: 12.0,
    motion: step(5.0),
    actions: &[at(
        6,
        Action::Strike(
            Area {
                forward: 0.95,
                height: 1.05,
                radius: 0.52,
            },
            &RUSH1_IMPACT,
        ),
    )],
    cancel_routes: &RUSH1_CANCELS,
    technique_window: Some(CancelWindow {
        start_tick: 6,
        end_tick: 15,
        condition: CancelCondition::OnHitOrBlock,
    }),
    ..GROUND_NORMAL
};

pub(crate) static RUSH2_SPEC: MoveSpec = MoveSpec {
    label: "Rush2",
    startup: 6,
    active: 3,
    recovery: 12,
    turn_per_tick: 12.0,
    motion: step(5.5),
    actions: &[at(
        7,
        Action::Strike(
            Area {
                forward: 1.00,
                height: 1.05,
                radius: 0.54,
            },
            &RUSH2_IMPACT,
        ),
    )],
    cancel_routes: &RUSH2_CANCELS,
    technique_window: Some(CancelWindow {
        start_tick: 7,
        end_tick: 18,
        condition: CancelCondition::OnHitOrBlock,
    }),
    ..GROUND_NORMAL
};

pub(crate) static RUSH3_SPEC: MoveSpec = MoveSpec {
    label: "Rush3",
    startup: 7,
    active: 4,
    recovery: 14,
    turn_per_tick: 10.0,
    motion: step(6.0),
    actions: &[at(
        8,
        Action::Strike(
            Area {
                forward: 1.05,
                height: 1.10,
                radius: 0.58,
            },
            &RUSH3_IMPACT,
        ),
    )],
    cancel_routes: &RUSH3_CANCELS,
    technique_window: Some(CancelWindow {
        start_tick: 8,
        end_tick: 22,
        condition: CancelCondition::OnHitOrBlock,
    }),
    ..GROUND_NORMAL
};

pub(crate) static RUSH_FINISHER_SPEC: MoveSpec = MoveSpec {
    label: "RushFinisher",
    startup: 8,
    active: 4,
    recovery: 18,
    turn_per_tick: 9.0,
    motion: step(7.0),
    actions: &[at(
        9,
        Action::Strike(
            Area {
                forward: 1.10,
                height: 1.10,
                radius: 0.62,
            },
            &RUSH_FINISHER_IMPACT,
        ),
    )],
    ..GROUND_NORMAL
};

pub(crate) static HEAVY_SMASH_SPEC: MoveSpec = MoveSpec {
    label: "HeavySmash",
    startup: 10,
    active: 4,
    recovery: 18,
    turn_per_tick: 8.0,
    motion: step(7.5),
    actions: &[at(
        11,
        Action::Strike(
            Area {
                forward: 1.10,
                height: 1.05,
                radius: 0.65,
            },
            &HEAVY_SMASH_IMPACT,
        ),
    )],
    ..GROUND_NORMAL
};

pub(crate) static LIFT_STRIKE_SPEC: MoveSpec = MoveSpec {
    label: "LiftStrike",
    startup: 9,
    active: 4,
    recovery: 17,
    turn_per_tick: 9.0,
    motion: step(6.0),
    actions: &[at(
        10,
        Action::Strike(
            Area {
                forward: 1.00,
                height: 1.10,
                radius: 0.60,
            },
            &LIFT_STRIKE_IMPACT,
        ),
    )],
    cancel_routes: &LIFT_STRIKE_CANCELS,
    ..GROUND_NORMAL
};

pub(crate) static SWEEP_KICK_SPEC: MoveSpec = MoveSpec {
    label: "SweepKick",
    startup: 10,
    active: 4,
    recovery: 18,
    turn_per_tick: 8.0,
    motion: step(5.0),
    actions: &[at(
        11,
        Action::Strike(
            Area {
                forward: 1.05,
                height: 0.45,
                radius: 0.60,
            },
            &SWEEP_KICK_IMPACT,
        ),
    )],
    ..GROUND_NORMAL
};

pub(crate) static AIR_PURSUIT_SPEC: MoveSpec = MoveSpec {
    label: "AirPursuit",
    startup: 14,
    turn_per_tick: 25.0,
    airborne: true,
    motion: MoveMotion::Pursuit3D {
        speed: 22.0,
        stop_distance: 1.25,
    },
    cancel_routes: &AIR_PURSUIT_CANCELS,
    ..MoveSpec::DEFAULT
};

pub(crate) static AIR_RUSH1_SPEC: MoveSpec = MoveSpec {
    label: "AirRush1",
    startup: 5,
    active: 3,
    recovery: 10,
    turn_per_tick: 12.0,
    motion: step(4.5),
    actions: &[at(
        6,
        Action::Strike(
            Area {
                forward: 0.95,
                height: 1.00,
                radius: 0.56,
            },
            &AIR_RUSH1_IMPACT,
        ),
    )],
    cancel_routes: &AIR_RUSH1_CANCELS,
    ..AIR_NORMAL
};

pub(crate) static AIR_RUSH2_SPEC: MoveSpec = MoveSpec {
    label: "AirRush2",
    startup: 6,
    active: 3,
    recovery: 11,
    turn_per_tick: 12.0,
    motion: step(4.8),
    actions: &[at(
        7,
        Action::Strike(
            Area {
                forward: 1.00,
                height: 1.00,
                radius: 0.58,
            },
            &AIR_RUSH2_IMPACT,
        ),
    )],
    cancel_routes: &AIR_RUSH2_CANCELS,
    ..AIR_NORMAL
};

pub(crate) static AIR_SMASH_DOWN_SPEC: MoveSpec = MoveSpec {
    label: "AirSmashDown",
    startup: 8,
    active: 4,
    recovery: 16,
    turn_per_tick: 10.0,
    motion: step(6.0),
    actions: &[at(
        9,
        Action::Strike(
            Area {
                forward: 1.05,
                height: 0.95,
                radius: 0.65,
            },
            &AIR_SMASH_DOWN_IMPACT,
        ),
    )],
    ..AIR_NORMAL
};
