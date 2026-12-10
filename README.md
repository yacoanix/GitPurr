<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-horizontal-dark.svg" />
    <img src="assets/logo-horizontal-light.svg" alt="GitPurr" width="520" />
  </picture>
</p>

# GitPurr

A free, open source desktop Git client focused on a **visual, mouse-driven commit graph**. Fast, lightweight and good-looking, for **Windows** and **Linux**.

> Status: public beta. Everyday Git works; expect rough edges until 1.0.

## Install

Download the latest installer from [Releases](https://github.com/yacoanix/GitPurr/releases):

- **Windows**: `GitPurr_<version>_x64-setup.exe`
- **Linux**: `.deb` (Ubuntu/Debian), `.rpm` or `.AppImage`

GitPurr needs `git` installed and on your `PATH` (the Windows installer offers to install it with winget; the `.deb`/`.rpm` packages depend on `git`). Installed copies update themselves.

On Windows the installer asks whether to install for **just you** (no administrator rights, `%LOCALAPPDATA%`) or for **all users** (`Program Files`, asks for administrator permission). Installing into a folder you cannot write to is refused with an explanation, and updates of an administrator install ask Windows for permission when needed.

## Features

- Commit graph with colored branch lanes, refs and tags, virtualized for large repositories
- Click, double-click and drag & drop for everyday Git: checkout, merge, rebase, cherry-pick, revert, reset
- Visual interactive rebase, quick history edits and undo
- Staging by file, hunk or line; commit and amend; conflict resolution
- Fetch / pull / push, auto-fetch and stash with one click
- Diffs with word-level highlighting, file history, blame and commit comparison
- Tags, submodules and worktrees
- Uses your system `git`: your SSH keys, credential manager, hooks and signing just work
- Dark theme by default, light theme and a theme editor; English and Spanish UI
- Keyboard shortcuts and multi-repo tabs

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
