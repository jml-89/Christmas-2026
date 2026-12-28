# Repository Rules for Agents

## Feature Branches, Pull Requests and GitHub Pages

- **Work on a feature branch and open a PR:** Commit your work to a feature branch, push it, and open a pull request against `main` for human review. Do not push directly to `main`.
- **GitHub Pages deploys on merge:** Merging to `main` triggers [`.github/workflows/pages.yml`](.github/workflows/pages.yml), which runs `cargo test --workspace`, builds the static site via `cargo xtask build-site`, and publishes to `https://jml-89.github.io/Christmas-2026/`.
- **CI gates every PR:** [`.github/workflows/ci.yml`](.github/workflows/ci.yml) fails on unformatted code, on any compiler or clippy warning (native and `wasm32`), and on failing tests.
- **Verify before opening the PR:** Run `cargo fmt --all`, `cargo lint`, `cargo lint-wasm`, `cargo test --workspace` and `cargo xtask build-site` (when code or site files change) so CI and the Pages build stay green.
- **Help the reviewer:** There is no live preview before the merge, so say in the PR what you checked and attach screenshots where they help. The toy's URL after merging is `https://jml-89.github.io/Christmas-2026/<slug>/`.

## Repo Layout & Commands

- `crates/engine`: Shared low-poly WebGL2/Rust engine. `engine::ui` is the toys' UI kit (page shell, change-cached `Node`s, event wiring via `App`, `Store`, `Popups`, `Projector`): use it rather than raw `web_sys` plumbing in a toy.
- `toys/*`: Self-contained playable toys (keep simulation logic natively testable in pure Rust and include a `toy.toml` manifest).
- `xtask`: Static site generator (`cargo xtask build-site` outputs to `dist/`).
- `site/`: Shared HTML/CSS templates for the Arcade Hub and toy canvas shell.

## Code Quality

- **Formatting:** `cargo fmt --all` (settings in `rustfmt.toml`). Never hand-format around it.
- **Lints:** Lint levels live in `[workspace.lints]` in the root `Cargo.toml`; every crate opts in with `[lints] workspace = true` (new toys must too). Fix warnings rather than `#[allow]`ing them; if an allow is truly right, scope it tightly and say why.
- **The front ends are `wasm32`-only:** `app.rs`/`scene.rs` do not compile natively, so `cargo lint` alone does not see them. Run `cargo lint-wasm` as well.
- **Toolchain:** Pinned in `rust-toolchain.toml` (with `rustfmt`, `clippy` and the `wasm32-unknown-unknown` target), so local runs match CI.
- **Keep tests fast:** The whole suite should stay around a minute. Tests build optimised (`[profile.test]`). Put long surveys behind `#[ignore]`, share expensive fixtures (`OnceLock`), and spread independent batches over threads rather than adding serial minutes.
