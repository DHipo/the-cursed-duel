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
- **`crates/godot-bridge`** is a thin GDExtension (`cdylib`) adapter using `godot = "0.5"` (Godot 4.6 API).
  - Feeds raw frame inputs into `combat-core`.
  - Applies resulting transforms and dispatches exhaustive `match` handlers over domain events to Godot nodes, animations, VFX, and audio.
  - Keeps Godot stringly-typed lookups confined to the bridge boundary.
- **`godot/`** is the visual shell and editor workspace (3D scenes, `AnimationPlayer` timelines, shaders, particles, UI).

## 2. Asset & IP Governance

- Keep code, crate names, and technical concepts **white-label**.
- Runtime binary assets (`.glb`, `.png`, `.ogg`, `.wav`, `.ttf`, etc.) are tracked with **Git LFS** via `.gitattributes`.
- Daily CI runs with `lfs: false` to stay fast and avoid unnecessary bandwidth.
- Raw heavy authoring files (`.blend`, `.psd`, `.xcf`, `.kra`) stay out of Git (`.gitignore`).

## 3. Repository & Scaling Governance

- **Trunk-Based Development:** `main` is protected by the `main-governance` ruleset (no direct push, no force push, no deletion, linear history, squash-and-merge only, PR title validated as Conventional Commit, `rust-ci-gate` required).
- **Solo-dev stage:** `required_approving_review_count` starts at `0` to avoid self-approval deadlocks without enabling admin bypass.
- **When adding the first code collaborator:** raise `required_approving_review_count` from `0` to `1` in the `main-governance` ruleset and add `.github/CODEOWNERS`.
