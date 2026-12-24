<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-horizontal-dark.svg" />
    <img src="assets/logo-horizontal-light.svg" alt="GitPurr" width="520" />
  </picture>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

# GitPurr

A free, open source desktop Git client focused on a **visual, mouse-driven commit graph**. Fast, lightweight and good-looking, for **Windows** and **Linux**.

> Status: public beta. Everyday Git works; expect rough edges until 1.0.

<p align="center">
  <a href="https://github.com/sponsors/yacoanix"><img src="https://img.shields.io/badge/Sponsor_on_GitHub-bf3989?style=for-the-badge&logo=githubsponsors&logoColor=white" alt="Sponsor GitPurr on GitHub" height="40" /></a>
  &nbsp;
  <a href="https://ko-fi.com/gitpurr"><img src="https://img.shields.io/badge/Donate_on_Ko--fi-d9403d?style=for-the-badge&logo=kofi&logoColor=white" alt="Donate to GitPurr on Ko-fi" height="40" /></a>
</p>

## Install

Download the latest installer from [Releases](https://github.com/yacoanix/GitPurr/releases):

- **Windows**: `GitPurr_<version>_x64-setup.exe`
- **Linux**: `.deb` (Ubuntu/Debian), `.rpm` or `.AppImage`

GitPurr needs `git` installed and on your `PATH` (the Windows installer offers to install it with winget; the `.deb`/`.rpm` packages depend on `git`). Installed copies update themselves.

On Windows the installer asks whether to install for **just you** (no administrator rights, `%LOCALAPPDATA%`) or for **all users** (`Program Files`, asks for administrator permission). Installing into a folder you cannot write to is refused with an explanation, and updates of an administrator install ask Windows for permission when needed.

## Features

- Commit graph with colored branch lanes, refs and tags, fast on very large repositories
- Click, double-click and drag & drop for everyday Git: checkout, merge, rebase, cherry-pick, revert, reset
- Visual interactive rebase, quick history edits and undo
- Staging by file, hunk or line (tick or drag lines in the diff gutter); commit and amend
- Conflict resolution with a built-in merge tool
- Fetch / pull / push, auto-fetch and stash with one click
- Diffs (unified, split, whole file, word-level), file history search, blame and commit comparison
- Tags, submodules and worktrees
- Branch cleanup: delete local branches that are merged or whose upstream is gone
- GitHub, GitLab and Bitbucket accounts: sign in, browse, clone and create repositories, list, create and check out pull requests
- Optional AI commit messages with a tool you already use (Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor CLI) or a local model (Ollama, LM Studio). No API keys; off by default
- Uses your system `git`: your SSH keys, credential manager, hooks and signing just work
- Dark and light themes, a theme editor, comfortable or compact density
- English and Spanish interface
- Command palette (Ctrl+K) to run actions, check out branches, find tags, switch repositories and open settings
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

## Security

To report a vulnerability, follow [SECURITY.md](SECURITY.md). Please do not open public issues for security problems.

## License

[GPL-3.0](LICENSE)

## Support

GitPurr is free and open source. If it saves you time, you can support its development through [GitHub Sponsors](https://github.com/sponsors/yacoanix) or with a one-time donation on [Ko-fi](https://ko-fi.com/gitpurr).

<p align="center">
  <a href="https://github.com/sponsors/yacoanix"><img src="https://img.shields.io/badge/Sponsor_on_GitHub-bf3989?style=for-the-badge&logo=githubsponsors&logoColor=white" alt="Sponsor GitPurr on GitHub" height="40" /></a>
  &nbsp;
  <a href="https://ko-fi.com/gitpurr"><img src="https://img.shields.io/badge/Donate_on_Ko--fi-d9403d?style=for-the-badge&logo=kofi&logoColor=white" alt="Donate to GitPurr on Ko-fi" height="40" /></a>
</p>
