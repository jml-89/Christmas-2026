# Repository Rules for Agents

## Pushing to `main` and GitHub Pages Reviews

- **Push freely to `main` for human review:** Agents are free to commit and push directly to `main` whenever you want a human to review results. You do not need to open a PR or ask for permission before pushing to `main`.
- **Automatic GitHub Pages deploys:** Pushing to `main` automatically triggers [`.github/workflows/pages.yml`](.github/workflows/pages.yml), which runs `cargo test --workspace`, builds the static site via `cargo xtask build-site`, and publishes to `https://jml-89.github.io/Christmas-2026/`.
- **Verify before pushing:** Run `cargo test --workspace` and `cargo xtask build-site` (when code or site files change) before pushing to `main` so the Pages build stays green.
- **Share the preview:** After pushing, you can monitor the Pages deploy with `gh run list` / `gh run watch` and include the live GitHub Pages URL (`https://jml-89.github.io/Christmas-2026/` or the relevant toy URL) for human review.

## Repo Layout & Commands

- `crates/engine`: Shared low-poly WebGL2/Rust engine.
- `toys/*`: Self-contained playable toys (keep simulation logic natively testable in pure Rust and include a `toy.toml` manifest).
- `xtask`: Static site generator (`cargo xtask build-site` outputs to `dist/`).
- `site/`: Shared HTML/CSS templates for the Arcade Hub and toy canvas shell.
