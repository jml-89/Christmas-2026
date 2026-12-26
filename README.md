# Christmas 2026 — North Pole Arcade

A Rust + WebAssembly + WebGL2 holiday toybox built to generate static GitHub Pages.

## Architecture

- `crates/engine`: Minimal custom low-poly engine (procedural flat-shaded geometry, thin WebGL2 renderer over `glow`, fixed-timestep loop, deterministic PRNG, drag-flick gesture tracker).
- `toys/*`: Self-contained playable toys. Each toy keeps its simulation in pure, natively testable Rust and declares a `toy.toml` manifest.
- `xtask`: Zero-dependency Rust static site generator (`cargo xtask build-site`) that discovers every `toys/*/toy.toml`, builds its WASM bundle, and emits `dist/` with the Arcade Hub landing page.
- `site/`: Shared HTML/CSS templates for the Arcade Hub and full-viewport toy canvas shell.

## Local Development

```bash
# Format, then lint (native targets, then the wasm32-only front ends) — CI enforces all three
cargo fmt --all
cargo lint
cargo lint-wasm

# Run native simulation & engine unit tests
cargo test --workspace

# Build the static site into dist/
cargo xtask build-site

# Preview locally
python3 -m http.server 8080 -d dist
```

## Adding a New Toy

1. Create a new crate under `toys/<slug>/` with `crate-type = ["cdylib", "rlib"]` and register it in the workspace `Cargo.toml`.
2. Add a `toys/<slug>/toy.toml` manifest (`title`, `tagline`, `badge`, `accent`, `controls_hint`, `order`).
3. Run `cargo xtask build-site` — the new toy is compiled to WASM and automatically added to the Arcade Hub.
