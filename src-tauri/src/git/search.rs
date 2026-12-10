//! Commit search over the cached graph order.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

use git2::Repository;

use crate::error::{AppError, AppResult};
use crate::git::graph::{Graph, lossy, oid_has_prefix};

/// Default maximum number of results.
pub const DEFAULT_LIMIT: usize = 500;

/// Graphs with fewer commits are searched on the calling thread.
const PARALLEL_MIN: usize = 8192;
/// Rows per unit of work handed to a search thread.
const CHUNK: usize = 2048;

/// Commits scanned between two checks for a newer search request.
const CANCEL_CHECK_EVERY: usize = 256;

/// True for queries that can be a sha prefix (hex, at least 4 chars).
fn is_sha_query(query: &str) -> bool {
    query.len() >= 4 && query.len() <= 40 && query.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Case-insensitive substring test over raw bytes, without allocating.
enum Needle {
    /// ASCII query, lowercased: compared byte-wise with ASCII case folding.
    Ascii(Vec<u8>),
    /// Query with non-ASCII characters: needs full Unicode lowercasing.
    Unicode(String),
}

impl Needle {
    fn new(query: &str) -> Self {
        if query.is_ascii() {
            Needle::Ascii(query.to_ascii_lowercase().into_bytes())
        } else {
            Needle::Unicode(query.to_lowercase())
        }
    }

    fn found_in(&self, haystack: &[u8]) -> bool {
        match self {
            Needle::Ascii(needle) => contains_ascii_ci(haystack, needle),
            Needle::Unicode(needle) => lossy(haystack).to_lowercase().contains(needle.as_str()),
        }
    }
}

/// `needle` must already be ASCII lowercase and non-empty.
fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    let Some((&first, rest)) = needle.split_first() else {
        return true;
    };
    if haystack.len() < needle.len() {
        return false;
    }
    let last_start = haystack.len() - needle.len();
    (0..=last_start).any(|i| {
        haystack[i].to_ascii_lowercase() == first
            && haystack[i + 1..i + needle.len()]
                .iter()
                .zip(rest)
                .all(|(h, n)| h.to_ascii_lowercase() == *n)
    })
}

/// Row indices (graph order) whose summary, author name/email or sha prefix match `query`.
///
/// A newer search on the same graph cancels this one: it stops early and returns what it
/// found so far (the caller discards stale results).
pub fn search_commits(graph: &Graph, path: &str, query: &str, limit: usize) -> AppResult<Vec<u32>> {
    search_with(graph, path, query, limit, PARALLEL_MIN, CHUNK)
}

/// [`search_commits`] with explicit tuning (graphs below `parallel_min` rows run on one
/// thread; `chunk` rows per unit of parallel work).
fn search_with(
    graph: &Graph,
    path: &str,
    query: &str,
    limit: usize,
    parallel_min: usize,
    chunk_rows: usize,
) -> AppResult<Vec<u32>> {
    let query = query.trim();
    if query.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let ticket = graph.begin_search();
    let matcher = Matcher {
        needle: Needle::new(query),
        sha_prefix: is_sha_query(query).then_some(query),
    };
    let ids = graph.ids();
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    if ids.len() < parallel_min || workers < 2 {
        let repo = Repository::open(path)?;
        let (_, hits) = scan_chunk(&repo, graph, ticket, &matcher, 0..ids.len(), limit)?;
        return Ok(hits);
    }

    // Parsing commits dominates, so chunks are scanned by several threads. Chunks are claimed
    // in order and only stop being claimed once enough matches exist, so every chunk before
    // the last claimed one is complete and the first `limit` hits are exact.
    let chunks = ids.len().div_ceil(chunk_rows);
    let next = AtomicUsize::new(0);
    let found = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Vec<u32>)>> = Mutex::new(Vec::new());
    let failure: Mutex<Option<AppError>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let repo = match Repository::open(path) {
                    Ok(repo) => repo,
                    Err(e) => {
                        *failure.lock().unwrap() = Some(e.into());
                        return;
                    }
                };
                loop {
                    let chunk = next.fetch_add(1, AtomicOrdering::SeqCst);
                    if chunk >= chunks
                        || found.load(AtomicOrdering::SeqCst) >= limit
                        || graph.search_cancelled(ticket)
                    {
                        return;
                    }
                    let range = chunk * chunk_rows..((chunk + 1) * chunk_rows).min(ids.len());
                    match scan_chunk(&repo, graph, ticket, &matcher, range, limit) {
                        Ok((_, hits)) => {
                            found.fetch_add(hits.len(), AtomicOrdering::SeqCst);
                            results.lock().unwrap().push((chunk, hits));
                        }
                        Err(e) => {
                            *failure.lock().unwrap() = Some(e);
                            return;
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(e);
    }
    let mut parts = results.into_inner().unwrap();
    parts.sort_by_key(|(chunk, _)| *chunk);
    let mut out: Vec<u32> = parts.into_iter().flat_map(|(_, hits)| hits).collect();
    out.truncate(limit);
    Ok(out)
}

struct Matcher<'a> {
    needle: Needle,
    sha_prefix: Option<&'a str>,
}

/// Scans the rows in `range`; returns whether it ran to the end and the matching rows.
fn scan_chunk(
    repo: &Repository,
    graph: &Graph,
    ticket: u64,
    matcher: &Matcher<'_>,
    range: std::ops::Range<usize>,
    limit: usize,
) -> AppResult<(bool, Vec<u32>)> {
    let mut out = Vec::new();
    for i in range {
        if i % CANCEL_CHECK_EVERY == 0 && graph.search_cancelled(ticket) {
            return Ok((false, out));
        }
        let oid = graph.ids()[i];
        let matched = matcher
            .sha_prefix
            .is_some_and(|prefix| oid_has_prefix(&oid, prefix))
            || {
                let commit = repo.find_commit(oid)?;
                let author = commit.author();
                matcher
                    .needle
                    .found_in(commit.summary_bytes().unwrap_or_default())
                    || matcher.needle.found_in(author.name_bytes())
                    || matcher.needle.found_in(author.email_bytes())
            };
        if matched {
            out.push(i as u32);
            if out.len() >= limit {
                return Ok((false, out));
            }
        }
    }
    Ok((true, out))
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
    fn parallel_scan_matches_the_sequential_one_in_order() {
        let fx = Fixture::new();
        for i in 0..40 {
            let msg = if i % 3 == 0 { "fix thing" } else { "other" };
            fx.commit("a.txt", &i.to_string(), &format!("{msg} {i}"));
        }
        let graph = build_graph(fx.path_str()).unwrap();
        let p = fx.path_str();
        let sequential = search_with(&graph, p, "fix", 1000, usize::MAX, 4).unwrap();
        assert_eq!(sequential.len(), 14);
        // Tiny chunks force several threads over several chunks.
        for chunk in [1, 3, 4, 7] {
            assert_eq!(
                search_with(&graph, p, "fix", 1000, 2, chunk).unwrap(),
                sequential,
                "chunk {chunk}"
            );
            assert_eq!(
                search_with(&graph, p, "fix", 5, 2, chunk).unwrap(),
                sequential[..5],
                "limited, chunk {chunk}"
            );
        }
        assert!(search_with(&graph, p, "zzzz", 10, 2, 3).unwrap().is_empty());
    }

    #[test]
    fn matches_non_ascii_queries_case_insensitively() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1", "Corrige ERROR de ÑANDÚ");
        fx.commit("a.txt", "2", "other");
        let graph = build_graph(fx.path_str()).unwrap();
        let p = fx.path_str();
        assert_eq!(search_commits(&graph, p, "ñandú", 10).unwrap(), vec![1]);
        assert_eq!(search_commits(&graph, p, "error de", 10).unwrap(), vec![1]);
    }

    #[test]
    fn ascii_matcher_folds_case_and_handles_edges() {
        assert!(contains_ascii_ci(b"Hello World", b"o w"));
        assert!(contains_ascii_ci(b"Hello", b"hello"));
        assert!(contains_ascii_ci(b"abc", b"c"));
        assert!(!contains_ascii_ci(b"abc", b"abcd"));
        assert!(!contains_ascii_ci(b"", b"a"));
        assert!(!contains_ascii_ci(b"abab", b"abb"));
    }

    #[test]
    fn newer_search_cancels_the_previous_one() {
        let fx = Fixture::new();
        for i in 0..3 {
            fx.commit("a.txt", &i.to_string(), "same");
        }
        let graph = build_graph(fx.path_str()).unwrap();
        let first = graph.begin_search();
        assert!(!graph.search_cancelled(first));
        let second = graph.begin_search();
        assert!(graph.search_cancelled(first));
        assert!(!graph.search_cancelled(second));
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
