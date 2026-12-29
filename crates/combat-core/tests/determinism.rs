//! Guarantees that every refactor has to keep, checked only through the public API.

use combat_core::{
    ArenaSimulation, BoostKeys, DualInputFrame, FighterArchetype, LockOnMoveInput, PlayerInputFrame,
};

const BRAWLER: FighterArchetype = FighterArchetype::VesselBrawler;
const ZONER: FighterArchetype = FighterArchetype::ArcaneZoner;

/// Seeded button masher. Buttons stay down for a few ticks, so holds and charges happen too.
struct RandomPlayer {
    state: u32,
    held: PlayerInputFrame,
    hold_ticks: u32,
}

impl RandomPlayer {
    fn new(seed: u32) -> Self {
        Self {
            state: seed.wrapping_mul(0x9E37_79B9) | 1,
            held: PlayerInputFrame::NEUTRAL,
            hold_ticks: 0,
        }
    }

    fn roll(&mut self, sides: u32) -> u32 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        (self.state >> 8) % sides
    }

    fn next_input(&mut self) -> PlayerInputFrame {
        if self.hold_ticks > 0 {
            self.hold_ticks -= 1;
            return PlayerInputFrame {
                movement: self.held.movement,
                heavy_down: self.held.heavy_down,
                guard_down: self.held.guard_down,
                technique_down: self.held.technique_down,
                ..PlayerInputFrame::NEUTRAL
            };
        }
        let axis = |roll: u32| [1.0, 1.0, 0.0, -1.0][roll as usize];
        let movement = LockOnMoveInput {
            forward: axis(self.roll(4)),
            strafe: axis(self.roll(4)),
        };
        let heavy = self.roll(4) == 0;
        let guard = self.roll(5) == 0;
        self.held = PlayerInputFrame {
            movement,
            jump_just_pressed: self.roll(12) == 0,
            dash_just_pressed: self.roll(4) == 0,
            light_just_pressed: self.roll(2) == 0,
            heavy_just_pressed: heavy,
            heavy_down: heavy,
            guard_just_pressed: guard,
            guard_down: guard,
            technique_down: self.roll(4) == 0,
            boost_just_pressed: match self.roll(8) {
                0 => BoostKeys::NEAR_A,
                1 => BoostKeys::NEAR_B,
                2 => BoostKeys::FAR_A,
                3 => BoostKeys::FAR_B,
                _ => BoostKeys::NONE,
            },
        };
        self.hold_ticks = self.roll(24);
        self.held
    }
}

fn random_inputs(seed: u32) -> impl FnMut() -> DualInputFrame {
    let mut p1 = RandomPlayer::new(seed);
    let mut p2 = RandomPlayer::new(seed.wrapping_add(50_000));
    move || DualInputFrame {
        p1: p1.next_input(),
        p2: p2.next_input(),
    }
}

fn arena(p1: FighterArchetype, p2: FighterArchetype) -> ArenaSimulation {
    let mut sim = ArenaSimulation::default_duel();
    sim.set_archetypes(p1, p2);
    sim
}

/// Fights stop at the first knock-out; restarting keeps long runs full of action.
fn step_and_restart(sim: &mut ArenaSimulation, inputs: DualInputFrame) {
    let _ = sim.step(inputs);
    if sim.p1().is_knocked_out() || sim.p2().is_knocked_out() {
        sim.reset();
    }
}

#[test]
fn same_inputs_replay_to_the_same_state() {
    let (mut first, mut second) = (arena(BRAWLER, ZONER), arena(BRAWLER, ZONER));
    let (mut inputs1, mut inputs2) = (random_inputs(11), random_inputs(11));
    for tick in 0..5_000 {
        step_and_restart(&mut first, inputs1());
        step_and_restart(&mut second, inputs2());
        assert_eq!(first, second, "tick {tick}");
    }
}

#[test]
fn restoring_a_snapshot_continues_identically() {
    let mut sim = arena(ZONER, BRAWLER);
    let mut inputs = random_inputs(23);
    for snapshot_at in 0..20 {
        for _ in 0..97 {
            step_and_restart(&mut sim, inputs());
        }
        let mut restored = sim.clone();
        let future: Vec<DualInputFrame> = (0..600).map(|_| inputs()).collect();
        for &frame in &future {
            step_and_restart(&mut sim, frame);
        }
        for &frame in &future {
            step_and_restart(&mut restored, frame);
        }
        assert_eq!(sim, restored, "snapshot {snapshot_at}");
    }
}

#[test]
fn mirrored_inputs_have_no_port_priority() {
    for archetype in [BRAWLER, ZONER] {
        for seed in 1..=100 {
            let mut sim = arena(archetype, archetype);
            let mut player = RandomPlayer::new(seed);
            for tick in 0..1_200 {
                let input = player.next_input();
                step_and_restart(
                    &mut sim,
                    DualInputFrame {
                        p1: input,
                        p2: input,
                    },
                );
                let context = format!("{archetype:?} seed {seed} tick {tick}");
                assert_eq!(sim.p1().hp, sim.p2().hp, "{context}");
                assert_eq!(sim.p1().energy, sim.p2().energy, "{context}");
            }
        }
    }
}

#[test]
fn random_inputs_never_break_invariants() {
    let matchups = [
        (BRAWLER, ZONER),
        (ZONER, BRAWLER),
        (BRAWLER, BRAWLER),
        (ZONER, ZONER),
    ];
    for seed in 0..200 {
        let (p1, p2) = matchups[seed as usize % matchups.len()];
        let mut sim = arena(p1, p2);
        let mut inputs = random_inputs(seed);
        let limit = sim.config().arena.radius - sim.config().fighter.pushbox_radius;
        for tick in 0..1_500 {
            step_and_restart(&mut sim, inputs());
            for fighter in [sim.p1(), sim.p2()] {
                let context = format!("seed {seed} tick {tick} {:?}", fighter.action);
                let stats = fighter.stats();
                assert!(fighter.hp <= stats.max_hp, "{context}");
                assert!(fighter.energy <= stats.max_energy, "{context}");
                assert!(fighter.position.is_finite(), "{context}");
                assert!(fighter.velocity.is_finite(), "{context}");
                assert!(fighter.position.y >= 0.0, "{context}");
                assert!((fighter.facing.length() - 1.0).abs() < 1e-3, "{context}");
                let radius = fighter.position.x.hypot(fighter.position.z);
                assert!(radius <= limit + 1e-3, "{context}: radius {radius}");
            }
            assert!(sim.camera().eye.is_finite() && sim.camera().target.is_finite());
        }
    }
}

/// Playing the same fight from the other side of the arena has to give the same result.
#[test]
fn swapping_ports_swaps_the_result() {
    let mut damaged = 0;
    for seed in 1..=100 {
        let mut sim = arena(BRAWLER, ZONER);
        let mut swapped = arena(ZONER, BRAWLER);
        let mut inputs = random_inputs(seed);
        for tick in 0..1_200 {
            let DualInputFrame { p1, p2 } = inputs();
            step_and_restart(&mut sim, DualInputFrame { p1, p2 });
            step_and_restart(&mut swapped, DualInputFrame { p1: p2, p2: p1 });
            let context = format!("seed {seed} tick {tick}");
            assert_eq!(sim.p1().hp, swapped.p2().hp, "{context}");
            assert_eq!(sim.p2().hp, swapped.p1().hp, "{context}");
            assert_eq!(sim.p1().energy, swapped.p2().energy, "{context}");
            assert_eq!(sim.p2().energy, swapped.p1().energy, "{context}");
        }
        damaged += u32::from(
            sim.p1().hp < sim.p1().stats().max_hp || sim.p2().hp < sim.p2().stats().max_hp,
        );
    }
    assert!(damaged > 50, "the fights barely had any contact: {damaged}");
}

#[test]
fn event_buffer_never_drops_events() {
    let mut busiest = 0;
    for seed in 0..400 {
        let mut sim = if seed % 2 == 0 {
            arena(BRAWLER, ZONER)
        } else {
            arena(ZONER, ZONER)
        };
        let mut inputs = random_inputs(seed);
        for tick in 0..1_500 {
            let events = sim.step(inputs());
            assert_eq!(events.dropped(), 0, "seed {seed} tick {tick}");
            busiest = busiest.max(events.len());
            if sim.p1().is_knocked_out() || sim.p2().is_knocked_out() {
                sim.reset();
            }
        }
    }
    println!("busiest tick: {busiest} events");
}
