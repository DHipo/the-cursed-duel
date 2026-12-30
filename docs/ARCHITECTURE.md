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

- `arena.rs` only orders the phases of a tick (plus `perform_ritual`); each phase lives in `arena/` (`actions`, `techniques`, `vanish`, `movement`, `hits`, `projectiles`, `impact`, `consequences`).
- `ai.rs` wires `AiBrain` and `AiLevel` over `ai/` (`perception`, `options`, `scoring`, `execution`, `rng`): observation and reaction delay, table-derived options, preferences, and input execution.
- `economy.rs` owns shared energy pulse timing, Perfect Hit (including `PERFECT_HIT_CONSEQUENCES`), and Wall Slam constants.
- `effects.rs` owns free-standing timed effects (`EffectSpec`, `MOMENTUM`, `Modifier`, `Capability`, `ActiveEffects`, `ModifierTotals`).
- `impact.rs` owns shared contact payloads (`Impact`, `Reaction`, `Consequence`, `Target`, `PlantedImpact`, `PlantedImpacts`); `arena/impact.rs` resolves body strikes, projectiles, and planted detonations through one `Delivery` rules table, and `arena/consequences.rs` is the sole interpreter of `Consequence` (used by impacts, move triggers, and rituals).
- `rituals.rs` owns ritual data (`Price`, `RitualSpec`, `BLOOD_PACT`, `BLOOD_PACT_EFFECT`) and `validate_ritual`; execution goes through `ArenaSimulation::perform_ritual` -> `arena/consequences.rs::apply_consequences`.
- `fighters.rs` defines `FighterArchetype` (and `ALL`), `FighterStats`, `Movement`, `NormalMoves`, `PowerTier`, `AiProfile`, `FighterSpec`, `ComboOverride`, and `fighter_spec()`. Shared starters (`COMMON_NORMALS`), shared physical moves, and their cancel tables live in `fighters/common.rs`; each fighter owns its card (`SPEC`), techniques, and pieces in its own file (`fighters/brawler.rs`, `fighters/tactician.rs`).
- `moves.rs` defines move timeline types (`Action::{Strike, Shoot, Trigger}`, `TimedAction`, `at()`, `MoveSpec`, `MoveMotion`, `Area`, cancel/starter/technique routes, `on()`, `on_dir()`), with `moves/table.rs` holding `MoveId` and `move_spec()` and `moves/validate.rs` holding `validate_move_spec`, `validate_technique_routes`, `validate_starter_routes`, and `validate_cancel_routes`.
- `projectiles.rs` holds `ProjectileShape`, `ProjectileSpec`, `Projectile` (referencing `&'static ProjectileSpec` and `source: MoveId`, so techniques can share a projectile spec), and `ProjectilePool`. Placeholder meshes in `godot-bridge/src/visuals.rs` read `ProjectileShape` and derive color from projectile behavior (pull = green, plant = violet, else amber) without naming techniques.
- Normal starters and cancel routes live in `FighterSpec::normals` (`NormalMoves`, defaulting to `COMMON_NORMALS`) and `MoveSpec` (`MoveSpec::DEFAULT`, `actions: &'static [TimedAction]`, `MoveMotion`, `Area`, `Impact`). Grounded techniques live once in `FighterSpec::techniques` (`TechniqueRoute` built with `on` / `on_dir`), with energy costs in `MoveSpec::energy_cost` and cancel timing in `MoveSpec::technique_window` (`CancelWindow`): cast from neutral, instant inside a `technique_window`.
- **Giving a fighter its own stats:** set `stats: FighterStats` on its `FighterSpec` (override from `..FighterStats::DEFAULT`: `power`, `max_hp`, `damage_percent`, `speed_percent`, `max_energy`, `starting_energy`, `energy_regen`). Rules, AI, and HUD read `fighter.stats()` directly; `PowerTier` is only for matchup warnings and balance reports and must never be read by combat rules.
- **Giving a fighter an AI personality:** set `ai: AiProfile` on its `FighterSpec` (`preferred_distance` in meters; `aggression`, `technique`, `retreat`, `risk` in `0..=100`). Only the AI reads `ai`; combat rules never do.
- **Adding an AI scoring consideration:** add a pure integer weight function (centered at `100`, `0` = never) in `ai/scoring.rs`, combine it in `score()`, and test it on hand-made `AiOption`s in `ai/tests.rs`. Derive any new move facts (strikes, shots, non-damage consequence `utility`) in `ai/options.rs` and delayed opponent facts in `ai/perception.rs`; keep `ai/scoring.rs` free of `MoveId`, fighters, and buttons.
- `tests/rules/` checks the rules through the public API, `tests/determinism.rs` guards replays, snapshots, port symmetry, and invariants, `src/<module>/tests.rs` covers what needs private state, and `src/composition_tests.rs` is a runnable data-only example of adding a fighter, technique, effect, and ritual together.
- `tests/ai_coverage.rs` runs AI vs AI matches across every fighter pairing and checks that every reachable starter and cancel route is exercised, so a new fighter is covered automatically without writing extra tests.
- `cargo run --release -p combat-core --example bench_sim` measures the cost of a tick. Measure before optimizing.
- `cargo run --release -p combat-core --example balance` runs AI vs AI matchups and difficulty mirrors to report win rates, match length, casts, and technique cancels.

### Adding content

- **Technique:**
  1. In `crates/combat-core/src/fighters/<fighter>.rs`, add `pub(crate) static <NAME>_SPEC: MoveSpec` using `..MoveSpec::DEFAULT`, `energy_cost` in `1..=max_energy`, and `actions: &[at(...)]`, plus its `Impact` and any `ProjectileSpec` pieces.
  2. In `crates/combat-core/src/moves/table.rs`, add a variant to `MoveId`, include it in `MoveId::ALL`, and dispatch it in `move_spec()`.
  3. In `crates/combat-core/src/fighters/<fighter>.rs`, bind it in `SPEC.techniques` using `on(button, MoveId::...)` or `on_dir(dir, button, MoveId::...)` (directional routes before plain routes of the same button).
- **Fighter:**
  1. Create `crates/combat-core/src/fighters/<name>.rs` with `pub const SPEC: FighterSpec` (top to bottom: card, `// Techniques`, `// Pieces`), using `..FighterStats::DEFAULT`, `..Movement::DEFAULT`, `&COMMON_NORMALS` (or `NormalMoves { ..COMMON_NORMALS }`), `on`/`on_dir`, and `AiProfile`.
  2. In `crates/combat-core/src/fighters.rs`, add `pub(crate) mod <name>;`, add a `FighterArchetype` variant, include it in `FighterArchetype::ALL`, and dispatch it in `fighter_spec()`.
  3. Wire its new techniques in `crates/combat-core/src/moves/table.rs` (steps 2–3 above, importing `<name>`).
  4. In `crates/combat-core/tests/ai_coverage.rs`, add the fighter's `RouteSource::Air` entries to `KNOWN_GAPS` if it uses airborne starters (until AI jumping exists). AI, visuals, controls, and character select pick the new fighter up automatically.
- **Timed effect:**
  1. Define a `static EffectSpec` (`label`, `duration_ticks`, `modifiers: &[Modifier]`) in `crates/combat-core/src/effects.rs` (shared), `crates/combat-core/src/fighters/<name>.rs` (fighter-specific), or `crates/combat-core/src/rituals.rs` (ritual-specific); re-export it from `crates/combat-core/src/lib.rs` if callers outside `combat-core` need it.
  2. Apply it via `Consequence::Apply(Target::Caster | Target::Rival, &EFFECT)` (in `Impact::then`, `Action::Trigger`, or `RitualSpec::effects`), `Price::Burden(&EFFECT)`, or `FighterState::apply_effect(&EFFECT)`. Rules query `FighterState` (`can`, `energy_cost`, `gain_energy`, `speed_scale`, `outgoing_damage`, `incoming_damage`) without naming effects.
- **Ritual:**
  1. Define `pub static <NAME>: RitualSpec` (with `label`, 1..=3 single `BoostKeys`, `uses_per_round >= 1`, mandatory `price: Price`, and non-empty `effects: &[Consequence]`, plus any `EffectSpec`) in `crates/combat-core/src/rituals.rs`.
  2. Re-export it from `crates/combat-core/src/lib.rs` (required for clippy `-D warnings` since `rituals` is a private module) and assert `validate_ritual(&<NAME>) == Ok(())` in `crates/combat-core/src/rituals/tests.rs`.
  3. Execute it via `ArenaSimulation::perform_ritual(slot, &<NAME>)` (live input keys, UI, equipment, and per-round limits are not wired yet).

### UI & Screens (`godot-bridge/src/screen.rs`, `godot-bridge/src/ui/` & `godot/ui/`)

- **Organisation:** `screen.rs` (`Screen { Select, Fight }`, `GameFlow`) is pure Rust with zero Godot dependencies; the game starts on `Select` (with the dimmed 3D arena frozen behind it) and transitions to `Fight` once `combat-core::FighterSelect` confirms both sides. `session.rs` (`MatchSession`) and `ui/model.rs` (`HudTracker`, `HudModel`) are pure Rust: `HudTracker` is fed once per simulated tick with `MatchSimulation` and `CombatEvents` (so pause freezes all timers). `ui/text.rs` holds every visible Spanish string and formatter (including `J1`/`J2` side tags). `ui/menu.rs` (`MenuCursor`, `MenuList`, `RowPool`) provides the shared vertical menu component and multi-column row builder used across pause, match-over, controls, and character select. `ui/select.rs` (`SelectViewModel`, `SelectScreen`, `SelectSideCard`) derives roster entries, power tiers, stats, techniques, matchup warnings (`combat_core::matchup`), and key hints from `FighterSpec` and `input_poller` tables. `ui/controls.rs` (`controls_for`) builds per-side control sheets from `FighterSpec::techniques`, `boost_sequence`, and `input_poller.rs`. `ui/pause.rs` (`PauseMenu`, `PauseOverlay`, `ControlsColumn`) handles `F1`/`Esc`/Start pause when the lab is off; `ui/match_over.rs` (`MatchOverMenu`, `MatchOverOverlay`) shows rematch / character-select options on match end. `ui/lab.rs` (`LabModel`, `LabOverlay`) builds its model only when visible (`F5`) and paints aligned 60-cell frame tracks with a colour legend. Thin components (`FighterPanel`, `EffectList`, `BoostPrompt`, `Clock`, `Announcement`, `Notice`, `LabOverlay`, `PauseOverlay`, `MatchOverOverlay`, `ControlsColumn`, `SelectScreen`, `SelectSideCard`) only touch Godot when values change. `godot/ui/fight_hud.tscn` instances `fighter_panel.tscn`, `boost_prompt.tscn` (P1/P2 lower-half slots), `lab_overlay.tscn`, `pause_overlay.tscn` (which instances `controls_column.tscn`), and `match_over_overlay.tscn`; `godot/ui/select_screen.tscn` instances `select_side.tscn`.
- **Scene contract:** Each component declares its required `%UniqueName` nodes and classes once as `NodeSpec` data (`ui/contract.rs`). Missing nodes log one `godot_error!` and skip that piece without panicking; `cargo test` parses every `.tscn` (`fight_hud.tscn`, `fighter_panel.tscn`, `boost_prompt.tscn`, `pause_overlay.tscn`, `match_over_overlay.tscn`, `controls_column.tscn`, `lab_overlay.tscn`, `select_screen.tscn`, `select_side.tscn`) and fails if any declared node is missing, lacks `unique_name_in_owner = true`, or has the wrong class.
- **Restyling:** Edit `godot/ui/theme.tres` and `godot/ui/*.tscn` directly—layout, fonts, colours, and state variations (`HealthBarLow`, `EnergyBarFull`, `BoostKey*`, `RoundMark*`, `CalloutPanel*`, `PauseMenu*`, `Select*`, `Roster*`, `PowerMark*`, `Warning*`, `Lab*`, `Fm*`) all live in Godot resources, never in Rust. Keep declared unique node names and classes intact.
- **Adding a piece:** Add its pure state to `ui/model.rs` (or its module) and Spanish copy to `ui/text.rs`, place its unique-named nodes in `.tscn` and styles in `theme.tres`, add a dirty-checked component declaring `CONTRACT: &[NodeSpec]` and binding via `require_node`, wire it in `FightHud` or `SelectScreen`, and include its `CONTRACT` in the scene contract tests in `ui/hud.rs`.

## 2. Asset & IP Governance

- Keep code, crate names, and technical concepts **white-label**.
- Runtime binary assets (`.glb`, `.png`, `.ogg`, `.wav`, `.ttf`, etc.) are tracked with **Git LFS** via `.gitattributes`.
- Daily CI runs with `lfs: false` to stay fast and avoid unnecessary bandwidth.
- Raw heavy authoring files (`.blend`, `.psd`, `.xcf`, `.kra`) stay out of Git (`.gitignore`).

## 3. Repository & Scaling Governance

- **Trunk-Based Development:** `main` is protected by the `main-governance` ruleset (no direct push, no force push, no deletion, linear history, squash-and-merge only, PR title validated as Conventional Commit, `rust-ci-gate` required).
- **Solo-dev stage:** `required_approving_review_count` starts at `0` to avoid self-approval deadlocks without enabling admin bypass.
- **When adding the first code collaborator:** raise `required_approving_review_count` from `0` to `1` in the `main-governance` ruleset and add `.github/CODEOWNERS`.
