//! Listing branches, remote branches, tags and stashes.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use git2::{BranchType, Oid, Repository};
use serde::Serialize;

use crate::error::AppResult;
use crate::git::cli;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalBranch {
    pub name: String,
    pub sha: String,
    pub is_head: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteBranch {
    pub remote: String,
    pub name: String,
    pub full_name: String,
    pub sha: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub name: String,
    /// Peeled target commit.
    pub sha: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Stash {
    pub index: usize,
    pub message: String,
    pub sha: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RefsInfo {
    pub local: Vec<LocalBranch>,
    pub remotes: Vec<RemoteBranch>,
    pub tags: Vec<Tag>,
    pub stashes: Vec<Stash>,
}

/// Case-insensitive comparison where digit runs compare numerically (`v2` < `v10`).
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s.trim_start_matches('0').to_string()
                };
                let (da, db) = (take(&mut ai), take(&mut bi));
                let ord = da.len().cmp(&db.len()).then_with(|| da.cmp(&db));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// Ahead/behind counts already computed, keyed by repository, branch tip and upstream tip.
/// Commits are immutable, so an entry never goes stale; it only saves the history walk when
/// refs are re-read (every fetch, watcher event or tab switch).
type CountKey = (String, Oid, Oid);

fn count_cache() -> &'static Mutex<HashMap<CountKey, (u32, u32)>> {
    static CACHE: OnceLock<Mutex<HashMap<CountKey, (u32, u32)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Entries kept before the cache is emptied (a few dozen bytes each).
const CACHE_LIMIT: usize = 20_000;

/// Parses a `%(upstream:track,nobracket)` value: `ahead 2, behind 1`, `behind 3`, `ahead 1`,
/// `gone` or empty (in sync). `None` when it is not a shape we understand.
fn parse_track(track: &str) -> Option<(u32, u32)> {
    let track = track.trim();
    if track.is_empty() || track == "gone" {
        return Some((0, 0));
    }
    let (mut ahead, mut behind) = (0, 0);
    for part in track.split(',') {
        let mut words = part.split_whitespace();
        let (word, count) = (words.next()?, words.next()?.parse().ok()?);
        match word {
            "ahead" => ahead = count,
            "behind" => behind = count,
            _ => return None,
        }
    }
    Some((ahead, behind))
}

/// Ahead/behind of every local branch that has an upstream, from one `git for-each-ref` call.
/// Git uses the commit-graph when there is one, and a single process replaces one history walk
/// per branch. `None` when git fails or prints something unexpected.
fn tracking_counts_cli(path: &str) -> Option<HashMap<String, (u32, u32)>> {
    let out = cli::run_git_env(
        path,
        &[
            "for-each-ref",
            "--format=%(refname:lstrip=2)%09%(upstream:track,nobracket)",
            "refs/heads",
        ],
        None,
        &[("LC_ALL", "C"), ("LANGUAGE", "C")],
    )
    .ok()?;
    let mut map = HashMap::new();
    for line in out.lines() {
        let (name, track) = line.split_once('\t').unwrap_or((line, ""));
        map.insert(name.to_string(), parse_track(track)?);
    }
    Some(map)
}

fn local_branches(repo: &Repository, path: &str) -> AppResult<Vec<LocalBranch>> {
    struct Pending {
        name: String,
        oid: Oid,
        is_head: bool,
        upstream: Option<(String, Oid)>,
    }
    let mut pending = Vec::new();
    for entry in repo.branches(Some(BranchType::Local))? {
        let (branch, _) = entry?;
        let Some(name) = branch.name()?.map(str::to_string) else {
            continue;
        };
        let Some(oid) = branch.get().target() else {
            continue;
        };
        let upstream = match branch.upstream() {
            Ok(up) => match (up.name()?.map(str::to_string), up.get().target()) {
                (Some(n), Some(t)) => Some((n, t)),
                _ => None,
            },
            Err(_) => None,
        };
        pending.push(Pending {
            name,
            oid,
            is_head: branch.is_head(),
            upstream,
        });
    }

    let key_of = |p: &Pending, up: Oid| (path.to_string(), p.oid, up);
    let mut counts: HashMap<String, (u32, u32)> = HashMap::new();
    let mut missing = false;
    {
        let cache = count_cache().lock().unwrap_or_else(|e| e.into_inner());
        for p in &pending {
            if let Some((_, up)) = &p.upstream {
                match cache.get(&key_of(p, *up)) {
                    Some(c) => {
                        counts.insert(p.name.clone(), *c);
                    }
                    None if p.oid == *up => {
                        counts.insert(p.name.clone(), (0, 0));
                    }
                    None => missing = true,
                }
            }
        }
    }
    if missing {
        // One git process per call only pays off with a commit-graph (generation numbers);
        // without one libgit2's per-branch walk is as fast and avoids the process spawn.
        let cli_counts = crate::git::graph::has_commit_graph(repo)
            .then(|| tracking_counts_cli(path))
            .flatten();
        let mut cache = count_cache().lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() > CACHE_LIMIT {
            cache.clear();
        }
        for p in &pending {
            let Some((_, up)) = &p.upstream else { continue };
            if counts.contains_key(&p.name) {
                continue;
            }
            let found = cli_counts
                .as_ref()
                .and_then(|m| m.get(&p.name).copied())
                .or_else(|| {
                    repo.graph_ahead_behind(p.oid, *up)
                        .ok()
                        .map(|(a, b)| (a as u32, b as u32))
                });
            if let Some(c) = found {
                cache.insert(key_of(p, *up), c);
                counts.insert(p.name.clone(), c);
            }
        }
    }

    let mut out: Vec<LocalBranch> = pending
        .into_iter()
        .map(|p| {
            let (ahead, behind) = counts.get(&p.name).copied().unwrap_or((0, 0));
            LocalBranch {
                sha: p.oid.to_string(),
                is_head: p.is_head,
                upstream: p.upstream.map(|(n, _)| n),
                name: p.name,
                ahead,
                behind,
            }
        })
        .collect();
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(out)
}

fn remote_branches(repo: &Repository) -> AppResult<Vec<RemoteBranch>> {
    let mut out = Vec::new();
    for entry in repo.branches(Some(BranchType::Remote))? {
        let (branch, _) = entry?;
        let Some(full_name) = branch.name()?.map(str::to_string) else {
            continue;
        };
        let Some((remote, name)) = full_name.split_once('/') else {
            continue;
        };
        if name == "HEAD" {
            continue;
        }
        let Some(oid) = branch.get().target() else {
            continue;
        };
        out.push(RemoteBranch {
            remote: remote.to_string(),
            name: name.to_string(),
            sha: oid.to_string(),
            full_name,
        });
    }
    out.sort_by(|a, b| {
        natural_cmp(&a.remote, &b.remote).then_with(|| natural_cmp(&a.name, &b.name))
    });
    Ok(out)
}

fn tags(repo: &Repository) -> AppResult<Vec<Tag>> {
    let mut out = Vec::new();
    for reference in repo.references_glob("refs/tags/*")? {
        let reference = reference?;
        let Some(name) = reference
            .name()
            .ok()
            .and_then(|n| n.strip_prefix("refs/tags/"))
        else {
            continue;
        };
        // Tags pointing at non-commit objects (trees, blobs) are skipped.
        let Ok(commit) = reference.peel_to_commit() else {
            continue;
        };
        out.push(Tag {
            name: name.to_string(),
            sha: commit.id().to_string(),
        });
    }
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(out)
}

fn stashes(repo: &mut Repository) -> AppResult<Vec<Stash>> {
    let mut out: Vec<(usize, String, Oid)> = Vec::new();
    repo.stash_foreach(|index, message, oid| {
        out.push((index, message.to_string(), *oid));
        true
    })?;
    Ok(out
        .into_iter()
        .map(|(index, message, oid)| Stash {
            index,
            message,
            sha: oid.to_string(),
        })
        .collect())
}

/// Reads all refs of the repository at `path`.
pub fn list_refs(path: &str) -> AppResult<RefsInfo> {
    crate::diag::timed("list_refs", path, || {
        let mut repo = Repository::open(path)?;
        Ok(RefsInfo {
            local: local_branches(&repo, path)?,
            remotes: remote_branches(&repo)?,
            tags: tags(&repo)?,
            stashes: stashes(&mut repo)?,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;

    #[test]
    fn natural_sort_orders_numbers_and_case() {
        let mut v = vec!["v10", "v2", "Alpha", "beta", "v1"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["Alpha", "beta", "v1", "v2", "v10"]);
    }

    #[test]
    fn lists_all_categories() {
        let mut fx = Fixture::new();
        let c1 = fx.commit("a.txt", "one", "first");
        fx.branch("feature/b", c1);
        fx.branch("alpha", c1);
        fx.lightweight_tag("v10", c1);
        fx.annotated_tag("v2", c1);
        fx.remote_ref("origin", "main", c1);
        fx.remote_ref("origin", "dev", c1);
        fx.remote_ref("origin", "HEAD", c1);
        fx.remote_ref("upstream", "main", c1);
        fx.stash("a.txt", "wip");

        let refs = list_refs(fx.path_str()).unwrap();

        let locals: Vec<_> = refs.local.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(locals, vec!["alpha", "feature/b", "main"]);
        assert!(
            refs.local
                .iter()
                .find(|b| b.name == "main")
                .unwrap()
                .is_head
        );
        assert!(
            !refs
                .local
                .iter()
                .find(|b| b.name == "alpha")
                .unwrap()
                .is_head
        );

        let remotes: Vec<_> = refs.remotes.iter().map(|r| r.full_name.as_str()).collect();
        assert_eq!(remotes, vec!["origin/dev", "origin/main", "upstream/main"]);
        assert_eq!(refs.remotes[0].remote, "origin");
        assert_eq!(refs.remotes[0].name, "dev");

        let tags: Vec<_> = refs.tags.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(tags, vec!["v2", "v10"]);
        // Annotated tag is peeled to the commit.
        assert!(refs.tags.iter().all(|t| t.sha == c1.to_string()));

        assert_eq!(refs.stashes.len(), 1);
        assert_eq!(refs.stashes[0].index, 0);
        assert!(refs.stashes[0].message.contains("wip"));
    }

    #[test]
    fn computes_ahead_behind_against_upstream() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "one", "first");
        // origin/main stays at c1 while main moves two commits ahead.
        fx.remote_ref("origin", "main", c1);
        fx.commit("a.txt", "two", "second");
        fx.commit("a.txt", "three", "third");
        fx.repo
            .remote("origin", "https://example.com/x.git")
            .unwrap();
        let mut cfg = fx.repo.config().unwrap();
        cfg.set_str("branch.main.remote", "origin").unwrap();
        cfg.set_str("branch.main.merge", "refs/heads/main").unwrap();

        let refs = list_refs(fx.path_str()).unwrap();
        let main = &refs.local[0];
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));
        assert_eq!((main.ahead, main.behind), (2, 0));

        // Move the remote to a diverging commit: 2 ahead, 1 behind.
        fx.repo.set_head_detached(c1).unwrap();
        let other = fx.commit("b.txt", "x", "diverge");
        fx.remote_ref("origin", "main", other);
        let refs = list_refs(fx.path_str()).unwrap();
        let main = refs.local.iter().find(|b| b.name == "main").unwrap();
        assert_eq!((main.ahead, main.behind), (2, 1));
    }

    #[test]
    fn parses_track_values() {
        assert_eq!(parse_track(""), Some((0, 0)));
        assert_eq!(parse_track("gone"), Some((0, 0)));
        assert_eq!(parse_track("ahead 2"), Some((2, 0)));
        assert_eq!(parse_track("behind 13"), Some((0, 13)));
        assert_eq!(parse_track("ahead 2, behind 1"), Some((2, 1)));
        assert_eq!(parse_track("voraus 2"), None);
    }

    #[test]
    fn many_branches_far_behind_upstream() {
        let fx = Fixture::new();
        let base = fx.commit("a.txt", "0", "base");
        let mut cfg = fx.repo.config().unwrap();
        fx.repo
            .remote("origin", "https://example.com/x.git")
            .unwrap();
        for i in 0..3 {
            fx.branch(&format!("b{i}"), base);
            cfg.set_str(&format!("branch.b{i}.remote"), "origin")
                .unwrap();
            cfg.set_str(&format!("branch.b{i}.merge"), &format!("refs/heads/b{i}"))
                .unwrap();
        }
        // The remote moves 5 commits ahead of every local branch.
        let mut tip = base;
        for i in 0..5 {
            tip = fx.commit("a.txt", &format!("n{i}"), "remote work");
        }
        for i in 0..3 {
            fx.remote_ref("origin", &format!("b{i}"), tip);
        }
        let refs = list_refs(fx.path_str()).unwrap();
        for i in 0..3 {
            let b = refs
                .local
                .iter()
                .find(|b| b.name == format!("b{i}"))
                .unwrap();
            assert_eq!((b.ahead, b.behind), (0, 5), "branch b{i}");
        }
        // A second read is served from the cache with the same answer.
        let again = list_refs(fx.path_str()).unwrap();
        assert_eq!(refs, again);
    }

    #[test]
    fn branch_without_upstream_has_zero_counts() {
        let fx = Fixture::new();
        fx.commit("a.txt", "one", "first");
        let refs = list_refs(fx.path_str()).unwrap();
        assert_eq!(refs.local[0].upstream, None);
        assert_eq!((refs.local[0].ahead, refs.local[0].behind), (0, 0));
    }

    #[test]
    fn empty_repo_has_no_refs() {
        let fx = Fixture::new();
        assert_eq!(list_refs(fx.path_str()).unwrap(), RefsInfo::default());
    }
}
