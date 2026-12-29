use crate::input_buffer::{ButtonMask, RelDir};
use crate::moves::{
    CancelCondition, CancelRoute, CancelTarget, CancelTrigger, CancelWindow, GuardBreak,
    HitReaction, MeleeStrike, MoveId, MoveMotion, MovePayload, MoveSpec, StarterRoute,
};

pub(super) const DEFAULT_STEP_STOP_DISTANCE: f32 = 1.05;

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

pub(crate) static RUSH1_SPEC: MoveSpec = MoveSpec {
    label: "Rush1",
    startup_ticks: 5,
    active_ticks: 3,
    recovery_ticks: 10,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 5.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 0.95,
        hitbox_height: 1.05,
        hitbox_radius: 0.52,
        base_damage: 45,
        charged_damage: 45,
        hitstop_ticks: 5,
        charged_hitstop_ticks: 5,
        blockstun_ticks: 11,
        energy_gain_on_hit: 35,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::LightFlinch {
            stun_ticks: 16,
            pushback_speed: 3.0,
        },
    }),
    cancel_routes: &RUSH1_CANCELS,
    technique_window: Some(CancelWindow {
        start_tick: 6,
        end_tick: 15,
        condition: CancelCondition::OnHitOrBlock,
    }),
};

pub(crate) static RUSH2_SPEC: MoveSpec = MoveSpec {
    label: "Rush2",
    startup_ticks: 6,
    active_ticks: 3,
    recovery_ticks: 12,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 5.5,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.00,
        hitbox_height: 1.05,
        hitbox_radius: 0.54,
        base_damage: 55,
        charged_damage: 55,
        hitstop_ticks: 6,
        charged_hitstop_ticks: 6,
        blockstun_ticks: 12,
        energy_gain_on_hit: 40,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::LightFlinch {
            stun_ticks: 18,
            pushback_speed: 3.2,
        },
    }),
    cancel_routes: &RUSH2_CANCELS,
    technique_window: Some(CancelWindow {
        start_tick: 7,
        end_tick: 18,
        condition: CancelCondition::OnHitOrBlock,
    }),
};

pub(crate) static RUSH3_SPEC: MoveSpec = MoveSpec {
    label: "Rush3",
    startup_ticks: 7,
    active_ticks: 4,
    recovery_ticks: 14,
    startup_homing_deg_per_tick: 10.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 6.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.05,
        hitbox_height: 1.10,
        hitbox_radius: 0.58,
        base_damage: 70,
        charged_damage: 70,
        hitstop_ticks: 7,
        charged_hitstop_ticks: 7,
        blockstun_ticks: 13,
        energy_gain_on_hit: 45,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::LightFlinch {
            stun_ticks: 21,
            pushback_speed: 3.8,
        },
    }),
    cancel_routes: &RUSH3_CANCELS,
    technique_window: Some(CancelWindow {
        start_tick: 8,
        end_tick: 22,
        condition: CancelCondition::OnHitOrBlock,
    }),
};

pub(crate) static RUSH_FINISHER_SPEC: MoveSpec = MoveSpec {
    label: "RushFinisher",
    startup_ticks: 8,
    active_ticks: 4,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 9.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 7.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.10,
        hitbox_height: 1.10,
        hitbox_radius: 0.62,
        base_damage: 110,
        charged_damage: 110,
        hitstop_ticks: 11,
        charged_hitstop_ticks: 11,
        blockstun_ticks: 14,
        energy_gain_on_hit: 55,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::HeavyKnockback {
            stun_ticks: 28,
            speed_xz: 13.5,
            speed_y: 3.2,
        },
    }),
    cancel_routes: &[],
    technique_window: None,
};

pub(crate) static HEAVY_SMASH_SPEC: MoveSpec = MoveSpec {
    label: "HeavySmash",
    startup_ticks: 10,
    active_ticks: 4,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 8.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 7.5,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.10,
        hitbox_height: 1.05,
        hitbox_radius: 0.65,
        base_damage: 120,
        charged_damage: 175,
        hitstop_ticks: 10,
        charged_hitstop_ticks: 15,
        blockstun_ticks: 15,
        energy_gain_on_hit: 55,
        can_critical_flash: true,
        guard_break: GuardBreak::WhenCharged,
        reaction: HitReaction::HeavyKnockback {
            stun_ticks: 32,
            speed_xz: 15.0,
            speed_y: 3.8,
        },
    }),
    cancel_routes: &[],
    technique_window: None,
};

pub(crate) static LIFT_STRIKE_SPEC: MoveSpec = MoveSpec {
    label: "LiftStrike",
    startup_ticks: 9,
    active_ticks: 4,
    recovery_ticks: 17,
    startup_homing_deg_per_tick: 9.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 6.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.00,
        hitbox_height: 1.10,
        hitbox_radius: 0.60,
        base_damage: 95,
        charged_damage: 95,
        hitstop_ticks: 11,
        charged_hitstop_ticks: 11,
        blockstun_ticks: 10,
        energy_gain_on_hit: 45,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::Launch {
            stun_ticks: 44,
            speed_xz: 2.0,
            speed_y: 12.0,
        },
    }),
    cancel_routes: &LIFT_STRIKE_CANCELS,
    technique_window: None,
};

pub(crate) static SWEEP_KICK_SPEC: MoveSpec = MoveSpec {
    label: "SweepKick",
    startup_ticks: 10,
    active_ticks: 4,
    recovery_ticks: 18,
    startup_homing_deg_per_tick: 8.0,
    airborne_move: false,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 5.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.05,
        hitbox_height: 0.45,
        hitbox_radius: 0.60,
        base_damage: 90,
        charged_damage: 90,
        hitstop_ticks: 9,
        charged_hitstop_ticks: 9,
        blockstun_ticks: 11,
        energy_gain_on_hit: 45,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::SweepKnockdown {
            knockdown_ticks: 26,
        },
    }),
    cancel_routes: &[],
    technique_window: None,
};

pub(crate) static AIR_PURSUIT_SPEC: MoveSpec = MoveSpec {
    label: "AirPursuit",
    startup_ticks: 14,
    active_ticks: 0,
    recovery_ticks: 0,
    startup_homing_deg_per_tick: 25.0,
    airborne_move: true,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::Pursuit3D {
        speed: 22.0,
        stop_distance: 1.25,
    },
    payload: MovePayload::Movement,
    cancel_routes: &AIR_PURSUIT_CANCELS,
    technique_window: None,
};

pub(crate) static AIR_RUSH1_SPEC: MoveSpec = MoveSpec {
    label: "AirRush1",
    startup_ticks: 5,
    active_ticks: 3,
    recovery_ticks: 10,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: true,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 4.5,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 0.95,
        hitbox_height: 1.00,
        hitbox_radius: 0.56,
        base_damage: 50,
        charged_damage: 50,
        hitstop_ticks: 5,
        charged_hitstop_ticks: 5,
        blockstun_ticks: 10,
        energy_gain_on_hit: 35,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::AirJuggle {
            stun_ticks: 24,
            speed_xz: 1.6,
            speed_y: 4.5,
        },
    }),
    cancel_routes: &AIR_RUSH1_CANCELS,
    technique_window: None,
};

pub(crate) static AIR_RUSH2_SPEC: MoveSpec = MoveSpec {
    label: "AirRush2",
    startup_ticks: 6,
    active_ticks: 3,
    recovery_ticks: 11,
    startup_homing_deg_per_tick: 12.0,
    airborne_move: true,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 4.8,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.00,
        hitbox_height: 1.00,
        hitbox_radius: 0.58,
        base_damage: 65,
        charged_damage: 65,
        hitstop_ticks: 6,
        charged_hitstop_ticks: 6,
        blockstun_ticks: 11,
        energy_gain_on_hit: 40,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::AirJuggle {
            stun_ticks: 26,
            speed_xz: 1.8,
            speed_y: 4.8,
        },
    }),
    cancel_routes: &AIR_RUSH2_CANCELS,
    technique_window: None,
};

pub(crate) static AIR_SMASH_DOWN_SPEC: MoveSpec = MoveSpec {
    label: "AirSmashDown",
    startup_ticks: 8,
    active_ticks: 4,
    recovery_ticks: 16,
    startup_homing_deg_per_tick: 10.0,
    airborne_move: true,
    super_armor_startup: false,
    energy_cost: 0,
    motion: MoveMotion::StartupStep {
        speed: 6.0,
        stop_distance: DEFAULT_STEP_STOP_DISTANCE,
    },
    payload: MovePayload::Melee(MeleeStrike {
        hitbox_forward: 1.05,
        hitbox_height: 0.95,
        hitbox_radius: 0.65,
        base_damage: 125,
        charged_damage: 125,
        hitstop_ticks: 13,
        charged_hitstop_ticks: 13,
        blockstun_ticks: 14,
        energy_gain_on_hit: 50,
        can_critical_flash: true,
        guard_break: GuardBreak::Never,
        reaction: HitReaction::MeteorSlam {
            stun_ticks: 30,
            speed_xz: 6.0,
            speed_y: -16.0,
        },
    }),
    cancel_routes: &[],
    technique_window: None,
};
