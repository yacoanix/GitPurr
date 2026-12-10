# Contributing to GitPurr

Thanks for your interest! Please read this before opening a pull request.

## Contributor License Agreement

GitPurr is licensed under the [GPL-3.0](LICENSE). Before your first pull request can be merged, you need to sign the [Contributor License Agreement](CLA.md). A bot will ask you on the pull request; you sign once by replying with a comment, and it covers all your future contributions. You keep the copyright to your work; the CLA lets the maintainer keep distributing GitPurr under the GPL and, if needed, under other licenses too.

## Branch model

| Branch                   | Purpose                                                   |
| ------------------------ | --------------------------------------------------------- |
| `master`                 | Stable. Only release/hotfix merges, each tagged `vX.Y.Z`. |
| `develop`                | Integration branch. **Open your PRs against `develop`.**  |
| `feature/<scope>-<desc>` | New features, branched from `develop`.                    |
| `fix/<scope>-<desc>`     | Bug fixes, branched from `develop`.                       |
| `release/X.Y.Z`          | Release preparation (version bump + changelog).           |
| `hotfix/X.Y.Z`           | Urgent fixes branched from `master`.                      |

Feature and fix PRs are **squash-merged**, so the PR title must follow the commit convention below.

## Commit convention

[Conventional Commits](https://www.conventionalcommits.org/), in English:

```
type(scope): short imperative summary

Optional body explaining what and why.

Optional footers (BREAKING CHANGE: ..., Closes #123)
```

- **types**: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `revert`
- **scopes**: `graph`, `staging`, `branches`, `remotes`, `stash`, `diff`, `ui`, `core`, `i18n`, `theme`, `release`, `deps`, `ci`

## Versioning

[SemVer](https://semver.org/). Before 1.0.0, `feat` bumps the minor version and `fix`/`perf` the patch version. The changelog is generated from commits with [git-cliff](https://git-cliff.org/).

## Checks

Before pushing, make sure these pass:

```bash
cd src-tauri && cargo fmt --check && cargo clippy -- -D warnings && cargo test
pnpm lint && pnpm check && pnpm test
```

## Visual review

UI changes can be reviewed without building the desktop app. `pnpm screenshots` serves the
frontend in a plain browser with a mocked Tauri backend (`src/lib/dev/mock`: a generated
repository with ~300 commits, a 300 000 commit repository, a working tree with staged and
unstaged changes, settings, git/updater states) and captures the main screens with Playwright.

```bash
pnpm screenshots                        # every scene, dark + light, Spanish (some also English)
pnpm screenshots --scene=wip,settings   # only scenes whose name starts with one of the prefixes
pnpm screenshots --theme=dark --out=screenshots/my-change
```

- It uses the system Edge or Chrome (no browser download). Set `GITPURR_BROWSER` to the path of
  another Chromium if neither is installed.
- Images go to `screenshots/<scene>-<theme>-<lang>.png` (gitignored). The summary printed at the
  end lists console errors and warnings per scene; a `[mock] unmocked command` warning means the
  UI called a command the mock does not know yet: add it to `src/lib/dev/mock/handlers.ts`.
- The mock is only installed when the dev server runs with `VITE_GITPURR_MOCK=1` (the script sets
  it; `?mock=...&git=missing|old&update=1&lock=1&delay=<ms>` pick the scenario; `delay` slows writes so busy states can be captured). Production builds do not
  contain it.
- Scenes drive the UI with real clicks and keys (`scripts/screenshots.mjs`); add a scene there
  when you add a screen, using `data-testid` attributes for selectors that have no stable role.

## Releasing (maintainers)

1. `git switch develop && git pull`, then `git switch -c release/X.Y.Z`.
2. `node scripts/bump-version.mjs X.Y.Z` and `git cliff --tag vX.Y.Z -o CHANGELOG.md`.
3. Commit `chore(release): vX.Y.Z`, open a PR to `master` and merge it with a merge commit.
4. Tag `master`: `git tag -a vX.Y.Z -m "GitPurr vX.Y.Z" && git push origin vX.Y.Z`.
5. The `Release` workflow builds the Windows (`.msi`, `.exe`) and Linux (`.deb`, `.AppImage`, `.rpm`) installers and publishes the GitHub release with notes from git-cliff.
6. Merge `master` back into `develop`.
