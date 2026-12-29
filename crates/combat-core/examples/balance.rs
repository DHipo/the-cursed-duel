//! AI vs AI balance and difficulty report:
//! `cargo run --release -p combat-core --example balance`

use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use combat_core::{
    ActionState, AiBrain, AiLevel, CombatEvent, DualInputFrame, FighterArchetype, FighterSlot,
    MatchPhase, MatchSimulation, SIMULATION_HZ,
};

const MATCHES_PER_ROW: u32 = 2000;
const MAX_TICKS_PER_MATCH: u32 = 60_000;
const MAX_THREADS: usize = 6;

#[derive(Debug, Clone, Copy)]
struct RowSpec {
    first: FighterArchetype,
    second: FighterArchetype,
    first_level: AiLevel,
    second_level: AiLevel,
    base_seed: u32,
}

#[derive(Debug, Clone, Copy, Default)]
struct RowStats {
    first_wins: u32,
    finished: u32,
    unfinished: u32,
    total_ticks: u64,
    neutral_casts: u64,
    technique_cancels: u64,
}

impl RowStats {
    fn first_win_pct(&self) -> f64 {
        if self.finished == 0 {
            0.0
        } else {
            f64::from(self.first_wins) * 100.0 / f64::from(self.finished)
        }
    }

    fn avg_seconds(&self) -> f64 {
        if self.finished == 0 {
            0.0
        } else {
            (self.total_ticks as f64) / f64::from(SIMULATION_HZ) / f64::from(self.finished)
        }
    }

    fn casts_per_match(&self) -> f64 {
        (self.neutral_casts as f64) / f64::from(MATCHES_PER_ROW)
    }

    fn cancels_per_match(&self) -> f64 {
        (self.technique_cancels as f64) / f64::from(MATCHES_PER_ROW)
    }
}

fn level_name(level: AiLevel) -> &'static str {
    match level {
        AiLevel::Easy => "Easy",
        AiLevel::Normal => "Normal",
        AiLevel::Hard => "Hard",
    }
}

fn run_row(spec: RowSpec) -> RowStats {
    let mut stats = RowStats::default();
    let half = MATCHES_PER_ROW / 2;

    for i in 0..MATCHES_PER_ROW {
        let swapped = i >= half;
        let (p1_arch, p2_arch, p1_level, p2_level, first_slot) = if swapped {
            (
                spec.second,
                spec.first,
                spec.second_level,
                spec.first_level,
                FighterSlot::P2,
            )
        } else {
            (
                spec.first,
                spec.second,
                spec.first_level,
                spec.second_level,
                FighterSlot::P1,
            )
        };

        let seed_base = spec
            .base_seed
            .wrapping_add(i.wrapping_mul(2))
            .wrapping_add(1);
        let p1_seed = seed_base;
        let p2_seed = seed_base.wrapping_mul(7919).wrapping_add(1);

        let mut game = MatchSimulation::new(p1_arch, p2_arch);
        let mut p1_brain = AiBrain::new(p1_level, p1_seed);
        let mut p2_brain = AiBrain::new(p2_level, p2_seed);

        let mut winner = None;
        let mut match_ticks = 0_u32;

        for tick in 0..MAX_TICKS_PER_MATCH {
            if let MatchPhase::MatchOver { winner: w } = game.phase() {
                winner = Some(w);
                match_ticks = tick;
                break;
            }
            let p1_attacking = matches!(game.arena().p1().action, ActionState::Attacking { .. });
            let p2_attacking = matches!(game.arena().p2().action, ActionState::Attacking { .. });
            let inputs = DualInputFrame {
                p1: p1_brain.decide_in_match(&game, FighterSlot::P1),
                p2: p2_brain.decide_in_match(&game, FighterSlot::P2),
            };
            let events = game.step(inputs);
            for event in events.iter() {
                if let CombatEvent::TechniqueUsed { attacker, .. } = event {
                    let was_attacking = match attacker {
                        FighterSlot::P1 => p1_attacking,
                        FighterSlot::P2 => p2_attacking,
                    };
                    if was_attacking {
                        stats.technique_cancels += 1;
                    } else {
                        stats.neutral_casts += 1;
                    }
                }
            }
        }

        if let Some(w) = winner {
            stats.finished += 1;
            stats.total_ticks += u64::from(match_ticks);
            if w == first_slot {
                stats.first_wins += 1;
            }
        } else {
            stats.unfinished += 1;
        }
    }

    stats
}

fn run_all(specs: &[RowSpec]) -> Vec<RowStats> {
    let next_idx = AtomicUsize::new(0);
    let worker_count = specs.len().clamp(1, MAX_THREADS);
    let mut results = vec![RowStats::default(); specs.len()];

    thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let next_ref = &next_idx;
            handles.push(scope.spawn(move || {
                let mut local = Vec::new();
                loop {
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= specs.len() {
                        break;
                    }
                    local.push((idx, run_row(specs[idx])));
                }
                local
            }));
        }
        for handle in handles {
            match handle.join() {
                Ok(part) => {
                    for (idx, stat) in part {
                        results[idx] = stat;
                    }
                }
                Err(payload) => std::panic::resume_unwind(payload),
            }
        }
    });

    results
}

fn main() {
    let started = Instant::now();
    let fighters = FighterArchetype::ALL;

    let mut matchup_specs = Vec::new();
    let mut seed_cursor = 1000_u32;
    for level in [AiLevel::Normal, AiLevel::Hard] {
        for (i, &first) in fighters.iter().enumerate() {
            for &second in &fighters[i..] {
                matchup_specs.push(RowSpec {
                    first,
                    second,
                    first_level: level,
                    second_level: level,
                    base_seed: seed_cursor,
                });
                seed_cursor = seed_cursor.wrapping_add(10_000);
            }
        }
    }

    let mut ladder_specs = Vec::new();
    let ladder_levels = [
        (AiLevel::Normal, AiLevel::Easy),
        (AiLevel::Hard, AiLevel::Normal),
        (AiLevel::Hard, AiLevel::Easy),
    ];
    for &fighter in &fighters {
        for &(first_level, second_level) in &ladder_levels {
            ladder_specs.push(RowSpec {
                first: fighter,
                second: fighter,
                first_level,
                second_level,
                base_seed: seed_cursor,
            });
            seed_cursor = seed_cursor.wrapping_add(10_000);
        }
    }

    let matchup_count = matchup_specs.len();
    let mut all_specs = matchup_specs;
    all_specs.extend(ladder_specs);

    let all_stats = run_all(&all_specs);
    let elapsed = started.elapsed().as_secs_f64();

    println!(
        "Matchups ({MATCHES_PER_ROW} matches/row, ports swapped halfway, {MAX_TICKS_PER_MATCH} tick cap)"
    );
    println!(
        "{:<36}  {:<15}  {:>7}  {:>6}  {:>7}  {:>9}  {:>5}",
        "Pairing", "Levels", "1stWin%", "AvgSec", "Casts/m", "Cancels/m", "Unfin"
    );
    for (spec, stat) in all_specs[..matchup_count]
        .iter()
        .zip(&all_stats[..matchup_count])
    {
        let pairing = format!("{} vs {}", spec.first.label(), spec.second.label());
        let levels = format!(
            "{} vs {}",
            level_name(spec.first_level),
            level_name(spec.second_level)
        );
        println!(
            "{pairing:<36}  {levels:<15}  {:>6.1}%  {:>6.1}  {:>7.2}  {:>9.2}  {:>5}",
            stat.first_win_pct(),
            stat.avg_seconds(),
            stat.casts_per_match(),
            stat.cancels_per_match(),
            stat.unfinished,
        );
    }

    println!();
    println!("Difficulty Mirrors ({MATCHES_PER_ROW} matches/row, ports swapped halfway)");
    println!(
        "{:<20}  {:<15}  {:>7}  {:>5}",
        "Fighter", "Levels", "1stWin%", "Unfin"
    );
    for (spec, stat) in all_specs[matchup_count..]
        .iter()
        .zip(&all_stats[matchup_count..])
    {
        let levels = format!(
            "{} vs {}",
            level_name(spec.first_level),
            level_name(spec.second_level)
        );
        println!(
            "{:<20}  {levels:<15}  {:>6.1}%  {:>5}",
            spec.first.label(),
            stat.first_win_pct(),
            stat.unfinished,
        );
    }

    let total_unfinished: u32 = all_stats.iter().map(|s| s.unfinished).sum();
    let total_matches = all_specs.len() as u32 * MATCHES_PER_ROW;
    println!();
    println!("Total: {total_matches} matches, {total_unfinished} unfinished, {elapsed:.2}s");
}
