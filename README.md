# The JJK

Grounded 3D arena fighter prototype built with a **hybrid architecture**: a pure deterministic **Rust** combat core (`crates/combat-core`) driving a thin **Godot 4.6** visual shell via `gdext` (`crates/godot-bridge`).

> **Note:** Core crates and code intentionally stay **white-label** (no copyrighted assets, names, audio, or ripped models committed to Git).

## Architecture

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full design contract.

- `crates/combat-core/` — Pure deterministic 60 Hz simulation (`glam` only, `#![forbid(unsafe_code)]`, zero engine/OS dependencies, headless unit tests).
- `crates/godot-bridge/` — Thin GDExtension (`cdylib`, `godot = "0.5"`) adapting `combat-core` to Godot 4.6.
- `godot/` — Godot 4.6 project shell (camera, lighting, animations, shaders, VFX, UI, export presets).

## Development Roadmap

1. **Stage 1.1 — Grounded 3D Arena & Lock-On Camera (Greybox)** ✅
   Lock-on movement, orbital strafe, single-button BT3 dash/sidestep, jump/air drift, symmetric pushboxes, circular arena clamping, wall-aware over-the-shoulder camera, and procedural greybox visuals.
2. **Stage 1.2 — Mirror Combat Skeleton (BT3-style Inputs)** ✅
   16-tick input ring buffer (frozen during hitstop), Rush/Smash/Air branching cancel DAG, front guard vs cross-up bypass, guard-breaking charged heavies, Just-Frame/stun-cancel Vanish, symmetric Clash, 3D hitbox spheres, P2 Training Dummy modes (`F2`), and 60-tick Frame Meter.
3. **Stage 1.3 — Energy Economy, Critical Flash & 2 Asymmetric Kits** ✅
   Active Energy (`CE`) charging (`0..1000`), energy-gated Vanish, BT3 `Charge + Light/Heavy` signature techniques cancellable from Rush strings, Just-Frame **Critical Flash** triggering **Awakened Zone** (`-20%` costs / `+25%` gains), **Wall Slam** knockbacks, mid-air opposing projectile clash, and 2 distinct white-label kits (`Vessel Brawler` vs `Arcane Tactician`, cycled with `F3`).
4. **Stage 1.4 — Timed Critical Flash & Mobile Casting** ✅
   Any physical hit becomes a **Critical Flash** (double damage) when attack is pressed once more as it lands: 3-tick window, +2 per flash landed, capped at 7, forfeited by mashing. Energy regenerates passively and from hitting or blocking. Techniques are cast while walking and boosted with a per-fighter key sequence; cancelling from a Rush string skips the cast but cannot be boosted. Projectiles are placeholder shapes (spheres for the Tactician, a slab for the Brawler).
5. **Stage 1.5 — Knock-Out, Rounds & Bars** ✅
   Best of 3 rounds with a 99-second clock. Fighters at 0 HP are knocked out; a double KO or equal health on time-up is a draw and replays the round. Health, energy, and round wins are drawn as plain rectangles.
6. **Stage 1.6 — AI Opponent** ✅
   Deterministic AI that plays through the same inputs as a human. It sees its opponent late and makes mistakes according to its level (24 / 16 / 10 ticks and 35 / 15 / 5 %), with no health or damage bonuses.
7. **Stage 2+ — Character Select, Start Menu, Art/Audio & Polish** *(next)*

### Starting a match & Controls

The game starts on the **character selection screen**. Pick fighters and rival mode (default: `IA normal`); once both sides are confirmed, the match begins.

- **Character select:** P1 `A`/`D` move cursor, `W`/`S` change rival (`IA fácil`, `IA normal`, `IA difícil`, `Jugador 2`, `Muñeco quieto`, `Muñeco con guardia`), `J`/`Space` confirm, `K`/`Esc` back. In `Jugador 2` mode P2 uses `←`/`→`, `7`/`Num1`/`Enter`/`Num0` to confirm, and `8`/`Num2` to go back. Gamepads use D-pad, `A` (confirm), and `B` (back).

| Actor | Move | Jump | Dash/Step | Light | Heavy (tap / hold) | Guard/Vanish | Technique (hold) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **P1** | `WASD` / Pad0 LS | `Space` / `A` | `Shift` / `B`/`RB` | `J` / `LMB` / `X` | `K` / `RMB` / `Y` | `L`/`E` / `LB` | `C` / `LT` (+Light / +Heavy) |
| **P2** *(Jugador 2)* | `Arrows` / Pad1 LS | `Enter`/`Num0` / `A` | `\`/`O` / `B`/`RB` | `7`/`Num1` / `X` | `8`/`Num2` / `Y` | `9`/`Num3` / `LB` | `0`/`Num4` / `LT` (+Light / +Heavy) |

Boost sequence while casting (the HUD shows the key while its window is open; a wrong or mistimed key locks the current power):

| Fighter | P1 | P2 | Gamepad |
| :--- | :--- | :--- | :--- |
| **Arcane Tactician** | `Q` → `T` | `I` → `Y` | D-pad up → right |
| **Vessel Brawler** | `X` → `G` | `P` → `U` | D-pad left → down |

Pause, match-over & lab hotkeys: `F1` / `Esc` / gamepad `Start` pause (shows the pause menu and controls when the lab is off; pauses for stepping when the lab is on) · menus (pause & match end): `W`/`S` or `Arrows` / D-pad, `J`/`Enter`/`A` accept, `Esc`/`F1`/`Start` continue · `.` step **1 tick (1/60s)** while paused in the lab · `F2` cycle rival · `F3` return to character selection · `F4` restart match · `F5` show/hide the laboratory (hidden at start).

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

## Test quality

- **Code coverage** — which lines and regions of `combat-core` tests execute (opens the HTML report in the browser):
  ```sh
  cargo llvm-cov -p combat-core --open
  ```
- **AI route coverage** — whether the AI uses every reachable starter and cancel route of every fighter in live matches:
  ```sh
  cargo test -p combat-core --test ai_coverage -- --nocapture
  ```
- **Mutation testing** — whether tests catch injected faults in `combat-core/src` lines touched by your current diff:
  ```sh
  git diff --output=target/changes.diff
  cargo mutants --in-diff target/changes.diff
  ```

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
