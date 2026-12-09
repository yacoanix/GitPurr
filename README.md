<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-horizontal-dark.svg" />
    <img src="assets/logo-horizontal-light.svg" alt="GitPurr" width="520" />
  </picture>
</p>

# GitPurr

A free, open source desktop Git client focused on a **visual, mouse-driven commit graph**. Fast, lightweight and good-looking, for **Windows** and **Linux**.

> Status: early development (pre-0.1). Not usable yet.

## Goals

- Beautiful commit graph with colored branch lanes, refs and tags
- Click, double-click and drag & drop for everyday Git: checkout, merge, rebase, cherry-pick, reset…
- Staging by file, hunk or line; commit and amend
- Fetch / pull / push and stash with one click
- Uses your system `git`: your SSH keys, credential manager, hooks and signing just work
- Dark theme by default, light theme and custom themes; English and Spanish UI

## Tech

[Tauri 2](https://tauri.app) (Rust) + [Svelte 5](https://svelte.dev) + TypeScript.

## Development

Requirements: Rust (stable), Node.js LTS, pnpm, Git, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
pnpm install
pnpm tauri dev
```

Repositories can be opened from the command line: `gitpurr <path>` (or `gitpurr .`) opens the repo in a tab; if GitPurr is already running, the path is forwarded to that window.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the branch model and commit conventions.

## License

[GPL-3.0](LICENSE)
