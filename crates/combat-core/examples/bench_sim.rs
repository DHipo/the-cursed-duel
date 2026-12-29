//! Average cost of one simulated tick in an AI vs AI match:
//! `cargo run --release -p combat-core --example bench_sim`

use std::hint::black_box;
use std::time::Instant;

use combat_core::{
    AiBrain, AiLevel, DualInputFrame, FighterArchetype, FighterSlot, MatchSimulation,
};

const MATCHES: u32 = 50;
const TICKS_PER_MATCH: u32 = 20_000;

fn main() {
    let started = Instant::now();
    for seed in 1..=MATCHES {
        let mut game = MatchSimulation::new(
            FighterArchetype::VesselBrawler,
            FighterArchetype::ArcaneZoner,
        );
        let mut p1 = AiBrain::new(AiLevel::Hard, seed);
        let mut p2 = AiBrain::new(AiLevel::Hard, seed + MATCHES);
        for _ in 0..TICKS_PER_MATCH {
            let inputs = DualInputFrame {
                p1: p1.decide_in_match(&game, FighterSlot::P1),
                p2: p2.decide_in_match(&game, FighterSlot::P2),
            };
            black_box(game.step(inputs));
            if matches!(game.phase(), combat_core::MatchPhase::MatchOver { .. }) {
                game.restart();
            }
        }
    }
    let ticks = MATCHES * TICKS_PER_MATCH;
    let nanos = started.elapsed().as_secs_f64() * 1e9 / f64::from(ticks);
    println!("{ticks} ticks, {nanos:.0} ns per tick");

    let game = MatchSimulation::new(
        FighterArchetype::VesselBrawler,
        FighterArchetype::ArcaneZoner,
    );
    let copies = 1_000_000_u32;
    let started = Instant::now();
    for _ in 0..copies {
        black_box(black_box(&game).clone());
    }
    let nanos = started.elapsed().as_secs_f64() * 1e9 / f64::from(copies);
    println!(
        "snapshot: {} bytes, {nanos:.0} ns per copy",
        size_of::<MatchSimulation>()
    );
}
