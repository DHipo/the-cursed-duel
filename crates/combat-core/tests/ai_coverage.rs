//! Verifies that the AI uses every command route of every fighter in live matches.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use combat_core::{
    ActionState, AiBrain, AiLevel, ButtonMask, CancelTarget, CancelTrigger, DualInputFrame,
    FighterArchetype, FighterSlot, LocomotionState, MatchPhase, MatchSimulation, MoveId, RelDir,
    fighter_spec, move_spec,
};

const MATCHES_PER_PAIRING: u32 = 150;
const MAX_TICKS_PER_MATCH: u32 = 30_000;
const MAX_WORKERS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RouteSource {
    Ground,
    Air,
    Move(MoveId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RouteTrigger {
    Normal(CancelTrigger),
    Technique(Option<RelDir>, ButtonMask),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RouteTarget {
    Normal(CancelTarget),
    CastTechnique(MoveId),
    InstantTechnique(MoveId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct RouteKey {
    fighter: FighterArchetype,
    source: RouteSource,
    trigger: RouteTrigger,
    target: RouteTarget,
}

#[derive(Debug, Clone, Copy)]
struct KnownGap {
    fighter: FighterArchetype,
    source: RouteSource,
    trigger: RouteTrigger,
    target: RouteTarget,
    reason: &'static str,
}

impl KnownGap {
    const fn key(self) -> RouteKey {
        RouteKey {
            fighter: self.fighter,
            source: self.source,
            trigger: self.trigger,
            target: self.target,
        }
    }
}

const AIR_STARTER_GAP_REASON: &str =
    "AI never jumps and returns NEUTRAL while ActionState::Locomotion(Airborne)";

const KNOWN_GAPS: &[KnownGap] = &[
    KnownGap {
        fighter: FighterArchetype::VesselBrawler,
        source: RouteSource::Air,
        trigger: RouteTrigger::Normal(CancelTrigger::AnyButton(ButtonMask::HEAVY)),
        target: RouteTarget::Normal(CancelTarget::Move(MoveId::AirSmashDown)),
        reason: AIR_STARTER_GAP_REASON,
    },
    KnownGap {
        fighter: FighterArchetype::VesselBrawler,
        source: RouteSource::Air,
        trigger: RouteTrigger::Normal(CancelTrigger::AnyButton(ButtonMask::LIGHT)),
        target: RouteTarget::Normal(CancelTarget::Move(MoveId::AirRush1)),
        reason: AIR_STARTER_GAP_REASON,
    },
    KnownGap {
        fighter: FighterArchetype::ArcaneZoner,
        source: RouteSource::Air,
        trigger: RouteTrigger::Normal(CancelTrigger::AnyButton(ButtonMask::HEAVY)),
        target: RouteTarget::Normal(CancelTarget::Move(MoveId::AirSmashDown)),
        reason: AIR_STARTER_GAP_REASON,
    },
    KnownGap {
        fighter: FighterArchetype::ArcaneZoner,
        source: RouteSource::Air,
        trigger: RouteTrigger::Normal(CancelTrigger::AnyButton(ButtonMask::LIGHT)),
        target: RouteTarget::Normal(CancelTarget::Move(MoveId::AirRush1)),
        reason: AIR_STARTER_GAP_REASON,
    },
];

const fn target_move(target: CancelTarget) -> MoveId {
    match target {
        CancelTarget::Move(id) | CancelTarget::ChargeableMove(id) => id,
    }
}

fn collect_fighter_routes(fighter: FighterArchetype) -> Vec<RouteKey> {
    let spec = fighter_spec(fighter);
    let mut routes = Vec::new();
    let mut reachable = HashSet::new();
    let mut queue = VecDeque::new();

    for route in spec.ground_techniques {
        routes.push(RouteKey {
            fighter,
            source: RouteSource::Ground,
            trigger: RouteTrigger::Technique(route.direction, route.button),
            target: RouteTarget::CastTechnique(route.move_id),
        });
        if reachable.insert(route.move_id) {
            queue.push_back(route.move_id);
        }
    }

    for route in spec.ground_starters {
        routes.push(RouteKey {
            fighter,
            source: RouteSource::Ground,
            trigger: RouteTrigger::Normal(route.trigger),
            target: RouteTarget::Normal(route.target),
        });
        let move_id = target_move(route.target);
        if reachable.insert(move_id) {
            queue.push_back(move_id);
        }
    }

    for route in spec.air_starters {
        routes.push(RouteKey {
            fighter,
            source: RouteSource::Air,
            trigger: RouteTrigger::Normal(route.trigger),
            target: RouteTarget::Normal(route.target),
        });
        let move_id = target_move(route.target);
        if reachable.insert(move_id) {
            queue.push_back(move_id);
        }
    }

    while let Some(move_id) = queue.pop_front() {
        if move_spec(move_id).technique_window.is_some() {
            for route in spec.ground_techniques {
                if reachable.insert(route.move_id) {
                    queue.push_back(route.move_id);
                }
            }
        }
        for route in spec.cancel_routes(move_id) {
            let next_move = target_move(route.target);
            if reachable.insert(next_move) {
                queue.push_back(next_move);
            }
        }
    }

    for move_id in MoveId::ALL {
        if !reachable.contains(&move_id) {
            continue;
        }
        if move_spec(move_id).technique_window.is_some() {
            for route in spec.ground_techniques {
                routes.push(RouteKey {
                    fighter,
                    source: RouteSource::Move(move_id),
                    trigger: RouteTrigger::Technique(route.direction, route.button),
                    target: RouteTarget::InstantTechnique(route.move_id),
                });
            }
        }
        for route in spec.cancel_routes(move_id) {
            routes.push(RouteKey {
                fighter,
                source: RouteSource::Move(move_id),
                trigger: RouteTrigger::Normal(route.trigger),
                target: RouteTarget::Normal(route.target),
            });
        }
    }

    routes
}

const fn source_of(action: ActionState) -> Option<RouteSource> {
    match action {
        ActionState::Locomotion(LocomotionState::GroundedFree) => Some(RouteSource::Ground),
        ActionState::Locomotion(LocomotionState::Airborne { .. }) => Some(RouteSource::Air),
        ActionState::Attacking { move_id, .. } => Some(RouteSource::Move(move_id)),
        _ => None,
    }
}

fn matches_target(target: RouteTarget, next: ActionState) -> bool {
    match target {
        RouteTarget::Normal(CancelTarget::Move(id)) => matches!(
            next,
            ActionState::Attacking {
                move_id,
                tick: 1,
                ..
            } if move_id == id
        ),
        RouteTarget::Normal(CancelTarget::ChargeableMove(id)) => matches!(
            next,
            ActionState::ChargingHeavy {
                move_id,
                charge_ticks: 1,
            } | ActionState::Attacking {
                move_id,
                tick: 1,
                ..
            } if move_id == id
        ),
        RouteTarget::CastTechnique(tech_id) => matches!(
            next,
            ActionState::Casting {
                move_id,
                tick: 1,
                ..
            } if move_id == tech_id
        ),
        RouteTarget::InstantTechnique(tech_id) => matches!(
            next,
            ActionState::Attacking {
                move_id,
                tick: 1,
                ..
            } if move_id == tech_id
        ),
    }
}

fn record_transition(
    fighter: FighterArchetype,
    prev_action: ActionState,
    prev_frozen: bool,
    next_action: ActionState,
    routes_by_source: &HashMap<(FighterArchetype, RouteSource), Vec<RouteKey>>,
    counts: &mut HashMap<RouteKey, u32>,
) {
    if prev_frozen {
        return;
    }
    let Some(source) = source_of(prev_action) else {
        return;
    };
    let Some(candidates) = routes_by_source.get(&(fighter, source)) else {
        return;
    };
    // Two routes from the same source with the same target cannot be told apart from outside,
    // so every matching candidate is counted.
    for &key in candidates {
        if matches_target(key.target, next_action) {
            *counts.entry(key).or_insert(0) += 1;
        }
    }
}

fn play_match(
    p1: FighterArchetype,
    p2: FighterArchetype,
    level: AiLevel,
    seed: u32,
    routes_by_source: &HashMap<(FighterArchetype, RouteSource), Vec<RouteKey>>,
    counts: &mut HashMap<RouteKey, u32>,
) {
    let mut game = MatchSimulation::new(p1, p2);
    let mut p1_brain = AiBrain::new(level, seed);
    let mut p2_brain = AiBrain::new(level, seed.wrapping_mul(7919).wrapping_add(1));

    for _ in 0..MAX_TICKS_PER_MATCH {
        if matches!(game.phase(), MatchPhase::MatchOver { .. }) {
            break;
        }
        let fighting = matches!(game.phase(), MatchPhase::Fighting { .. });
        let p1_prev = game.arena().p1().action;
        let p2_prev = game.arena().p2().action;
        let p1_frozen = game.arena().p1().hitstop_ticks > 0;
        let p2_frozen = game.arena().p2().hitstop_ticks > 0;

        let inputs = DualInputFrame {
            p1: p1_brain.decide_in_match(&game, FighterSlot::P1),
            p2: p2_brain.decide_in_match(&game, FighterSlot::P2),
        };
        let _ = game.step(inputs);

        if fighting {
            record_transition(
                p1,
                p1_prev,
                p1_frozen,
                game.arena().p1().action,
                routes_by_source,
                counts,
            );
            record_transition(
                p2,
                p2_prev,
                p2_frozen,
                game.arena().p2().action,
                routes_by_source,
                counts,
            );
        }
    }
}

fn format_route(key: RouteKey) -> String {
    format!(
        "{:?} | {:?} --({:?})--> {:?}",
        key.fighter, key.source, key.trigger, key.target
    )
}

#[test]
fn ai_uses_every_command_route_of_every_fighter() {
    let mut all_routes = Vec::new();
    let mut routes_by_source: HashMap<(FighterArchetype, RouteSource), Vec<RouteKey>> =
        HashMap::new();
    let mut counts: HashMap<RouteKey, u32> = HashMap::new();

    for fighter in FighterArchetype::ALL {
        let fighter_routes = collect_fighter_routes(fighter);
        for key in fighter_routes {
            routes_by_source
                .entry((key.fighter, key.source))
                .or_default()
                .push(key);
            counts.entry(key).or_insert(0);
            all_routes.push(key);
        }
    }

    let mut jobs = Vec::new();
    let mut seed = 1_u32;
    for level in [AiLevel::Normal, AiLevel::Hard] {
        for &p1 in &FighterArchetype::ALL {
            for &p2 in &FighterArchetype::ALL {
                jobs.push((level, p1, p2, seed));
                seed = seed.wrapping_add(MATCHES_PER_PAIRING);
            }
        }
    }

    let next_job = AtomicUsize::new(0);
    let worker_count = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_WORKERS)
        .min(jobs.len().max(1));

    let routes_ref = &routes_by_source;
    let jobs_ref = &jobs;
    let partial_counts: Vec<HashMap<RouteKey, u32>> = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let next_ref = &next_job;
            handles.push(scope.spawn(move || {
                let mut local: HashMap<RouteKey, u32> = HashMap::new();
                loop {
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= jobs_ref.len() {
                        break;
                    }
                    let (level, p1, p2, base_seed) = jobs_ref[idx];
                    for offset in 0..MATCHES_PER_PAIRING {
                        play_match(
                            p1,
                            p2,
                            level,
                            base_seed.wrapping_add(offset),
                            routes_ref,
                            &mut local,
                        );
                    }
                }
                local
            }));
        }
        let mut merged = Vec::with_capacity(handles.len());
        for handle in handles {
            match handle.join() {
                Ok(local) => merged.push(local),
                Err(payload) => std::panic::resume_unwind(payload),
            }
        }
        merged
    });

    for local in partial_counts {
        for (key, count) in local {
            *counts.entry(key).or_insert(0) += count;
        }
    }

    let known_gaps: HashMap<RouteKey, &'static str> = KNOWN_GAPS
        .iter()
        .map(|gap| (gap.key(), gap.reason))
        .collect();

    let mut missing = Vec::new();
    let mut stale_gaps = Vec::new();
    let mut least_used: Option<(RouteKey, u32)> = None;

    for gap in KNOWN_GAPS {
        let key = gap.key();
        if !counts.contains_key(&key) {
            stale_gaps.push(format!(
                "  {} (no longer a reachable route; listed gap: {})",
                format_route(key),
                gap.reason
            ));
        }
    }

    for &key in &all_routes {
        let count = counts.get(&key).copied().unwrap_or(0);
        if let Some(&reason) = known_gaps.get(&key) {
            if count > 0 {
                stale_gaps.push(format!(
                    "  {} (used {count}x; listed gap: {reason})",
                    format_route(key)
                ));
            }
        } else if count == 0 {
            missing.push(format!("  {}", format_route(key)));
        } else if least_used.is_none_or(|(_, min)| count < min) {
            least_used = Some((key, count));
        }
    }

    for fighter in FighterArchetype::ALL {
        let fighter_routes: Vec<RouteKey> = all_routes
            .iter()
            .copied()
            .filter(|r| r.fighter == fighter)
            .collect();
        let covered = fighter_routes
            .iter()
            .filter(|r| counts.get(r).copied().unwrap_or(0) > 0)
            .count();
        println!(
            "{:?}: {covered}/{} routes covered",
            fighter,
            fighter_routes.len()
        );
    }
    if let Some((key, count)) = least_used {
        println!("Least-used covered route: {} ({count}x)", format_route(key));
    }

    assert!(
        stale_gaps.is_empty(),
        "listed known gaps are now used by the AI and must be removed:\n{}",
        stale_gaps.join("\n")
    );
    assert!(
        missing.is_empty(),
        "AI never used {} route(s):\n{}",
        missing.len(),
        missing.join("\n")
    );
}
