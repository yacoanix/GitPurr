# Changelog

All notable changes to this project are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/) and the project uses [SemVer](https://semver.org/).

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
- **diff**: Open the file diff of a commit on a single click (#55)
- **staging**: Serialize git writes per repo to avoid index.lock errors (#58)
- **graph**: Keep the canvas pinned and scrollable on very large repositories (#62)
- **ui**: Polish diff header, history layout, graph header and banners (#65)

## [0.16.0-beta.1] - 2026-12-10

### Features

- **core**: Re-resolvable git path, auto-install and minimum version check (#47)
- **ui**: Add github sponsors and ko-fi links (#49)

### Bug Fixes

- **release**: Installer permissions and elevated updates on Windows (#48)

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

### Bug Fixes

- **remotes**: List Bitbucket repositories through workspace-scoped APIs, as the cross-workspace endpoints were removed (#32)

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

