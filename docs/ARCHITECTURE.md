# Architecture Contract

## 1. Functional Core, Imperative Shell

The workspace enforces a hard boundary between simulation rules and rendering/tooling:

- **`crates/combat-core`** owns 100% of deterministic gameplay state and rules.
  - Only dependency: `glam`.
  - `#![forbid(unsafe_code)]`.
  - Workspace clippy denies `unwrap_used`, `expect_used`, and `panic`.
  - Fixed integer timestep (`SIMULATION_HZ = 60`, `Tick(u32)`). Never drive combat timing from variable `delta_time: f32`.
  - Core-driven kinematics: analytical capsules/spheres and position updates live in Rust, never in skeletal root motion or scene callbacks.
  - All combat states and transitions are modeled with exhaustive Algebraic Data Types (`enum`/`struct`) so invalid states fail at compile time.
  - Layers, each unaware of the ones above it: `ArenaSimulation` resolves combat for one round, `MatchSimulation` wraps it with phases, clock, and score, and `AiBrain` only reads the simulation and returns a `PlayerInputFrame`, exactly like a human player.
  - Randomness only comes from seeds passed in by the caller. The same seed and inputs always replay the same match.
- **`crates/godot-bridge`** is a thin GDExtension (`cdylib`) adapter using `godot = "0.5"` (Godot 4.6 API).
  - Feeds raw frame inputs into `combat-core`.
  - Applies resulting transforms and dispatches exhaustive `match` handlers over domain events to Godot nodes, animations, VFX, and audio.
  - Keeps Godot stringly-typed lookups confined to the bridge boundary.
- **`godot/`** is the visual shell and editor workspace (3D scenes, `AnimationPlayer` timelines, shaders, particles, UI).

### Where things live in `combat-core`

- `arena.rs` only orders the phases of a tick; each phase lives in `arena/` (`actions`, `techniques`, `vanish`, `movement`, `hits`, `projectiles`).
- `ai.rs` wires `AiBrain` and `AiLevel` over `ai/` (`perception`, `options`, `scoring`, `execution`, `rng`): observation and reaction delay, table-derived options, preferences, and input execution.
- `economy.rs` owns shared energy pulse timing, Critical Flash, and Wall Slam constants.
- `effects.rs` owns timed effects (`EffectId`, `EffectSpec`, `effect_spec`, `Modifier`, `Capability`, `ActiveEffects`, `ModifierTotals`).
- `fighters.rs` defines `FighterArchetype` (and `ALL`), `FighterStats`, `PowerTier`, `AiProfile`, `FighterSpec`, `ComboOverride`, and `fighter_spec()`. Shared starters, shared physical moves, and their cancel tables live in `fighters/common.rs`; each fighter owns its `FighterSpec`, techniques, move specs, and projectile specs in its own file (`fighters/brawler.rs`, `fighters/tactician.rs`).
- `moves.rs` and `projectiles.rs` hold only types, validators, closed enums (`MoveId`, `ProjectileKind`), and `move_spec()` / `projectile_spec()` dispatching to `fighters/`.
- Normal starters and cancel routes live in `FighterSpec` and `MoveSpec` (`MovePayload`, `MoveMotion`, `GuardBreak`). Grounded techniques live once in `FighterSpec::ground_techniques` (`TechniqueRoute`), with energy costs in `MoveSpec::energy_cost` and cancel timing in `MoveSpec::technique_window` (`CancelWindow`): cast from neutral, instant inside a `technique_window`. Route ordering, bounds, costs, and projectile credits are enforced by `validate_technique_routes`, `validate_starter_routes`, and `validate_cancel_routes`.
- **Adding a fighter:** add a `FighterArchetype` variant, a module under `fighters/` with its `FighterSpec`, techniques, move specs, and any projectile specs, and wire it into `fighter_spec`, `FighterArchetype::ALL`, `move_spec`, and `projectile_spec`. The AI and the bridge's `F3` matchup cycle read `FighterArchetype::ALL` and those tables automatically (only placeholder projectile shapes in `godot-bridge/src/visuals.rs` match `ProjectileKind`).
- **Giving a fighter its own stats:** set `stats: FighterStats` on its `FighterSpec` (`power`, `max_hp`, `damage_percent`, `speed_percent`, `max_energy`, `starting_energy`, `energy_regen`). Rules, AI, and HUD read `fighter.stats()` directly; `PowerTier` is only for matchup warnings and balance reports and must never be read by combat rules.
- **Giving a fighter an AI personality:** set `ai_profile: AiProfile` on its `FighterSpec` (`preferred_distance` in meters; `aggression`, `technique`, `retreat`, `risk` in `0..=100`). Only the AI reads `ai_profile`; combat rules never do.
- **Adding an AI scoring consideration:** add a pure integer weight function (centered at `100`, `0` = never) in `ai/scoring.rs`, combine it in `score()`, and test it on hand-made `AiOption`s in `ai/tests.rs`. Derive any new move facts in `ai/options.rs` and any delayed opponent facts in `ai/perception.rs`; keep `ai/scoring.rs` free of `MoveId`, fighters, and buttons.
- **Adding a technique:** add a `MoveId` variant, define its `MoveSpec` (with `energy_cost` in `1..=max_energy` of that fighter, plus a `ProjectileKind` and `ProjectileSpec` if it throws one) in the fighter's file, dispatch it in `move_spec`, and add a `TechniqueRoute` to that fighter's `ground_techniques` table (directional routes before plain ones of the same button).
- **Adding an effect:** add an `EffectId` variant, define its `EffectSpec` (`label`, `duration_ticks`, `modifiers`) in `effects.rs`, dispatch it in `effect_spec`, and apply it via `FighterState::apply_effect`. Rules query `FighterState` (`can`, `energy_cost`, `gain_energy`, `speed_scale`, `outgoing_damage`, `incoming_damage`) rather than checking specific effects.
- `tests/rules/` checks the rules through the public API, `tests/determinism.rs` guards replays, snapshots, port symmetry, and invariants, and `src/<module>/tests.rs` covers what needs private state.
- `tests/ai_coverage.rs` runs AI vs AI matches across every fighter pairing and checks that every reachable starter and cancel route is exercised, so a new fighter is covered automatically without writing extra tests.
- `cargo run --release -p combat-core --example bench_sim` measures the cost of a tick. Measure before optimizing.
- `cargo run --release -p combat-core --example balance` runs AI vs AI matchups and difficulty mirrors to report win rates, match length, casts, and technique cancels.

## 2. Asset & IP Governance

- Keep code, crate names, and technical concepts **white-label**.
- Runtime binary assets (`.glb`, `.png`, `.ogg`, `.wav`, `.ttf`, etc.) are tracked with **Git LFS** via `.gitattributes`.
- Daily CI runs with `lfs: false` to stay fast and avoid unnecessary bandwidth.
- Raw heavy authoring files (`.blend`, `.psd`, `.xcf`, `.kra`) stay out of Git (`.gitignore`).

## 3. Repository & Scaling Governance

- **Trunk-Based Development:** `main` is protected by the `main-governance` ruleset (no direct push, no force push, no deletion, linear history, squash-and-merge only, PR title validated as Conventional Commit, `rust-ci-gate` required).
- **Solo-dev stage:** `required_approving_review_count` starts at `0` to avoid self-approval deadlocks without enabling admin bypass.
- **When adding the first code collaborator:** raise `required_approving_review_count` from `0` to `1` in the `main-governance` ruleset and add `.github/CODEOWNERS`.
