use crate::DT_SECONDS;
use crate::combat::AttackContact;
use crate::fighters::AiProfile;

use super::AiLevel;
use super::options::{AiOption, MAX_OPTIONS, OptionInput, OptionList};
use super::perception::Observation;
use super::rng::XorShift32;

/// Closing rate (m/s) used to turn a neutral projectile's windup into required safe room.
const PROJECTILE_ROOM_RATE: f32 = 8.2;
/// Minimum separation (m) required to use a trigger-only move while the rival is attacking.
const TRIGGER_SAFE_ATTACK_DISTANCE: f32 = 4.5;
const BASE_STUN_VANISH_PERCENT: u32 = 15;

/// Situation snapshot used to score one candidate move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScoreSituation {
    pub seen: Observation,
    pub distance: f32,
    pub in_combo: bool,
    pub blocked_in_a_row: u8,
}

/// How an option is judged at the current distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptionMode {
    Movement,
    TriggerOnly,
    Strike { damage: u16 },
    Shot { damage: u16 },
}

fn option_mode(option: AiOption, situation: ScoreSituation) -> OptionMode {
    if option.is_movement() {
        return OptionMode::Movement;
    }
    if option.is_trigger_only() {
        return OptionMode::TriggerOnly;
    }
    if option.has_strike() && option.has_shot() {
        if situation.distance <= option.strike_reach {
            OptionMode::Strike {
                damage: option.strike_damage.saturating_add(option.shot_damage),
            }
        } else {
            OptionMode::Shot {
                damage: option.shot_damage,
            }
        }
    } else if option.has_strike() {
        OptionMode::Strike {
            damage: option.strike_damage,
        }
    } else {
        OptionMode::Shot {
            damage: option.shot_damage,
        }
    }
}

/// Current plan while the fighter is free to act.
#[derive(Debug, Clone, Copy, PartialEq)]
enum AiIntent {
    Attack,
    Approach { dash: bool },
    Retreat { step: bool },
    Wait { strafe: f32 },
    Guard,
}

/// Decisions taken once per move, when it starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct MovePlan {
    /// Move tick on which to press attack again for a Perfect Hit.
    pub perfect_tick: Option<u16>,
    /// Whether a cancel is still to be pressed. Mistakes drop the combo from the start.
    pub follow_up_pending: bool,
    pub contact_counted: bool,
}

/// Persistent decision state across ticks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PlanState {
    threatened: bool,
    intent: AiIntent,
    intent_ticks: u16,
    pub move_plan: Option<MovePlan>,
    stun_played: bool,
    blocked_in_a_row: u8,
}

impl PlanState {
    #[must_use]
    pub(super) const fn new() -> Self {
        Self {
            threatened: false,
            intent: AiIntent::Wait { strafe: 0.0 },
            intent_ticks: 0,
            move_plan: None,
            stun_played: false,
            blocked_in_a_row: 0,
        }
    }

    pub(super) const fn advance_intent_timer(&mut self) {
        self.intent_ticks = self.intent_ticks.saturating_sub(1);
    }

    pub(super) const fn sync_stun(&mut self, stunned: bool) {
        self.stun_played &= stunned;
    }

    #[must_use]
    pub(super) const fn blocked_in_a_row(&self) -> u8 {
        self.blocked_in_a_row
    }
}

/// Concrete choice passed from scoring to execution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ActionOrder {
    Neutral,
    Guard,
    DashForward,
    Backstep,
    Walk {
        forward: f32,
        strafe: f32,
    },
    Press(OptionInput),
    Charge {
        input: OptionInput,
        aim_perfect: bool,
    },
    Vanish,
    HoldGuard(bool),
}

/// Inputs describing the fighter's situation when free to act on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FreeSituation {
    pub seen: Observation,
    pub distance: f32,
    pub profile: AiProfile,
    pub is_guarding: bool,
    pub dash_ready: bool,
}

/// Scores one move option for the current situation and personality. `0` means "never now".
/// Each named consideration returns an integer weight centered around `100` (`1.0x`), combined
/// in one place so every influence is visible and testable on its own.
#[must_use]
pub(crate) fn score(option: AiOption, situation: ScoreSituation, profile: AiProfile) -> u32 {
    let affordable = affordable_weight(option);
    let mode = option_mode(option, situation);
    let reach = reach_weight(option, mode, situation);
    if affordable == 0 || reach == 0 {
        return 0;
    }
    let guard = guard_weight(option, mode, situation);
    let punish = punish_weight(option, mode, situation, profile);
    let continuation = continuation_weight(option, situation);
    let personality = personality_weight(option, profile);

    let product = u64::from(affordable)
        * u64::from(reach)
        * u64::from(guard)
        * u64::from(punish)
        * u64::from(continuation)
        * u64::from(personality);
    if product == 0 {
        return 0;
    }
    let scaled = product / 10_000_000_000;
    scaled.max(1).min(u64::from(u32::MAX)) as u32
}

const fn affordable_weight(option: AiOption) -> u32 {
    if option.affordable { 100 } else { 0 }
}

fn reach_weight(option: AiOption, mode: OptionMode, situation: ScoreSituation) -> u32 {
    match mode {
        OptionMode::Movement => {
            if situation.in_combo || situation.distance <= option.movement_reach {
                100
            } else {
                0
            }
        }
        OptionMode::TriggerOnly => {
            if option.utility == 0
                || (situation.seen.opponent_attacking
                    && situation.distance <= TRIGGER_SAFE_ATTACK_DISTANCE)
            {
                0
            } else {
                100
            }
        }
        OptionMode::Shot { .. } => {
            if situation.distance > option.shot_range {
                return 0;
            }
            if situation.in_combo {
                return 100;
            }
            let mut min_room = f32::from(option.windup_ticks) * DT_SECONDS * PROJECTILE_ROOM_RATE;
            if situation.seen.opponent_vulnerable() {
                min_room *= 0.55;
            }
            if situation.distance < min_room {
                return 0;
            }
            if situation.distance >= min_room + 1.5 {
                125
            } else {
                100
            }
        }
        OptionMode::Strike { .. } => {
            if situation.distance <= option.strike_reach {
                100
            } else if situation.in_combo {
                // Cancel routes only open after contact or pursuit; delayed perception can slightly
                // overstate separation when the target was moving into the strike.
                70
            } else {
                0
            }
        }
    }
}

const fn guard_weight(option: AiOption, mode: OptionMode, situation: ScoreSituation) -> u32 {
    if matches!(mode, OptionMode::TriggerOnly) {
        return 100;
    }
    let blocks = if situation.blocked_in_a_row > 5 {
        5
    } else {
        situation.blocked_in_a_row as u32
    };
    if blocks == 0 {
        if situation.seen.opponent_guarding && option.breaks_guard {
            return 140;
        }
        return 100;
    }
    if option.breaks_guard {
        100 + blocks * 180
    } else if blocks >= 2 {
        100 / blocks
    } else {
        85
    }
}

const fn punish_weight(
    option: AiOption,
    mode: OptionMode,
    situation: ScoreSituation,
    profile: AiProfile,
) -> u32 {
    let utility = option.utility as u32;
    if matches!(mode, OptionMode::TriggerOnly) {
        if utility == 0 {
            return 0;
        }
        return if situation.in_combo {
            40 + utility / 2
        } else if situation.seen.opponent_vulnerable() {
            100 + utility
        } else {
            60 + utility
        };
    }

    let damage = match mode {
        OptionMode::Strike { damage } | OptionMode::Shot { damage } => damage as u32,
        OptionMode::Movement | OptionMode::TriggerOnly => 0,
    };
    let value = damage + utility;
    let is_shot = matches!(mode, OptionMode::Shot { .. });
    let risk = profile.risk as u32;

    if situation.in_combo {
        let speed_base = 280_u32.saturating_sub(option.startup_ticks as u32 * 28);
        let speed_base = if speed_base < 25 { 25 } else { speed_base };
        let risk_shift = if option.startup_ticks >= 8 {
            85 + risk * 30 / 100
        } else {
            100
        };
        return (speed_base + value / 4) * risk_shift / 100;
    }

    if situation.seen.opponent_vulnerable() {
        let mut weight = 100 + value;
        if situation.seen.opponent_down && !is_shot && option.windup_ticks <= 7 {
            weight /= 2;
        }
        return weight;
    }

    // Neutral against an active opponent who can interrupt slow moves.
    // Super armor only protects attack startup, not a neutral cast windup.
    let armored_now = option.has_super_armor && option.windup_ticks == option.startup_ticks;
    let mut weight = if is_shot {
        100 + value / 3
    } else {
        let speed_base = 270_u32.saturating_sub(option.windup_ticks as u32 * 24);
        let speed_base = if speed_base < 15 { 15 } else { speed_base };
        let base = if armored_now {
            speed_base + 60
        } else {
            speed_base
        };
        base + utility / 3
    };

    if situation.seen.opponent_attacking && !armored_now && !is_shot {
        let interrupt_scale = if option.windup_ticks >= 8 { 60 } else { 85 };
        weight = weight * interrupt_scale / 100;
    }

    let risk_scale = if option.windup_ticks >= 8 || option.chargeable {
        50 + risk * 90 / 100
    } else {
        130 - risk * 30 / 100
    };
    weight * risk_scale / 100
}

const fn continuation_weight(option: AiOption, situation: ScoreSituation) -> u32 {
    if situation.in_combo {
        if option.continues_combo {
            320
        } else if option.is_technique() {
            135
        } else {
            85
        }
    } else if option.continues_combo {
        210
    } else {
        60
    }
}

const fn personality_weight(option: AiOption, profile: AiProfile) -> u32 {
    if option.is_technique() {
        10 + profile.technique as u32 * 3
    } else {
        50 + profile.aggression as u32
    }
}

/// Picks one option with probability proportional to `score(opt, situation, profile)`.
/// This is the single place that chooses any move or technique.
#[must_use]
pub(super) fn pick_option(
    options: &OptionList,
    situation: ScoreSituation,
    profile: AiProfile,
    rng: &mut XorShift32,
) -> Option<AiOption> {
    let mut weights = [0_u32; MAX_OPTIONS];
    let mut len = 0;
    for opt in options.iter() {
        weights[len] = score(opt, situation, profile);
        len += 1;
    }
    let chosen = weighted_index(&weights[..len], rng)?;
    options.iter().nth(chosen)
}

fn weighted_index(weights: &[u32], rng: &mut XorShift32) -> Option<usize> {
    let mut total: u64 = 0;
    for &w in weights {
        total += u64::from(w);
    }
    if total == 0 {
        return None;
    }
    let roll = u64::from(rng.next()) % total;
    let mut acc: u64 = 0;
    for (idx, &w) in weights.iter().enumerate() {
        acc += u64::from(w);
        if roll < acc {
            return Some(idx);
        }
    }
    None
}

/// Decides once per threat whether to guard it, then holds guard until it passes.
pub(super) fn watch_for_threats(
    plan: &mut PlanState,
    seen: &Observation,
    distance: f32,
    threat_distance: f32,
    level: AiLevel,
    rng: &mut XorShift32,
) {
    let threat =
        seen.incoming_projectile || (seen.opponent_attacking && distance <= threat_distance);
    if threat && !plan.threatened && !makes_mistake(level, rng) {
        plan.intent = AiIntent::Guard;
        plan.intent_ticks = rng.range(14, 26);
    } else if threat && plan.intent == AiIntent::Guard && plan.intent_ticks > 0 {
        plan.intent_ticks = plan.intent_ticks.max(8);
    }
    plan.threatened = threat;
}

/// Resolves the next grounded free-state order from the active intent and available options.
pub(super) fn decide_free_action(
    plan: &mut PlanState,
    situation: FreeSituation,
    options: &OptionList,
    level: AiLevel,
    rng: &mut XorShift32,
) -> ActionOrder {
    let max_melee = options.max_melee_reach();
    let score_sit = ScoreSituation {
        seen: situation.seen,
        distance: situation.distance,
        in_combo: false,
        blocked_in_a_row: plan.blocked_in_a_row,
    };

    let close_goal = if max_melee > 0.0 {
        situation.profile.preferred_distance.min(max_melee * 0.65)
    } else {
        situation.profile.preferred_distance
    };
    if matches!(plan.intent, AiIntent::Approach { dash: false }) && situation.distance <= close_goal
    {
        plan.intent_ticks = 0;
    }
    if matches!(plan.intent, AiIntent::Retreat { step: false })
        && situation.distance >= situation.profile.preferred_distance
    {
        plan.intent_ticks = 0;
    }

    if plan.intent_ticks == 0 {
        (plan.intent, plan.intent_ticks) =
            choose_neutral_intent(situation, score_sit, options, max_melee, level, rng);
    }
    if plan.intent != AiIntent::Guard && situation.is_guarding {
        // Guard has to be released for a tick before anything else can start.
        return ActionOrder::Neutral;
    }
    match plan.intent {
        AiIntent::Guard => ActionOrder::Guard,
        AiIntent::Approach { dash: true }
            if situation.distance > max_melee && situation.dash_ready =>
        {
            plan.intent_ticks = 0;
            ActionOrder::DashForward
        }
        AiIntent::Approach { .. } => ActionOrder::Walk {
            forward: 1.0,
            strafe: 0.0,
        },
        AiIntent::Attack => {
            plan.intent_ticks = 0;
            match pick_option(options, score_sit, situation.profile, rng) {
                Some(opt) => order_for_option(opt, score_sit, situation.profile, level, rng),
                None => ActionOrder::Neutral,
            }
        }
        AiIntent::Retreat { step: true } if situation.dash_ready => {
            plan.intent_ticks = 0;
            ActionOrder::Backstep
        }
        AiIntent::Retreat { .. } => ActionOrder::Walk {
            forward: -1.0,
            strafe: 0.0,
        },
        AiIntent::Wait { strafe } => ActionOrder::Walk {
            forward: 0.0,
            strafe,
        },
    }
}

fn choose_neutral_intent(
    situation: FreeSituation,
    score_sit: ScoreSituation,
    options: &OptionList,
    max_melee: f32,
    level: AiLevel,
    rng: &mut XorShift32,
) -> (AiIntent, u16) {
    let strafe = if rng.percent(50) { 1.0 } else { -1.0 };
    if makes_mistake(level, rng) {
        return (AiIntent::Wait { strafe }, rng.range(12, 30));
    }

    let profile = situation.profile;
    let mut best_melee: u32 = 0;
    let mut best_ranged: u32 = 0;
    let mut best_utility: u32 = 0;
    for opt in options.iter() {
        let s = score(opt, score_sit, profile);
        match option_mode(opt, score_sit) {
            OptionMode::Shot { .. } => best_ranged = best_ranged.max(s),
            OptionMode::TriggerOnly => best_utility = best_utility.max(s),
            OptionMode::Strike { .. } | OptionMode::Movement => best_melee = best_melee.max(s),
        }
    }
    let best_attack = best_melee.max(best_ranged).max(best_utility);
    let has_ranged = best_ranged > 0;
    let distance = situation.distance;
    let agg = u32::from(profile.aggression);
    let risk = u32::from(profile.risk);
    let retreat_pref = u32::from(profile.retreat);

    // Without a usable ranged option, a spacing fighter closes to melee reach to build energy.
    let target_dist = if has_ranged {
        profile.preferred_distance
    } else if max_melee > 0.0 {
        profile.preferred_distance.min(max_melee * 0.65)
    } else {
        profile.preferred_distance
    };

    // 0: Attack, 1: Approach, 2: DashIn, 3: WalkBack, 4: Backstep, 5: Wait, 6: Guard
    let attack_w = if best_attack == 0 {
        0
    } else {
        let mut w = best_attack.min(340);
        // Outside preferred close distance with no ranged option, prefer stepping closer first
        // rather than throwing slow max-range swings on every tick.
        if !has_ranged
            && best_utility == 0
            && distance > profile.preferred_distance
            && !situation.seen.opponent_vulnerable()
        {
            w /= 3;
        }
        if situation.seen.opponent_vulnerable() {
            w = w * 140 / 100;
        }
        w
    };

    let approach_w = if distance > target_dist {
        let mut w = 50 + agg * 2;
        if distance > max_melee && !has_ranged {
            w += 80;
        }
        if situation.seen.opponent_vulnerable() && best_attack == 0 {
            w += 60;
        }
        w
    } else {
        0
    };

    let interrupt_distance = max_melee * 1.8;
    let walks_into_projectile = situation.seen.incoming_projectile
        || (situation.seen.opponent_casting && distance > interrupt_distance);
    let dash_w = if situation.dash_ready
        && distance > max_melee
        && distance > target_dist
        && !walks_into_projectile
    {
        let mut w = 30 + agg * 2 + risk / 2;
        if situation.seen.opponent_casting && distance <= interrupt_distance {
            w += 100;
        }
        w
    } else {
        0
    };

    let wants_space = retreat_pref > 0 && distance < profile.preferred_distance;
    let walk_back_w = if wants_space {
        let mut w = retreat_pref * 2;
        if distance < max_melee * 0.65 && !situation.seen.opponent_down {
            w /= 3;
        }
        if situation.seen.opponent_down {
            w += retreat_pref;
        }
        w
    } else {
        0
    };

    let backstep_safe = situation.dash_ready
        && !situation.seen.opponent_attacking
        && !situation.seen.incoming_projectile;
    let backstep_w = if wants_space && backstep_safe && distance >= max_melee * 0.75 {
        retreat_pref * (20 + risk) / 100
    } else {
        0
    };

    let wait_w = if situation.seen.opponent_down && distance <= max_melee {
        45 + (100 - agg) / 2
    } else {
        10 + (100 - agg) / 3
    };

    let guard_w = if distance <= max_melee && !situation.seen.opponent_vulnerable() {
        (100 - agg) / 4
    } else {
        0
    };

    let weights = [
        attack_w,
        approach_w,
        dash_w,
        walk_back_w,
        backstep_w,
        wait_w,
        guard_w,
    ];
    match weighted_index(&weights, rng) {
        Some(0) => (AiIntent::Attack, 1),
        Some(1) => (AiIntent::Approach { dash: false }, rng.range(10, 18)),
        Some(2) => (AiIntent::Approach { dash: true }, rng.range(10, 18)),
        Some(3) => (AiIntent::Retreat { step: false }, rng.range(12, 20)),
        Some(4) => (AiIntent::Retreat { step: true }, 1),
        Some(6) => (AiIntent::Guard, rng.range(10, 18)),
        _ => (AiIntent::Wait { strafe }, rng.range(8, 16)),
    }
}

fn order_for_option(
    option: AiOption,
    situation: ScoreSituation,
    profile: AiProfile,
    level: AiLevel,
    rng: &mut XorShift32,
) -> ActionOrder {
    if option.chargeable {
        let want_charge = situation.blocked_in_a_row > 0
            || situation.seen.opponent_guarding
            || (!situation.in_combo
                && (situation.seen.opponent_down || rng.percent(25 + u32::from(profile.risk) / 2)));
        if want_charge {
            return ActionOrder::Charge {
                input: option.input,
                aim_perfect: rng.percent(level.perfect_attempt_percent()),
            };
        }
    }
    ActionOrder::Press(option.input)
}

/// Decides whether to attempt a timed Perfect Hit on a newly started move.
pub(super) const fn wants_perfect_hit(
    can_perfect: bool,
    level: AiLevel,
    rng: &mut XorShift32,
) -> bool {
    can_perfect && rng.percent(level.perfect_attempt_percent())
}

/// Completes the per-move plan after any Perfect Hit timing has been scheduled.
pub(super) const fn plan_follow_up(
    perfect_tick: Option<u16>,
    level: AiLevel,
    rng: &mut XorShift32,
) -> MovePlan {
    MovePlan {
        perfect_tick,
        follow_up_pending: !makes_mistake(level, rng),
        contact_counted: false,
    }
}

/// Updates consecutive-block tracking once per attacking move when contact occurs.
pub(super) fn record_contact(plan: &mut PlanState, contact: AttackContact) {
    if let Some(move_plan) = &mut plan.move_plan
        && contact != AttackContact::Whiffed
        && !move_plan.contact_counted
    {
        move_plan.contact_counted = true;
        plan.blocked_in_a_row = match contact {
            AttackContact::Blocked => plan.blocked_in_a_row.saturating_add(1),
            AttackContact::HitConfirmed | AttackContact::Whiffed => 0,
        };
    }
}

/// Picks a follow-up from the currently open cancel options using the single weighted pick.
pub(super) fn choose_follow_up(
    options: &OptionList,
    situation: ScoreSituation,
    profile: AiProfile,
    level: AiLevel,
    rng: &mut XorShift32,
) -> Option<ActionOrder> {
    let chosen = pick_option(options, situation, profile, rng)?;
    Some(order_for_option(chosen, situation, profile, level, rng))
}

/// Non-strike techniques want distance while casting; melee techniques stay on top of the rival.
#[must_use]
pub(super) const fn cast_walk_forward(keep_distance: bool) -> f32 {
    if keep_distance { -1.0 } else { 1.0 }
}

/// Considers one Vanish per stun; otherwise keeps guarding through blockstun.
pub(super) fn decide_stun_action(
    plan: &mut PlanState,
    is_guarding: bool,
    can_vanish: bool,
    profile: AiProfile,
    level: AiLevel,
    rng: &mut XorShift32,
) -> ActionOrder {
    let keep_guarding = ActionOrder::HoldGuard(is_guarding);
    if plan.stun_played {
        return keep_guarding;
    }
    plan.stun_played = true;
    let vanish_chance = BASE_STUN_VANISH_PERCENT + u32::from(profile.retreat) / 3;
    if !can_vanish || makes_mistake(level, rng) || !rng.percent(vanish_chance) {
        return keep_guarding;
    }
    ActionOrder::Vanish
}

const fn makes_mistake(level: AiLevel, rng: &mut XorShift32) -> bool {
    rng.percent(level.mistake_percent())
}
