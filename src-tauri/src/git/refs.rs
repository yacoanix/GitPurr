//! Listing branches, remote branches, tags and stashes.

use std::cmp::Ordering;

use git2::{BranchType, Oid, Repository};
use serde::Serialize;

use crate::error::AppResult;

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

fn local_branches(repo: &Repository) -> AppResult<Vec<LocalBranch>> {
    let mut out = Vec::new();
    for entry in repo.branches(Some(BranchType::Local))? {
        let (branch, _) = entry?;
        let Some(name) = branch.name()?.map(str::to_string) else {
            continue;
        };
        let Some(oid) = branch.get().target() else {
            continue;
        };
        let (mut upstream_name, mut ahead, mut behind) = (None, 0, 0);
        if let Ok(upstream) = branch.upstream() {
            upstream_name = upstream.name()?.map(str::to_string);
            if let Some(up_oid) = upstream.get().target()
                && let Ok((a, b)) = repo.graph_ahead_behind(oid, up_oid)
            {
                ahead = a as u32;
                behind = b as u32;
            }
        }
        out.push(LocalBranch {
            name,
            sha: oid.to_string(),
            is_head: branch.is_head(),
            upstream: upstream_name,
            ahead,
            behind,
        });
    }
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
    let mut repo = Repository::open(path)?;
    Ok(RefsInfo {
        local: local_branches(&repo)?,
        remotes: remote_branches(&repo)?,
        tags: tags(&repo)?,
        stashes: stashes(&mut repo)?,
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
