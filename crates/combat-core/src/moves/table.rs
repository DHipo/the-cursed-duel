use crate::fighters::{brawler, common, tactician};
use crate::moves::MoveSpec;

/// Exhaustive move identifier table for the mirror BT3 kit + 2 asymmetric archetype kits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveId {
    Rush1,
    Rush2,
    Rush3,
    RushFinisher,
    HeavySmash,
    LiftStrike,
    SweepKick,
    AirPursuit,
    AirRush1,
    AirRush2,
    AirSmashDown,
    // Brawler signature techniques
    EchoSlab,
    ShockwaveSlam,
    // Arcane Tactician signature techniques
    GravityPullOrb,
    RepulsorBlast,
    // Synthetic moves compiled only in unit tests to exercise timeline features through the engine.
    #[cfg(test)]
    TestDoubleStrike,
    #[cfg(test)]
    TestStrikeAndShot,
    #[cfg(test)]
    TestSharedShotA,
    #[cfg(test)]
    TestSharedShotB,
    #[cfg(test)]
    TestTriggerA,
    #[cfg(test)]
    TestTriggerB,
    #[cfg(test)]
    TestSelfBuff,
    #[cfg(test)]
    TestSelfDebuff,
    #[cfg(test)]
    TestTradeoffBuff,
    #[cfg(test)]
    TestComposition,
}

impl MoveId {
    /// Every defined move, for exhaustive invariant checks.
    pub const ALL: [Self; 15] = [
        Self::Rush1,
        Self::Rush2,
        Self::Rush3,
        Self::RushFinisher,
        Self::HeavySmash,
        Self::LiftStrike,
        Self::SweepKick,
        Self::AirPursuit,
        Self::AirRush1,
        Self::AirRush2,
        Self::AirSmashDown,
        Self::EchoSlab,
        Self::ShockwaveSlam,
        Self::GravityPullOrb,
        Self::RepulsorBlast,
    ];

    /// Returns a compact human-readable label for telemetry HUD rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        move_spec(self).label
    }

    /// Only physical strikes can become a timed Perfect Hit; energy techniques cannot.
    #[must_use]
    pub const fn can_perfect_hit(self) -> bool {
        move_spec(self).can_perfect_hit
    }
}

/// Exhaustive compile-time lookup of static frame data for any [`MoveId`].
#[must_use]
pub const fn move_spec(id: MoveId) -> &'static MoveSpec {
    match id {
        MoveId::Rush1 => &common::RUSH1_SPEC,
        MoveId::Rush2 => &common::RUSH2_SPEC,
        MoveId::Rush3 => &common::RUSH3_SPEC,
        MoveId::RushFinisher => &common::RUSH_FINISHER_SPEC,
        MoveId::HeavySmash => &common::HEAVY_SMASH_SPEC,
        MoveId::LiftStrike => &common::LIFT_STRIKE_SPEC,
        MoveId::SweepKick => &common::SWEEP_KICK_SPEC,
        MoveId::AirPursuit => &common::AIR_PURSUIT_SPEC,
        MoveId::AirRush1 => &common::AIR_RUSH1_SPEC,
        MoveId::AirRush2 => &common::AIR_RUSH2_SPEC,
        MoveId::AirSmashDown => &common::AIR_SMASH_DOWN_SPEC,
        MoveId::EchoSlab => &brawler::ECHO_SLAB_SPEC,
        MoveId::ShockwaveSlam => &brawler::SHOCKWAVE_SLAM_SPEC,
        MoveId::GravityPullOrb => &tactician::GRAVITY_PULL_ORB_SPEC,
        MoveId::RepulsorBlast => &tactician::REPULSOR_BLAST_SPEC,
        #[cfg(test)]
        MoveId::TestDoubleStrike => &test_moves::DOUBLE_STRIKE_SPEC,
        #[cfg(test)]
        MoveId::TestStrikeAndShot => &test_moves::STRIKE_AND_SHOT_SPEC,
        #[cfg(test)]
        MoveId::TestSharedShotA => &test_moves::SHARED_SHOT_A_SPEC,
        #[cfg(test)]
        MoveId::TestSharedShotB => &test_moves::SHARED_SHOT_B_SPEC,
        #[cfg(test)]
        MoveId::TestTriggerA => &test_moves::TRIGGER_A_SPEC,
        #[cfg(test)]
        MoveId::TestTriggerB => &test_moves::TRIGGER_B_SPEC,
        #[cfg(test)]
        MoveId::TestSelfBuff => &test_moves::SELF_BUFF_SPEC,
        #[cfg(test)]
        MoveId::TestSelfDebuff => &test_moves::SELF_DEBUFF_SPEC,
        #[cfg(test)]
        MoveId::TestTradeoffBuff => &test_moves::TRADEOFF_BUFF_SPEC,
        #[cfg(test)]
        MoveId::TestComposition => &crate::composition_tests::TECHNIQUE,
    }
}

#[cfg(test)]
pub(crate) mod test_moves {
    use crate::combat::HitstunKind;
    use crate::effects::{EffectSpec, Modifier};
    use crate::impact::{Consequence, Impact, Reaction, Target};
    use crate::moves::{Action, Area, MoveSpec, at};
    use crate::projectiles::{ProjectileShape, ProjectileSpec};

    pub(crate) static SELF_BUFF: EffectSpec = EffectSpec {
        label: "TEST_BUFF",
        duration_ticks: 180,
        modifiers: &[Modifier::DamageDealt(30)],
    };

    pub(crate) static RIVAL_DEBUFF: EffectSpec = EffectSpec {
        label: "TEST_DEBUFF",
        duration_ticks: 180,
        modifiers: &[Modifier::DamageTaken(25)],
    };

    pub(crate) static OTHER_BUFF: EffectSpec = EffectSpec {
        label: "OTHER_BUFF",
        duration_ticks: 120,
        modifiers: &[Modifier::Speed(20)],
    };

    pub(crate) static OTHER_DEBUFF: EffectSpec = EffectSpec {
        label: "OTHER_DEBUFF",
        duration_ticks: 120,
        modifiers: &[Modifier::DamageDealt(-30)],
    };

    pub(crate) static SELF_HARM: EffectSpec = EffectSpec {
        label: "TEST_HARM",
        duration_ticks: 180,
        modifiers: &[Modifier::DamageTaken(20)],
    };

    static DOUBLE_FIRST_IMPACT: Impact = Impact {
        damage: 30,
        hitstop: 1,
        blockstun: 2,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 1,
            push: 0.0,
            lift: 0.0,
        },
        ..Impact::DEFAULT
    };

    static DOUBLE_SECOND_IMPACT: Impact = Impact {
        damage: 55,
        hitstop: 3,
        blockstun: 8,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 12,
            push: 0.0,
            lift: 0.0,
        },
        ..Impact::DEFAULT
    };

    static COMBO_STRIKE_IMPACT: Impact = Impact {
        damage: 40,
        hitstop: 2,
        blockstun: 8,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 16,
            push: 0.0,
            lift: 0.0,
        },
        ..Impact::DEFAULT
    };

    static SHARED_SHOT_IMPACT: Impact = Impact {
        damage: 50,
        hitstop: 4,
        blockstun: 10,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 14,
            push: 2.0,
            lift: 0.0,
        },
        ..Impact::DEFAULT
    };

    pub(crate) static SHARED_PROJECTILE: ProjectileSpec = ProjectileSpec {
        shape: ProjectileShape::Orb,
        speed: 20.0,
        homing_deg_per_tick: 0.0,
        radius: 0.50,
        lifetime_ticks: 45,
        on_hit: &SHARED_SHOT_IMPACT,
    };

    static TRIGGER_PLANT_IMPACT: Impact = Impact {
        damage: 40,
        hitstop: 4,
        blockstun: 8,
        reaction: Reaction::Stun {
            kind: HitstunKind::Light,
            ticks: 10,
            push: 0.0,
            lift: 0.0,
        },
        ..Impact::DEFAULT
    };

    // Strike 0 reaches 1.0 + 0.7 + 0.45 = 2.15m; Strike 1 reaches 0.6 + 0.35 + 0.45 = 1.40m.
    pub(crate) static DOUBLE_STRIKE_SPEC: MoveSpec = MoveSpec {
        label: "TestDoubleStrike",
        startup: 3,
        active: 8,
        recovery: 6,
        actions: &[
            at(
                4,
                Action::Strike(
                    Area {
                        forward: 1.0,
                        height: 1.0,
                        radius: 0.70,
                    },
                    &DOUBLE_FIRST_IMPACT,
                ),
            ),
            at(
                8,
                Action::Strike(
                    Area {
                        forward: 0.6,
                        height: 1.0,
                        radius: 0.35,
                    },
                    &DOUBLE_SECOND_IMPACT,
                ),
            ),
        ],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static STRIKE_AND_SHOT_SPEC: MoveSpec = MoveSpec {
        label: "TestStrikeAndShot",
        startup: 4,
        active: 4,
        recovery: 8,
        energy_cost: 200,
        actions: &[
            at(
                5,
                Action::Strike(
                    Area {
                        forward: 0.9,
                        height: 1.0,
                        radius: 0.55,
                    },
                    &COMBO_STRIKE_IMPACT,
                ),
            ),
            at(5, Action::Shoot(&SHARED_PROJECTILE)),
        ],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static SHARED_SHOT_A_SPEC: MoveSpec = MoveSpec {
        label: "TestSharedShotA",
        startup: 4,
        active: 2,
        recovery: 8,
        energy_cost: 150,
        actions: &[at(5, Action::Shoot(&SHARED_PROJECTILE))],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static SHARED_SHOT_B_SPEC: MoveSpec = MoveSpec {
        label: "TestSharedShotB",
        startup: 5,
        active: 2,
        recovery: 8,
        energy_cost: 150,
        actions: &[at(6, Action::Shoot(&SHARED_PROJECTILE))],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static TRIGGER_A_SPEC: MoveSpec = MoveSpec {
        label: "TestTriggerA",
        startup: 4,
        active: 3,
        recovery: 5,
        energy_cost: 150,
        actions: &[
            at(
                5,
                Action::Trigger(Consequence::Apply(Target::Caster, &SELF_BUFF)),
            ),
            at(
                5,
                Action::Trigger(Consequence::Apply(Target::Rival, &RIVAL_DEBUFF)),
            ),
            at(5, Action::Trigger(Consequence::Energy(Target::Caster, 200))),
            at(5, Action::Trigger(Consequence::Energy(Target::Rival, -150))),
        ],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static TRIGGER_B_SPEC: MoveSpec = MoveSpec {
        label: "TestTriggerB",
        startup: 4,
        active: 3,
        recovery: 5,
        energy_cost: 150,
        actions: &[
            at(
                5,
                Action::Trigger(Consequence::Apply(Target::Caster, &OTHER_BUFF)),
            ),
            at(
                5,
                Action::Trigger(Consequence::Apply(Target::Rival, &OTHER_DEBUFF)),
            ),
            at(5, Action::Trigger(Consequence::Energy(Target::Caster, 150))),
            at(5, Action::Trigger(Consequence::Energy(Target::Rival, -200))),
            at(
                5,
                Action::Trigger(Consequence::Plant {
                    after: 10,
                    impact: &TRIGGER_PLANT_IMPACT,
                }),
            ),
        ],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static SELF_BUFF_SPEC: MoveSpec = MoveSpec {
        label: "TestSelfBuff",
        startup: 4,
        active: 2,
        recovery: 6,
        energy_cost: 150,
        actions: &[at(
            5,
            Action::Trigger(Consequence::Apply(Target::Caster, &SELF_BUFF)),
        )],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static SELF_DEBUFF_SPEC: MoveSpec = MoveSpec {
        label: "TestSelfDebuff",
        startup: 4,
        active: 2,
        recovery: 6,
        energy_cost: 150,
        actions: &[at(
            5,
            Action::Trigger(Consequence::Apply(Target::Caster, &SELF_HARM)),
        )],
        ..MoveSpec::DEFAULT
    };

    pub(crate) static TRADEOFF_BUFF_SPEC: MoveSpec = MoveSpec {
        label: "TestTradeoffBuff",
        startup: 4,
        active: 2,
        recovery: 6,
        energy_cost: 150,
        actions: &[
            at(
                5,
                Action::Trigger(Consequence::Apply(Target::Caster, &SELF_BUFF)),
            ),
            at(
                5,
                Action::Trigger(Consequence::Apply(Target::Caster, &SELF_HARM)),
            ),
        ],
        ..MoveSpec::DEFAULT
    };
}
