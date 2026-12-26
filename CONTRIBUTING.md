# Contributing

Thanks for helping improve MX4 Game Haptics. Keep changes focused, small, and covered by tests.

## Local Setup

```sh
cargo build --workspace
cargo test --workspace
pnpm --dir apps/desktop install
pnpm --dir apps/desktop test
```

## Required Checks

Run these before opening a pull request:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --dir apps/desktop test
pnpm --dir apps/desktop typecheck
pnpm --dir apps/desktop build
```

CI runs the same matrix on `windows-latest` and `ubuntu-latest`.

## Code Rules

- **Formatting**: follow `.editorconfig` (UTF-8, LF, final newline, trim trailing whitespace; 2-space indent for YAML/JSON/Markdown/TS/CSS, 4-space for Rust/TOML) and `rustfmt.toml`. Rust formatting is non-negotiable: `cargo fmt --check` must pass.
- **Complexity budget**: `clippy.toml` sets `cognitive-complexity-threshold = 10` and `too-many-lines-threshold = 40`, enabled through `[workspace.lints.clippy]`. Split helpers instead of adding `#[allow]` suppressions.
- **Hot-path discipline**: keep the DSP pipeline **O(1) per sample** and HID++ dispatch **O(1) per pulse**. The audio callback and worker thread must not allocate, lock, log, block, or perform file/IPC I/O. Live parameters travel through lock-free atomics (`AtomicConfig`).
- **Hexagonal boundaries**: `haptics-core` stays pure (no OS, filesystem, HID, audio, or UI crates). Platform code belongs in `haptics-hal`; keep OS-specific shims thin and put testable logic in unconditionally compiled modules.
- **Frontend safety**: zero `innerHTML`, `outerHTML`, or `insertAdjacentHTML`. Build DOM with `createElement` and `textContent`; the Tauri CSP must remain restrictive.
- **TDD**: for behavior changes, write a failing test first, make it pass, then refactor. Prefer deterministic mocks (`haptics-hal::mock`) over hardware in tests; do not require a physical mouse to run the suite.
- **Commits**: use [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `refactor:`, `test:`, `docs:`, `ci:`, `chore:`). Do not add `Co-Authored-By` or AI attribution trailers.
- **Hygiene**: never commit secrets, personal machine paths, or local tooling directories (`.atl/`, `odd/` are ignored). Keep `docs/superpowers/` clean of personal data.

## Pull Requests

- Keep each PR scoped to one behavior or refactor; call out user-visible changes in the description.
- Describe how you tested on real hardware (OS, connection type, `haptics-cli probe` output) when applicable.
- Do not include generated build output (`target/`, `apps/desktop/dist/`, `node_modules/`).

## Releasing

1. Bump the version in `Cargo.toml` (`[workspace.package]`), `apps/desktop/src-tauri/tauri.conf.json`, and `apps/desktop/package.json`; refresh `Cargo.lock` with `cargo check --workspace`.
2. Move the `[Unreleased]` entries in `CHANGELOG.md` under a new `## [X.Y.Z] - YYYY-MM-DD` heading and update the links.
3. Run the full required checks above.
4. Commit the release prep, then tag and push: `git tag vX.Y.Z` and `git push origin vX.Y.Z`.
5. The **Release** workflow builds the Windows, Linux, and macOS bundles plus `haptics-cli` archives, attaches `SHA256SUMS.txt`, and creates a **draft** GitHub Release. Review the draft and publish it manually.
