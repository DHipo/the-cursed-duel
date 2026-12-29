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
- Tuning data is static and in one place per thing: `fighter_spec`, `move_spec`, `projectile_spec`.
- Starters, cancel routes (including technique cancels), and per-fighter `ComboOverride`s are table-driven via `FighterSpec` and `MoveSpec` (`MovePayload`, `MoveMotion`, `GuardBreak`). Route ordering and bounds are enforced by `validate_starter_routes` and `validate_cancel_routes`.
- **Adding a fighter:** a `FighterArchetype` variant, its `FighterSpec`, and its entry in `FighterArchetype::ALL`. New techniques add a `MoveId` with its `MoveSpec`, plus a `ProjectileKind` with its `ProjectileSpec` if they throw something. The AI reads those tables, so it can already play the new fighter. The `F3` lab matchups are listed in the bridge.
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
