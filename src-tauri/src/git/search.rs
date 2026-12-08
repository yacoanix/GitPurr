//! Commit search over the cached graph order.

use git2::Repository;

use crate::error::AppResult;
use crate::git::graph::{Graph, lossy, oid_has_prefix};

/// Default maximum number of results.
pub const DEFAULT_LIMIT: usize = 500;

/// True for queries that can be a sha prefix (hex, at least 4 chars).
fn is_sha_query(query: &str) -> bool {
    query.len() >= 4 && query.len() <= 40 && query.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Row indices (graph order) whose summary, author name/email or sha prefix match `query`.
pub fn search_commits(graph: &Graph, path: &str, query: &str, limit: usize) -> AppResult<Vec<u32>> {
    let query = query.trim();
    if query.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let needle = query.to_lowercase();
    let sha_query = is_sha_query(query);
    let repo = Repository::open(path)?;
    let mut out = Vec::new();
    for (i, oid) in graph.ids().iter().enumerate() {
        let matched = (sha_query && oid_has_prefix(oid, query)) || {
            let commit = repo.find_commit(*oid)?;
            let author = commit.author();
            lossy(commit.summary_bytes().unwrap_or_default())
                .to_lowercase()
                .contains(&needle)
                || lossy(author.name_bytes()).to_lowercase().contains(&needle)
                || lossy(author.email_bytes()).to_lowercase().contains(&needle)
        };
        if matched {
            out.push(i as u32);
            if out.len() >= limit {
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::graph::{GraphCache, build_graph};
    use crate::git::test_utils::Fixture;
    use std::sync::Arc;

    #[test]
    fn matches_message_author_and_sha_prefix() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1", "Fix Parser bug");
        let second = fx.commit("a.txt", "2", "Add feature");
        fx.commit("a.txt", "3", "Refactor parser");
        let graph = build_graph(fx.path_str()).unwrap();
        let p = fx.path_str();

        // Newest first: "Refactor parser" is row 0, "Fix Parser bug" row 2.
        assert_eq!(search_commits(&graph, p, "PARSER", 10).unwrap(), vec![0, 2]);
        assert_eq!(
            search_commits(&graph, p, "tester@", 10).unwrap(),
            vec![0, 1, 2]
        );
        assert_eq!(search_commits(&graph, p, "tester", 2).unwrap(), vec![0, 1]);
        let prefix = &second.to_string()[..8];
        assert_eq!(search_commits(&graph, p, prefix, 10).unwrap(), vec![1]);
        assert!(search_commits(&graph, p, "zzzz", 10).unwrap().is_empty());
        assert!(search_commits(&graph, p, "  ", 10).unwrap().is_empty());
    }

    #[test]
    fn search_needs_a_loaded_graph() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1", "x");
        let cache = GraphCache::default();
        assert!(cache.get(fx.path_str()).is_err());
        cache.insert(fx.path_str(), Arc::new(build_graph(fx.path_str()).unwrap()));
        assert!(cache.get(fx.path_str()).is_ok());
    }
}
