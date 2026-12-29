//! End-to-end proof that adding a fighter, a hybrid technique, a timed effect, and a ritual
//! requires only data—no engine or AI code changes.

use glam::{Vec2, Vec3};

use crate::ai::options::{AiOption, OptionContext, list_options};
use crate::ai::perception::Observation;
use crate::ai::scoring::{ScoreSituation, score};
use crate::arena::ArenaSimulation;
use crate::casting::BoostKeys;
use crate::combat::{ActionState, CombatEvent, HitstunKind};
use crate::config::FighterPhysicsConfig;
use crate::effects::{EffectSpec, Modifier, ModifierTotals};
use crate::fighters::{AiProfile, FighterSpec, FighterStats, Movement, PowerTier};
use crate::impact::{Consequence, Impact, Reaction, Target};
use crate::input::{DualInputFrame, FighterSlot};
use crate::input_buffer::ButtonMask;
use crate::moves::{
    Action, Area, MoveId, MoveSpec, at, on, validate_move_spec, validate_technique_routes,
};
use crate::projectiles::{ProjectileShape, ProjectileSpec};
use crate::rituals::{Price, RitualSpec, validate_ritual};

// Fighter card

const SPEC: FighterSpec = FighterSpec {
    label: "Example Striker",
    stats: FighterStats {
        power: PowerTier::Standard,
        ..FighterStats::DEFAULT
    },
    movement: Movement {
        dash_percent: 105,
        ..Movement::DEFAULT
    },
    techniques: &[on(ButtonMask::HEAVY, MoveId::TestComposition)],
    ai: AiProfile {
        preferred_distance: 2.5,
        aggression: 75,
        technique: 65,
        ..AiProfile::DEFAULT
    },
    ..FighterSpec::DEFAULT
};

// Timed effect (shared by the technique and the ritual)

static SLOWED: EffectSpec = EffectSpec {
    label: "Lento",
    duration_ticks: 180,
    modifiers: &[Modifier::Speed(-25)],
};

// Technique (wired via the test-only MoveId::TestComposition hook)

pub(crate) static TECHNIQUE: MoveSpec = MoveSpec {
    label: "PulseSlash",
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
                &STRIKE_IMPACT,
            ),
        ),
        at(5, Action::Shoot(&SHOT_PROJECTILE)),
    ],
    ..MoveSpec::DEFAULT
};

// Pieces

const STRIKE_IMPACT: Impact = Impact {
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

static SHOT_PROJECTILE: ProjectileSpec = ProjectileSpec {
    shape: ProjectileShape::Orb,
    speed: 20.0,
    homing_deg_per_tick: 0.0,
    radius: 0.50,
    lifetime_ticks: 45,
    on_hit: &SHOT_IMPACT,
};

const SHOT_IMPACT: Impact = Impact {
    damage: 55,
    hitstop: 4,
    blockstun: 10,
    reaction: Reaction::Stun {
        kind: HitstunKind::Light,
        ticks: 14,
        push: 2.0,
        lift: 0.0,
    },
    then: &[Consequence::Apply(Target::Rival, &SLOWED)],
    ..Impact::DEFAULT
};

// Ritual reusing the same effect

static SLOW_RITUAL: RitualSpec = RitualSpec {
    label: "Paso pesado",
    keys: &[BoostKeys::NEAR_A, BoostKeys::FAR_A],
    uses_per_round: 1,
    price: Price::HealthPercent {
        percent: 15,
        minimum: 80,
    },
    effects: &[Consequence::Apply(Target::Rival, &SLOWED)],
};

#[test]
fn data_only_fighter_technique_and_ritual_work_end_to_end() {
    assert_eq!(validate_move_spec(&TECHNIQUE), Ok(()));
    assert_eq!(
        validate_technique_routes(SPEC.techniques, SPEC.stats.max_energy),
        Ok(())
    );
    assert_eq!(validate_ritual(&SLOW_RITUAL), Ok(()));

    // 1. Play the hybrid technique at close range: both strike and shot connect and apply SLOWED.
    let mut sim = ArenaSimulation::default_duel();
    sim.fighter_mut(FighterSlot::P1).position = Vec3::new(0.0, 0.0, 0.6);
    sim.fighter_mut(FighterSlot::P2).position = Vec3::new(0.0, 0.0, -0.6);
    sim.fighter_mut(FighterSlot::P1).facing = Vec2::new(0.0, -1.0);
    sim.fighter_mut(FighterSlot::P2).facing = Vec2::new(0.0, 1.0);
    let start_hp = sim.p2().hp;

    sim.fighter_mut(FighterSlot::P1).action = ActionState::attack(MoveId::TestComposition);
    let mut hits = Vec::new();
    let mut applied_duration = None;
    for _ in 0..40 {
        let events = sim.step(DualInputFrame::NEUTRAL);
        for ev in events.iter() {
            if let CombatEvent::HitLanded {
                attacker: FighterSlot::P1,
                move_id,
                damage,
                ..
            } = ev
            {
                hits.push((move_id, damage));
            }
        }
        if applied_duration.is_none() {
            applied_duration = sim.p2().effect_ticks_left(&SLOWED);
        }
    }
    assert_eq!(
        hits,
        vec![
            (MoveId::TestComposition, STRIKE_IMPACT.damage),
            (MoveId::TestComposition, SHOT_IMPACT.damage),
        ]
    );
    assert_eq!(
        sim.p2().hp,
        start_hp - (STRIKE_IMPACT.damage + SHOT_IMPACT.damage)
    );
    assert_eq!(applied_duration, Some(SLOWED.duration_ticks));
    assert!(sim.p2().effect_ticks_left(&SLOWED).is_some());

    // 2. AI lists the technique as usable and evaluates its summed close-range damage.
    let physics = FighterPhysicsConfig::default_duel();
    let options = list_options(
        &SPEC,
        SPEC.stats.max_energy,
        ModifierTotals::new(),
        &physics,
        OptionContext::GroundedFree,
    );
    let Some(opt) = options
        .iter()
        .find(|opt| opt.move_id == MoveId::TestComposition)
    else {
        unreachable!("AI must list SPEC's technique");
    };
    assert!(opt.affordable);
    assert_eq!(opt.strike_damage, STRIKE_IMPACT.damage);
    assert_eq!(opt.shot_damage, SHOT_IMPACT.damage);
    let summed_damage = STRIKE_IMPACT.damage + SHOT_IMPACT.damage;
    assert_eq!(opt.strike_damage + opt.shot_damage, summed_damage);
    assert!(opt.utility > 0);

    let close_situation = ScoreSituation {
        seen: Observation::unaware(Vec3::new(0.0, 0.0, 1.2)),
        distance: 1.2,
        in_combo: false,
        blocked_in_a_row: 0,
    };
    let hybrid_score = score(opt, close_situation, SPEC.ai);
    let summed_strike_only = AiOption {
        strike_damage: summed_damage,
        shot_damage: 0,
        shot_range: 0.0,
        ..opt
    };
    assert!(hybrid_score > 0);
    assert_eq!(
        hybrid_score,
        score(summed_strike_only, close_situation, SPEC.ai)
    );

    // 3. The ritual charges its price and applies the exact same effect to the rival.
    let mut ritual_sim = ArenaSimulation::default_duel();
    assert!(ritual_sim.perform_ritual(FighterSlot::P1, &SLOW_RITUAL));
    assert_eq!(ritual_sim.p1().hp, 850);
    assert_eq!(
        ritual_sim.p2().effect_ticks_left(&SLOWED),
        Some(SLOWED.duration_ticks)
    );

    // 4. A lethal ritual price still applies the effect and knocks the caster out on the next tick.
    let mut lethal_sim = ArenaSimulation::default_duel();
    lethal_sim.fighter_mut(FighterSlot::P1).hp = 50;
    assert!(lethal_sim.perform_ritual(FighterSlot::P1, &SLOW_RITUAL));
    assert_eq!(lethal_sim.p1().hp, 0);
    assert!(lethal_sim.p1().is_knocked_out());
    assert_eq!(
        lethal_sim.p2().effect_ticks_left(&SLOWED),
        Some(SLOWED.duration_ticks)
    );
    let _ = lethal_sim.step(DualInputFrame::NEUTRAL);
    assert_eq!(lethal_sim.p1().action, ActionState::KnockedOut);
}
