# Changelog

All notable changes to this project are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/) and the project uses [SemVer](https://semver.org/).

## [0.23.2-beta.1] - 2026-12-24

### Bug Fixes

- **remotes**: Explain an unresponsive system keychain and offer retry (#108)

## [0.23.1-beta.1] - 2026-12-22

### Bug Fixes

- **ui**: Remember ignored commit identity notices across restarts (#105)

### Maintenance

- **deps**: Migrate to SvelteKit 3 (#106)

## [0.23.0-beta.1] - 2026-12-20

### Features

- **ui**: Show splash screen until startup data is loaded (#101)

### Bug Fixes

- **remotes**: Stop the UI freezing while a fetch reloads the repository (#102)

## [0.22.0-beta.1] - 2026-12-17

### Features

- **core**: Commit identity per connected account with per-repo checks (#99)

## [0.21.0-beta.1] - 2026-12-17

### Features

- **ui**: Edit the global and repository git identity in settings (#96)
- **graph**: Make ref pill icons bigger and show local, remote and sync state (#97)

## [0.20.0-beta.1] - 2026-12-16

### Features

- **ui**: Show a reveal handle on collapsed sidebar (#90)
- **remotes**: Autostash local changes on pull (#94)

### Bug Fixes

- **ui**: Highlight the start tab when no repository is active (#91)
- **core**: Run AI CLIs from their resolved real path (#92)
- **remotes**: Stop push from hanging on credential lookup (#93)

## [0.19.0-beta.1] - 2026-12-11

### Features

- **core**: Add a log file and copy diagnostics (#88)

### Documentation

- **core**: Add a security policy (#87)

## [0.18.0-beta.3] - 2026-12-11

### Bug Fixes

- **release**: Update over the running install and warn about duplicates (#84)

## [0.18.0-beta.2] - 2026-12-11

### Bug Fixes

- **graph**: Keep the canvas height in sync with the viewport (#82)

## [0.18.0-beta.1] - 2026-12-11

### Features

- **ui**: Add comfortable density and clearer tabs and panel divisions (#69)
- **branches**: Switch and pull on remote branch double click (#74)
- **remotes**: Allow cancelling fetch, pull and push (#75)
- **diff**: Add a per-repository text encoding setting (#77)
- **staging**: Add a discard all changes button with backup stash (#76)

### Bug Fixes

- **staging**: Make the ai generate button work once a tool is chosen (#67)
- **remotes**: Stop the all accounts entry from filling the sidebar (#68)
- **staging**: Coalesce refreshes and show progress for slow operations (#70)
- **ui**: Show the effective graph row height in settings (#72)
- **core**: Load the operation state when a restored tab opens (#79)
- **staging**: Require the untracked option when only new files changed (#80)

### Documentation

- **core**: Add a spanish readme and describe the brand assets (#71)

### Tests

- **core**: Make the watcher debounce tests deterministic (#73)

### Maintenance

- **ci**: Ignore the .claude folder in lint and tests (#78)

## [0.17.0-beta.1] - 2026-12-10

### Features

- **ui**: Make the sponsor links more prominent (#56)
- **diff**: Search the history of any file from the toolbar (#59)
- **staging**: Stage lines by clicking or dragging in the diff gutter (#60)
- **staging**: Generate commit messages with a local or installed ai tool (#64)

### Bug Fixes

- **graph**: Center lanes in the column and keep the ring off the edge (#52)
- **ui**: Enlarge the settings dialog (#53)
- **ui**: Open settings on the default section from the toolbar (#54)
- **ci**: Replace the archived cla action with a github-script check (#57)
- **diff**: Open the file diff of a commit on a single click (#55)
- **staging**: Serialize git writes per repo to avoid index.lock errors (#58)
- **ci**: Run the cla check without pull_request_target (#61)
- **graph**: Keep the canvas pinned and scrollable on very large repositories (#62)
- **ui**: Polish diff header, history layout, graph header and banners (#65)

### Tests

- **ui**: Add mocked-backend visual review harness (#63)

## [0.16.0-beta.1] - 2026-12-10

### Features

- **core**: Re-resolvable git path, auto-install and minimum version check (#47)
- **ui**: Add github sponsors and ko-fi links (#49)

### Bug Fixes

- **release**: Installer permissions and elevated updates on Windows (#48)

### Maintenance

- **ci**: Require a signed cla on external pull requests (#50)

## [0.15.0-beta.1] - 2026-12-10

### Features

- **diff**: Merge tool for conflicts and whole-file diff view (#45)

### Bug Fixes

- **ui**: Distinct sidebar sections and clean graph selection ring (#43)
- **remotes**: Store long oauth secrets in the windows keychain (#44)

## [0.14.0-beta.1] - 2026-12-10

### Features

- **remotes**: Public pr reads, provider marks and connect dialog polish (#40)

### Performance

- **graph**: Stream the first page of the commit graph (#41)

### Documentation

- **release**: Add v0.14.0-beta.1 changelog entry

## [0.13.0-beta.1] - 2026-12-10

### Features

- **remotes**: Sign in to bitbucket with oauth (#38)

## [0.12.0-beta.1] - 2026-12-10

### Features

- **remotes**: Sign in to github with oauth device flow (#34)
- **remotes**: Sign in to gitlab with oauth device flow (#36)

### Maintenance

- **ui**: Add square logo for oauth app listings (#35)

## [0.11.0-beta.1] - 2026-12-10

### Features

- **remotes**: Browse, clone and create repositories from accounts (#32)

## [0.10.1-beta.1] - 2026-12-10

### Performance

- **graph**: Speed up large repositories (#30)

## [0.10.0-beta.1] - 2026-12-09

### Features

- **remotes**: List, create and check out pull requests (#28)

## [0.9.0-beta.1] - 2026-12-09

### Features

- **remotes**: Connect github, gitlab and bitbucket accounts (#26)

## [0.8.0-beta.1] - 2026-12-09

### Features

- **branches**: Tags, stash details, submodules, worktrees and ignore helper (#22)
- **core**: Clone and init repositories, graph filters and go to commit (#24)

### Documentation

- **core**: Update readme status, install steps and features (#23)

## [0.7.0-beta.1] - 2026-12-09

### Features

- **diff**: File history, blame, commit comparison and word diff (#18)
- **branches**: Visual interactive rebase, quick history edits and undo (#20)

### Bug Fixes

- **ci**: Use public download urls in the update feed (#19)

## [0.5.0-beta.1] - 2026-12-09

### Features

- **ui**: Keyboard shortcuts, full settings, theme editor and layout polish (#15)
- **core**: Check for and install updates automatically (#16)

## [0.4.0-beta.1] - 2026-12-09

### Features

- **staging**: Stage, discard and commit changes with live refresh (#10)
- **branches**: Mouse-driven branch ops, drag and drop and conflicts (#11)
- **remotes**: Fetch, pull, push, stash and auto-fetch (#12)
- **core**: Open repositories from the command line (#13)

## [0.1.0-beta.1] - 2026-12-08

### Features

- **ui**: Add GitPurr logo and app icons (#1)
- **theme**: Align dark and light themes with brand palette (#2)
- **core**: Open repositories with tabs, recents and refs sidebar (#4)
- **graph**: Compute commit graph lane layout with paged rows (#5)
- **graph**: Render virtualized commit graph view (#7)
- **diff**: Show commit details, file diffs and commit search (#8)

### Maintenance

- Initial project scaffolding
- Ignore local Claude Code files (#3)
- Add release workflow and update actions (#6)
- Drop body and footer line length limits in commitlint

