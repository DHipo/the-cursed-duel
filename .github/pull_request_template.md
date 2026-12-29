## Summary

<!-- Briefly describe what changed and why. -->

## Stage / Scope

- [ ] Stage 1.1 — Arena & lock-on camera (greybox)
- [ ] Stage 1.2 — Mirror BT3 combat skeleton & frame meter
- [ ] Stage 1.3 — Energy system & 2 asymmetric kits
- [ ] Stage 2+ — Menus, UI, or post-core features
- [ ] Tooling / CI / Docs

## Verification

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo build --workspace`
- [ ] Manual check in Godot 4.6 (if `godot/` or `godot-bridge` changed)

## PR Title Reminder

Use **Conventional Commits** for the PR title (squash-merged directly to `main`):
`<type>(<optional-scope>): <short description>`
