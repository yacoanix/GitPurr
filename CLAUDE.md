# GitPurr — project rules

GitPurr is an open source (GPL-3.0) desktop Git client focused on a visual, mouse-driven commit graph. Targets Windows and Linux (Ubuntu).

## Stack

- **Tauri 2** — Rust backend in `src-tauri/`
- **Svelte 5 + TypeScript + Vite** — frontend in `src/`
- Git reads: `git2` crate (libgit2). Git writes and network ops (commit, merge, rebase, cherry-pick, reset, stash, fetch, pull, push): the **system git CLI**, so hooks, signing, credentials and user config are respected.
- Graph lane layout computed in Rust; rendered on Canvas 2D with a virtualized list.

## Agent roles

- Opus (main session): orchestrator — plans, splits tasks, reviews, decides commits.
- `Explore` subagent (haiku): read-only code exploration.
- `Programador` subagent (sonnet): implementation.

## Commits — mandatory

- **Conventional Commits**, in English: `type(scope): summary` (imperative, lowercase, no trailing period, ≤ 72 chars).
  - types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `revert`
  - scopes: `graph`, `staging`, `branches`, `remotes`, `stash`, `diff`, `ui`, `core`, `i18n`, `theme`, `release`, `deps`, `ci`
  - breaking changes: `feat(core)!: ...` plus a `BREAKING CHANGE:` footer.
- **NEVER add `Co-Authored-By` lines or any AI/Claude attribution** ("Generated with Claude Code", etc.) to commits or pull requests.

## Branches

- `master`: stable. Only release and hotfix merges; every merge is tagged `vX.Y.Z`.
- `develop`: integration branch. Default target for PRs.
- `feature/<scope>-<short-desc>`, `fix/<scope>-<short-desc>`: from `develop`, squash-merged back into `develop`.
- `release/X.Y.Z`: from `develop`; bump version + changelog; merge into `master`, tag, merge back into `develop`.
- `hotfix/X.Y.Z`: from `master`; merge into `master` (tag) and `develop`.

## Versioning

- SemVer. While `< 1.0.0`: `feat` → minor, `fix`/`perf` → patch. Pre-releases: `vX.Y.Z-beta.N`.
- Version must stay in sync in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (use `scripts/bump-version.mjs`).
- `CHANGELOG.md` generated with git-cliff (`cliff.toml`).

## Code style

- Code, comments, identifiers, docs, commits and issues in **English**.
- User-facing strings always go through i18n; keep `src/lib/i18n/en.json` and `es.json` in sync.
- Colors and spacing come from theme CSS variables; dark theme is the default.
- Rust: `cargo fmt`, `cargo clippy -- -D warnings`, errors via a single `AppError` type serializable to the frontend.
- TS: strict mode, typed `invoke` wrappers in `src/lib/api/`, no `any`.

## Checks before finishing a task

```
cd src-tauri && cargo fmt --check && cargo clippy -- -D warnings && cargo test
pnpm lint && pnpm check && pnpm test
```
