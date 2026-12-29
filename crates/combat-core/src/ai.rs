use glam::{Vec2, Vec3};

use crate::archetype::{
    FighterArchetype, TechniqueSlot, VANISH_ENERGY_COST, effective_energy_cost, fighter_spec,
};
use crate::arena::ArenaSimulation;
use crate::casting::{BoostKeys, CastPower};
use crate::combat::{ActionState, AttackContact};
use crate::input::{FighterSlot, LockOnMoveInput, PlayerInputFrame};
use crate::input_buffer::{ButtonMask, RelDir};
use crate::locomotion::{FighterState, LocomotionState};
use crate::match_flow::{MatchPhase, MatchSimulation};
use crate::moves::{
    CancelRoute, CancelTarget, CancelTrigger, HEAVY_FULL_CHARGE_TICKS, MoveId, move_spec,
};

/// Ticks of remembered observations; must exceed the slowest reaction.
const HISTORY_LEN: usize = 32;
/// Distance at which an opening strike reaches, counting its step-in.
const ATTACK_RANGE: f32 = 2.0;
const THREAT_DISTANCE: f32 = 3.0;
const DASH_DISTANCE: f32 = 4.0;
/// Within this distance a dash reaches a caster before the technique comes out.
const INTERRUPT_DISTANCE: f32 = 6.0;
/// Closest distance at which casting a projectile is worth its wind-up.
const PROJECTILE_MIN_DISTANCE: f32 = 4.0;
/// Blocked hits in a row that make the AI switch to a guard break.
const BLOCKS_BEFORE_GUARD_BREAK: u8 = 2;
const STUN_VANISH_PERCENT: u32 = 25;
const TECHNIQUE_CANCEL_PERCENT: u32 = 15;
const RUSH_CONTINUE_PERCENT: u32 = 75;
const DASH_IN_PERCENT: u32 = 60;

/// Difficulty changes only reactions and mistakes; health and damage stay the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiLevel {
    Easy,
    Normal,
    Hard,
}

impl AiLevel {
    /// Delay between something happening and the AI seeing it.
    #[must_use]
    pub const fn reaction_ticks(self) -> u16 {
        match self {
            Self::Easy => 24,
            Self::Normal => 16,
            Self::Hard => 10,
        }
    }

    /// Chance of botching each decision that needs execution or attention.
    #[must_use]
    pub const fn mistake_percent(self) -> u32 {
        match self {
            Self::Easy => 35,
            Self::Normal => 15,
            Self::Hard => 5,
        }
    }

    /// How often a hit is played for a Critical Flash at all.
    #[must_use]
    pub const fn flash_attempt_percent(self) -> u32 {
        match self {
            Self::Easy => 10,
            Self::Normal => 25,
            Self::Hard => 45,
        }
    }
}

/// What the AI knows about its opponent on one tick.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Observation {
    opponent_position: Vec3,
    opponent_attacking: bool,
    opponent_casting: bool,
    opponent_down: bool,
    incoming_projectile: bool,
}

impl Observation {
    fn capture(sim: &ArenaSimulation, slot: FighterSlot) -> Self {
        let own = sim.fighter(slot);
        let opponent = sim.fighter(slot.opponent());
        let opponent_attacking = match opponent.action {
            ActionState::Attacking { move_id, tick, .. } => {
                let spec = move_spec(move_id);
                spec.melee().is_some() && !spec.is_recovery(tick)
            }
            _ => false,
        };
        Self {
            opponent_position: opponent.position,
            opponent_attacking,
            opponent_casting: match opponent.action {
                ActionState::Casting { .. } => true,
                ActionState::Attacking { move_id, .. } => {
                    move_spec(move_id).spawns_projectile().is_some()
                }
                _ => false,
            },
            opponent_down: opponent.is_invulnerable(),
            incoming_projectile: sim.projectiles().iter().any(|projectile| {
                projectile.owner != slot
                    && projectile.velocity.dot(own.position - projectile.position) > 0.0
            }),
        }
    }

    /// Knows where the opponent stands but not what they are doing.
    const fn unaware(opponent_position: Vec3) -> Self {
        Self {
            opponent_position,
            opponent_attacking: false,
            opponent_casting: false,
            opponent_down: false,
            incoming_projectile: false,
        }
    }

    /// Distance from where the AI is now to where it last saw its opponent.
    fn distance_from(&self, position: Vec3) -> f32 {
        let delta = self.opponent_position - position;
        Vec2::new(delta.x, delta.z).length()
    }
}

/// Current plan while the fighter is free to act.
#[derive(Debug, Clone, Copy, PartialEq)]
enum AiIntent {
    Approach { dash: bool },
    Combo,
    Guard,
    Cast { slot: TechniqueSlot },
    Retreat,
    Wait { strafe: f32 },
}

/// Decisions taken once per move, when it starts.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MovePlan {
    move_id: MoveId,
    /// Move tick on which to press attack again for a Critical Flash.
    flash_tick: Option<u16>,
    technique_cancel: bool,
    /// Whether a cancel is still to be pressed. Mistakes drop the combo from the start.
    follow_up_pending: bool,
    contact_counted: bool,
}

/// Deterministic opponent: reads the simulation and returns the same inputs a human would send.
#[derive(Debug, Clone, PartialEq)]
pub struct AiBrain {
    level: AiLevel,
    rng: XorShift32,
    history: [Option<Observation>; HISTORY_LEN],
    cursor: usize,
    threatened: bool,
    intent: AiIntent,
    intent_ticks: u16,
    move_plan: Option<MovePlan>,
    charge_goal: u16,
    boost_stage_played: Option<CastPower>,
    stun_played: bool,
    blocked_in_a_row: u8,
    last: PlayerInputFrame,
}

impl AiBrain {
    #[must_use]
    pub const fn new(level: AiLevel, seed: u32) -> Self {
        Self {
            level,
            rng: XorShift32::new(seed),
            history: [None; HISTORY_LEN],
            cursor: 0,
            threatened: false,
            intent: AiIntent::Wait { strafe: 0.0 },
            intent_ticks: 0,
            move_plan: None,
            charge_goal: 0,
            boost_stage_played: None,
            stun_played: false,
            blocked_in_a_row: 0,
            last: PlayerInputFrame::NEUTRAL,
        }
    }

    /// Forgets the fight but keeps the random sequence going, so rounds do not repeat themselves.
    pub fn reset(&mut self) {
        let rng = self.rng;
        *self = Self::new(self.level, 0);
        self.rng = rng;
    }

    /// Plays only while the round is live and starts every round with a clean memory.
    pub fn decide_in_match(
        &mut self,
        game: &MatchSimulation,
        slot: FighterSlot,
    ) -> PlayerInputFrame {
        if matches!(game.phase(), MatchPhase::Fighting { .. }) {
            self.decide(game.arena(), slot)
        } else {
            self.reset();
            PlayerInputFrame::NEUTRAL
        }
    }

    /// Returns the inputs for the next simulation tick. Call it once per tick.
    pub fn decide(&mut self, sim: &ArenaSimulation, slot: FighterSlot) -> PlayerInputFrame {
        let own = sim.fighter(slot);
        let seen = self.perceive(sim, slot);
        let distance = seen.distance_from(own.position);
        self.watch_for_threats(&seen, distance);
        self.intent_ticks = self.intent_ticks.saturating_sub(1);

        if !matches!(own.action, ActionState::Attacking { .. }) {
            self.move_plan = None;
        }
        if !matches!(own.action, ActionState::Casting { .. }) {
            self.boost_stage_played = None;
        }
        let stunned = matches!(
            own.action,
            ActionState::Hitstun { .. }
                | ActionState::Guarding {
                    blockstun_ticks: 1..
                }
        );
        self.stun_played &= stunned;

        let input = match own.action {
            ActionState::Locomotion(LocomotionState::GroundedFree)
            | ActionState::Guarding { blockstun_ticks: 0 } => self.act_freely(own, &seen, distance),
            ActionState::Guarding { .. } | ActionState::Hitstun { .. } => self.act_stunned(own),
            ActionState::Casting {
                move_id, progress, ..
            } => self.act_casting(own, move_id, progress.power),
            ActionState::ChargingHeavy { charge_ticks, .. } => PlayerInputFrame {
                heavy_down: charge_ticks < self.charge_goal,
                ..PlayerInputFrame::NEUTRAL
            },
            ActionState::Attacking {
                move_id,
                tick,
                contact,
                ..
            } => self.act_attacking(own, move_id, tick, contact),
            ActionState::Locomotion(_)
            | ActionState::Vanish { .. }
            | ActionState::Knockdown { .. }
            | ActionState::KnockedOut => PlayerInputFrame::NEUTRAL,
        };
        self.last = input;
        input
    }

    /// Stores this tick and returns what the AI is only now becoming aware of.
    fn perceive(&mut self, sim: &ArenaSimulation, slot: FighterSlot) -> Observation {
        let now = Observation::capture(sim, slot);
        self.history[self.cursor] = Some(now);
        let delay = usize::from(self.level.reaction_ticks());
        let seen = self.history[(self.cursor + HISTORY_LEN - delay) % HISTORY_LEN];
        self.cursor = (self.cursor + 1) % HISTORY_LEN;
        seen.unwrap_or_else(|| Observation::unaware(now.opponent_position))
    }

    /// Decides once per threat whether to guard it, then holds guard until it passes.
    fn watch_for_threats(&mut self, seen: &Observation, distance: f32) {
        let threat =
            seen.incoming_projectile || (seen.opponent_attacking && distance < THREAT_DISTANCE);
        if threat && !self.threatened && !self.makes_mistake() {
            self.intent = AiIntent::Guard;
            self.intent_ticks = self.rng.range(14, 26);
        } else if threat && self.intent == AiIntent::Guard && self.intent_ticks > 0 {
            self.intent_ticks = self.intent_ticks.max(8);
        }
        self.threatened = threat;
    }

    fn act_freely(
        &mut self,
        own: &FighterState,
        seen: &Observation,
        distance: f32,
    ) -> PlayerInputFrame {
        if self.intent_ticks == 0 {
            (self.intent, self.intent_ticks) = self.choose_intent(own, seen, distance);
        }
        if self.intent != AiIntent::Guard && matches!(own.action, ActionState::Guarding { .. }) {
            // Guard has to be released for a tick before anything else can start.
            return PlayerInputFrame::NEUTRAL;
        }
        match self.intent {
            AiIntent::Guard => PlayerInputFrame {
                guard_down: true,
                guard_just_pressed: !self.last.guard_down,
                ..PlayerInputFrame::NEUTRAL
            },
            AiIntent::Approach { dash: true }
                if distance > DASH_DISTANCE && !self.last.dash_just_pressed =>
            {
                press(ButtonMask::DASH, RelDir::Neutral)
            }
            AiIntent::Approach { .. } | AiIntent::Combo if distance > ATTACK_RANGE => {
                walk(1.0, 0.0)
            }
            AiIntent::Approach { .. } | AiIntent::Combo => {
                self.intent_ticks = 0;
                self.open_attack(own.archetype)
            }
            AiIntent::Cast { slot } => {
                self.intent_ticks = 0;
                press_technique(slot)
            }
            AiIntent::Retreat => walk(-1.0, 0.0),
            AiIntent::Wait { strafe } => walk(0.0, strafe),
        }
    }

    fn choose_intent(
        &mut self,
        own: &FighterState,
        seen: &Observation,
        distance: f32,
    ) -> (AiIntent, u16) {
        let strafe = if self.rng.percent(50) { 1.0 } else { -1.0 };
        if self.makes_mistake() {
            return (AiIntent::Wait { strafe }, self.rng.range(12, 30));
        }
        if let Some(slot) = self.pick_technique(own, seen, distance)
            && self
                .rng
                .percent(fighter_spec(own.archetype).technique_bias_percent)
        {
            return (AiIntent::Cast { slot }, 1);
        }
        if distance > ATTACK_RANGE {
            // A dash cannot be guarded out of, so it is a bad idea with a projectile on its way,
            // unless it is close enough to interrupt the cast.
            let walks_into_projectile = seen.incoming_projectile
                || (seen.opponent_casting && distance > INTERRUPT_DISTANCE);
            let dash = !walks_into_projectile && self.rng.percent(DASH_IN_PERCENT);
            return (AiIntent::Approach { dash }, self.rng.range(12, 24));
        }
        if seen.opponent_down {
            return (AiIntent::Wait { strafe }, 6);
        }
        if self
            .rng
            .percent(fighter_spec(own.archetype).retreat_percent)
        {
            return (AiIntent::Retreat, self.rng.range(12, 24));
        }
        (AiIntent::Combo, 12)
    }

    /// Any affordable technique that makes sense from here, read from the move table.
    fn pick_technique(
        &mut self,
        own: &FighterState,
        seen: &Observation,
        distance: f32,
    ) -> Option<TechniqueSlot> {
        let usable = |slot: TechniqueSlot| {
            let (move_id, base_cost) = own.archetype.technique_move(slot);
            let spec = move_spec(move_id);
            let in_range = match spec.melee() {
                None => distance >= PROJECTILE_MIN_DISTANCE,
                Some(strike) => {
                    seen.opponent_down && distance <= strike.hitbox_forward + strike.hitbox_radius
                }
            };
            in_range && own.energy >= effective_energy_cost(base_cost, own.awakened_ticks > 0)
        };
        let (first, second) = if self.rng.percent(50) {
            (TechniqueSlot::Primary, TechniqueSlot::Secondary)
        } else {
            (TechniqueSlot::Secondary, TechniqueSlot::Primary)
        };
        [first, second].into_iter().find(|&slot| usable(slot))
    }

    fn open_attack(&mut self, archetype: FighterArchetype) -> PlayerInputFrame {
        if self.blocked_in_a_row >= BLOCKS_BEFORE_GUARD_BREAK {
            return self.start_charge(archetype);
        }
        match self.rng.range(0, 99) {
            0..80 => press(ButtonMask::LIGHT, RelDir::Neutral),
            80..90 => self.start_charge(archetype),
            90..95 => press(ButtonMask::HEAVY, RelDir::Toward),
            _ => press(ButtonMask::HEAVY, RelDir::Away),
        }
    }

    /// Holds Heavy until it breaks guards, or until the Critical Flash window when going for it.
    fn start_charge(&mut self, archetype: FighterArchetype) -> PlayerInputFrame {
        self.blocked_in_a_row = 0;
        self.charge_goal = if self.rng.percent(self.level.flash_attempt_percent()) {
            self.with_execution_error(fighter_spec(archetype).critical_flash_charge.start)
        } else {
            HEAVY_FULL_CHARGE_TICKS
        };
        press(ButtonMask::HEAVY, RelDir::Neutral)
    }

    fn act_attacking(
        &mut self,
        own: &FighterState,
        move_id: MoveId,
        tick: u16,
        contact: AttackContact,
    ) -> PlayerInputFrame {
        let mut plan = match self.move_plan {
            Some(plan) if plan.move_id == move_id => plan,
            _ => self.plan_move(move_id),
        };
        if contact != AttackContact::Whiffed && !plan.contact_counted {
            plan.contact_counted = true;
            self.blocked_in_a_row = match contact {
                AttackContact::Blocked => self.blocked_in_a_row.saturating_add(1),
                AttackContact::HitConfirmed | AttackContact::Whiffed => 0,
            };
        }

        let input = if contact == AttackContact::Whiffed && plan.flash_tick == Some(tick) {
            plan.flash_tick = None;
            press(ButtonMask::LIGHT, RelDir::Neutral)
        } else if plan.follow_up_pending
            && !self.last.light_just_pressed
            && let Some(follow_up) = self.pick_follow_up(own, &plan, tick, contact)
        {
            plan.follow_up_pending = false;
            follow_up
        } else {
            PlayerInputFrame::NEUTRAL
        };
        self.move_plan = Some(plan);
        input
    }

    fn plan_move(&mut self, move_id: MoveId) -> MovePlan {
        let goes_for_flash =
            move_id.can_critical_flash() && self.rng.percent(self.level.flash_attempt_percent());
        MovePlan {
            move_id,
            // The press is read one tick later, exactly on the first active tick.
            flash_tick: goes_for_flash
                .then(|| self.with_execution_error(move_spec(move_id).startup_ticks)),
            technique_cancel: self.rng.percent(TECHNIQUE_CANCEL_PERCENT),
            follow_up_pending: !self.makes_mistake(),
            contact_counted: false,
        }
    }

    /// Continues the string through any cancel route open right now, read from the move table.
    fn pick_follow_up(
        &mut self,
        own: &FighterState,
        plan: &MovePlan,
        tick: u16,
        contact: AttackContact,
    ) -> Option<PlayerInputFrame> {
        let routes = fighter_spec(own.archetype).cancel_routes(plan.move_id);
        let normal_open =
            |route: &&CancelRoute| route.is_open(tick, contact) && !route.target.is_technique();
        let count = routes.iter().filter(normal_open).count();
        if count == 0 {
            return None;
        }

        if self.blocked_in_a_row >= BLOCKS_BEFORE_GUARD_BREAK
            && routes
                .iter()
                .filter(normal_open)
                .any(|r| matches!(r.target, CancelTarget::ChargeableMove(_)))
        {
            return Some(self.start_charge(own.archetype));
        }
        if plan.technique_cancel {
            let tech_open = |route: &&CancelRoute| {
                route.is_open(tick, contact)
                    && match route.target {
                        CancelTarget::CastTechnique(slot)
                        | CancelTarget::InstantTechnique(slot) => {
                            let (_, base_cost) = own.archetype.technique_move(slot);
                            own.energy >= effective_energy_cost(base_cost, own.awakened_ticks > 0)
                        }
                        CancelTarget::Move(_) | CancelTarget::ChargeableMove(_) => false,
                    }
            };
            let tech_count = routes.iter().filter(tech_open).count();
            if tech_count > 0 {
                let index = usize::from(self.rng.next_u16()) % tech_count;
                let route = routes.iter().filter(tech_open).nth(index)?;
                return Some(press_trigger(route.trigger));
            }
        }

        let light = routes
            .iter()
            .filter(normal_open)
            .find(|r| r.trigger == CancelTrigger::AnyButton(ButtonMask::LIGHT));
        let route = match light {
            Some(route) if self.rng.percent(RUSH_CONTINUE_PERCENT) => route,
            _ => {
                let index = usize::from(self.rng.next_u16()) % count;
                routes.iter().filter(normal_open).nth(index)?
            }
        };
        self.charge_goal = 0;
        Some(press_trigger(route.trigger))
    }

    /// Own cast is felt, not seen, so there is no reaction delay: only the execution can fail.
    fn act_casting(
        &mut self,
        own: &FighterState,
        move_id: MoveId,
        power: CastPower,
    ) -> PlayerInputFrame {
        // Projectiles want distance; melee techniques have to stay on top of the opponent.
        let throws = move_spec(move_id).spawns_projectile().is_some();
        let mut input = walk(if throws { -1.0 } else { 1.0 }, 0.0);
        if let Some(key) = own.expected_boost()
            && self.boost_stage_played != Some(power)
        {
            self.boost_stage_played = Some(power);
            input.boost_just_pressed = if !self.makes_mistake() {
                key
            } else if self.rng.percent(50) {
                wrong_boost(key)
            } else {
                BoostKeys::NONE
            };
        }
        input
    }

    /// Considers one Vanish per stun; otherwise keeps guarding through blockstun.
    fn act_stunned(&mut self, own: &FighterState) -> PlayerInputFrame {
        let keep_guarding = PlayerInputFrame {
            guard_down: matches!(own.action, ActionState::Guarding { .. }),
            ..PlayerInputFrame::NEUTRAL
        };
        if self.stun_played {
            return keep_guarding;
        }
        self.stun_played = true;
        let cost = effective_energy_cost(VANISH_ENERGY_COST, own.awakened_ticks > 0);
        if own.energy < cost
            || own.vanish_cooldown_ticks > 0
            || self.makes_mistake()
            || !self.rng.percent(STUN_VANISH_PERCENT)
        {
            return keep_guarding;
        }
        PlayerInputFrame {
            guard_down: true,
            dash_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        }
    }

    const fn makes_mistake(&mut self) -> bool {
        self.rng.percent(self.level.mistake_percent())
    }

    /// Shifts a timed press by one to three ticks when the execution fails.
    const fn with_execution_error(&mut self, ticks: u16) -> u16 {
        if !self.makes_mistake() {
            return ticks;
        }
        let error = self.rng.range(1, 3);
        if self.rng.percent(50) {
            ticks.saturating_add(error)
        } else {
            ticks.saturating_sub(error)
        }
    }
}

fn walk(forward: f32, strafe: f32) -> PlayerInputFrame {
    PlayerInputFrame {
        movement: LockOnMoveInput { forward, strafe },
        ..PlayerInputFrame::NEUTRAL
    }
}

fn press(button: ButtonMask, dir: RelDir) -> PlayerInputFrame {
    let (forward, strafe) = match dir {
        RelDir::Neutral => (0.0, 0.0),
        RelDir::Toward => (1.0, 0.0),
        RelDir::Away => (-1.0, 0.0),
        RelDir::Left => (0.0, -1.0),
        RelDir::Right => (0.0, 1.0),
    };
    let heavy = button.contains(ButtonMask::HEAVY);
    let guard = button.contains(ButtonMask::GUARD);
    PlayerInputFrame {
        light_just_pressed: button.contains(ButtonMask::LIGHT),
        heavy_just_pressed: heavy,
        heavy_down: heavy,
        guard_just_pressed: guard,
        guard_down: guard,
        dash_just_pressed: button.contains(ButtonMask::DASH),
        jump_just_pressed: button.contains(ButtonMask::JUMP),
        ..walk(forward, strafe)
    }
}

fn press_trigger(trigger: CancelTrigger) -> PlayerInputFrame {
    match trigger {
        CancelTrigger::Technique(button) => PlayerInputFrame {
            technique_down: true,
            ..press(button, RelDir::Neutral)
        },
        CancelTrigger::DirButton(dir, button) => press(button, dir),
        CancelTrigger::AnyButton(button) => press(button, RelDir::Neutral),
    }
}

fn press_technique(slot: TechniqueSlot) -> PlayerInputFrame {
    let button = match slot {
        TechniqueSlot::Primary => ButtonMask::LIGHT,
        TechniqueSlot::Secondary => ButtonMask::HEAVY,
    };
    PlayerInputFrame {
        technique_down: true,
        ..press(button, RelDir::Neutral)
    }
}

fn wrong_boost(expected: BoostKeys) -> BoostKeys {
    if expected == BoostKeys::NEAR_A {
        BoostKeys::NEAR_B
    } else {
        BoostKeys::NEAR_A
    }
}

/// Minimal deterministic generator (Marsaglia xorshift32), so the core needs no `rand`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct XorShift32(u32);

impl XorShift32 {
    const FALLBACK_SEED: u32 = 0x9E37_79B9;

    /// Zero is the one state xorshift can never leave, so it maps to a fixed constant.
    const fn new(seed: u32) -> Self {
        Self(if seed == 0 { Self::FALLBACK_SEED } else { seed })
    }

    const fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    const fn next_u16(&mut self) -> u16 {
        (self.next() >> 16) as u16
    }

    const fn percent(&mut self, chance: u32) -> bool {
        (self.next_u16() as u32) % 100 < chance
    }

    /// Uniform integer in `min..=max`.
    const fn range(&mut self, min: u16, max: u16) -> u16 {
        min + self.next_u16() % (max - min + 1)
    }
}

#[cfg(test)]
mod tests;
