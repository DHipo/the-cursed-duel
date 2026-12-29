# The JJK

Grounded 3D arena fighter prototype built with a **hybrid architecture**: a pure deterministic **Rust** combat core (`crates/combat-core`) driving a thin **Godot 4.6** visual shell via `gdext` (`crates/godot-bridge`).

> **Note:** Core crates and code intentionally stay **white-label** (no copyrighted assets, names, audio, or ripped models committed to Git).

## Architecture

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full design contract.

- `crates/combat-core/` — Pure deterministic 60 Hz simulation (`glam` only, `#![forbid(unsafe_code)]`, zero engine/OS dependencies, headless unit tests).
- `crates/godot-bridge/` — Thin GDExtension (`cdylib`, `godot = "0.5"`) adapting `combat-core` to Godot 4.6.
- `godot/` — Godot 4.6 project shell (camera, lighting, animations, shaders, VFX, UI, export presets).

## Development Roadmap

1. **Stage 1.1 — Grounded 3D Arena & Lock-On Camera (Greybox)**
   Movement, sidestep, dash, and lock-on camera with capsules and arena boundaries.
2. **Stage 1.2 — Mirror Combat Skeleton (BT3-style Inputs)**
   60 Hz fixed tick, input buffer, Rush/Smash branching strings, guard, vanish, hitstop, hitboxes/hurtboxes debug view, and frame meter.
3. **Stage 1.3 — Energy System & 2 Asymmetric Kits**
   Resource economy, special techniques, and timing-based critical strikes.
4. **Stage 2+ — Character Select, Start Menu, Audio & Polish**

## Local Setup

1. **Rust `1.98`** (pinned via `rust-toolchain.toml` with `rustfmt` and `clippy`).
2. **Git LFS** (`git lfs install --local`).
3. **Enable the Conventional Commits hook:**
   ```sh
   git config core.hooksPath .githooks
   ```
4. **Build & verify the Rust workspace:**
   ```sh
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo build --workspace
   ```
5. **Godot `4.6-stable`:** Download the standard (non-.NET) editor from the official Godot archive and open `godot/project.godot`.

## Releases & Distribution (CD)

Releases are triggered **only** by semantic version tags (`v*.*.*`) or manual `workflow_dispatch` on [`.github/workflows/release.yml`](.github/workflows/release.yml):

```sh
git tag -a v0.1.0-alpha.1 -m "chore(release): v0.1.0-alpha.1"
git push origin v0.1.0-alpha.1
```

The release workflow cross-compiles `godot-bridge` for Linux & Windows, runs headless Godot 4.6 exports, and publishes archives to **GitHub Releases**.

### Enabling the itch.io (`butler`) Hook

To also push tagged builds directly to itch.io (recommended for sharing private/password-protected alpha builds with delta patching):

1. Set **Repository Variables** (`Settings → Secrets and variables → Actions → Variables`):
   - `ITCH_ENABLED` = `true`
   - `ITCH_USER` = your itch.io username
   - `ITCH_GAME` = your itch.io project slug
2. Set **Repository Secret** (`Settings → Secrets and variables → Actions → Secrets`):
   - `BUTLER_API_KEY` = API key from itch.io account settings
