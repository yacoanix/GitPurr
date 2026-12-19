//! Benchmark-style tests against a real, large repository (not part of the shipped app).
//!
//! ```text
//! GITPURR_BENCH_REPO=/path/to/big/repo cargo test --release bench_ -- --ignored --nocapture
//! ```
//!
//! Every test prints `bench <name>: <ms>`; none asserts on timings.

use std::time::Instant;

use crate::git::graph::{GraphFilter, build_graph_filtered};
use crate::git::{diff, history, refs, repo, search, status};

fn bench_repo() -> Option<String> {
    std::env::var("GITPURR_BENCH_REPO").ok()
}

fn time<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    println!(
        "bench {name}: {:.1} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    out
}

#[test]
#[ignore]
fn bench_large_repo() {
    let Some(path) = bench_repo() else {
        println!("GITPURR_BENCH_REPO not set, skipping");
        return;
    };
    let path = path.as_str();
    // Same as the app (`lib.rs`).
    git2::opts::strict_hash_verification(false);

    time("open_repo", || repo::open_repo(path).unwrap());
    time("list_refs", || refs::list_refs(path).unwrap());
    time("status", || status::get_status(path).unwrap());

    // Graph: revwalk + layout for every commit (what `load_graph` does).
    let graph = time("build_graph (all commits)", || {
        build_graph_filtered(path, &GraphFilter::default()).unwrap()
    });
    let total = graph.ids().len();
    time("preview first page (200, needs commit-graph)", || {
        crate::git::graph::build_graph_preview(path, &GraphFilter::default(), 200).unwrap()
    });
    println!("bench commits: {total}");
    time("meta", || graph.meta());
    time("rows page 0 (200)", || graph.rows(path, 0, 200).unwrap());
    time("rows page deep (200)", || {
        graph.rows(path, total / 2, 200).unwrap()
    });
    time("rows page last (200)", || {
        graph.rows(path, total.saturating_sub(200), 200).unwrap()
    });
    let last = graph.ids()[total - 1].to_string();
    time("find_commit_row (oldest commit)", || graph.find_row(&last));

    // Search: common term hits the limit early, a rare one scans everything.
    time("search 'fix' (limit 500)", || {
        search::search_commits(&graph, path, "fix", 500).unwrap()
    });
    time("search rare term (full scan)", || {
        search::search_commits(&graph, path, "zzzqqq-not-there", 500).unwrap()
    });
    time("search author (full scan)", || {
        search::search_commits(&graph, path, "junio", 100_000).unwrap()
    });

    // History and blame of a busy file.
    let file = std::env::var("GITPURR_BENCH_FILE").unwrap_or_else(|_| "Makefile".to_string());
    let page = time("file_history first page", || {
        history::file_history(path, &file, None, 0, None, 50).unwrap()
    });
    println!(
        "bench   entries={} scanned={}",
        page.entries.len(),
        page.scanned
    );
    let deep = time("file_history deep page", || {
        history::file_history(
            path,
            &file,
            None,
            page.scanned as usize,
            Some(&page.next_path),
            50,
        )
        .unwrap()
    });
    println!(
        "bench   entries={} scanned={}",
        deep.entries.len(),
        deep.scanned
    );
    let blame = time("blame_file", || {
        history::blame_file(path, &file, None).unwrap()
    });
    println!(
        "bench   lines={} hunks={}",
        blame.lines.len(),
        blame.hunks.len()
    );

    // Commit detail of the first (newest) commit and of a large one.
    let head = graph.ids()[0].to_string();
    time("commit_detail (head)", || {
        diff::commit_detail(path, &head).unwrap()
    });
}

/// Status of a dirty working tree: thousands of untracked files and modified tracked files.
/// Creates and removes `__gitpurr_bench__` inside the repository.
#[test]
#[ignore]
fn bench_status_dirty() {
    let Some(path) = bench_repo() else { return };
    let dir = std::path::Path::new(&path).join("__gitpurr_bench__");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..5000 {
        let sub = dir.join(format!("d{}", i % 50));
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join(format!("f{i}.txt")), format!("line {i}\nsecond\n")).unwrap();
    }
    // Modify tracked files too.
    let tracked: Vec<_> = std::fs::read_dir(&path)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "c"))
        .take(300)
        .collect();
    let originals: Vec<_> = tracked
        .iter()
        .map(|e| std::fs::read(e.path()).unwrap())
        .collect();
    for e in &tracked {
        let mut data = std::fs::read(e.path()).unwrap();
        data.extend_from_slice(b"\n/* bench */\n");
        std::fs::write(e.path(), data).unwrap();
    }
    let st = time("status (5000 untracked + 300 modified)", || {
        status::get_status(&path).unwrap()
    });
    println!(
        "bench   unstaged={} untracked={}",
        st.unstaged.len(),
        st.untracked_count
    );
    // Where the time goes: building the diff versus generating one patch per delta.
    let repo = git2::Repository::open(&path).unwrap();
    let d = time("  unstaged_diff only", || {
        status::unstaged_diff(&repo, 0, None).unwrap()
    });
    let (mut untracked_ms, mut tracked_ms) = (0.0, 0.0);
    let (mut n_untracked, mut n_tracked) = (0, 0);
    for idx in 0..d.deltas().len() {
        let untracked = d.get_delta(idx).unwrap().status() == git2::Delta::Untracked;
        if (untracked && n_untracked >= 100) || (!untracked && n_tracked >= 100) {
            continue;
        }
        if untracked {
            n_untracked += 1;
        } else {
            n_tracked += 1;
        }
        let start = Instant::now();
        if let Some(p) = git2::Patch::from_diff(&d, idx).unwrap() {
            let _ = p.line_stats().unwrap();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if untracked {
            untracked_ms += ms;
        } else {
            tracked_ms += ms;
        }
    }
    println!(
        "bench   patches: {n_untracked} untracked {untracked_ms:.0} ms, {n_tracked} tracked {tracked_ms:.0} ms"
    );
    time("  staged_diff only", || {
        status::staged_diff(&repo, 0).unwrap()
    });
    for (e, data) in tracked.iter().zip(originals) {
        std::fs::write(e.path(), data).unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Breakdown of the graph build: revwalk and commit parsing.
#[test]
#[ignore]
fn bench_graph_parts() {
    let Some(path) = bench_repo() else { return };
    let repo = git2::Repository::open(&path).unwrap();
    let mut tips = Vec::new();
    for r in repo.references().unwrap().flatten() {
        if let Ok(c) = r.peel_to_commit() {
            tips.push(c.id());
        }
    }
    println!("bench tips: {}", tips.len());
    for (name, sort) in [
        (
            "topo|time (verifying hashes)",
            git2::Sort::TOPOLOGICAL | git2::Sort::TIME,
        ),
        (
            "topo|time (no hash check)",
            git2::Sort::TOPOLOGICAL | git2::Sort::TIME,
        ),
        ("none (no hash check)", git2::Sort::NONE),
    ] {
        if name.contains("no hash") {
            git2::opts::strict_hash_verification(false);
        }
        let order: Vec<git2::Oid> = time(&format!("revwalk {name}"), || {
            let mut walk = repo.revwalk().unwrap();
            walk.set_sorting(sort).unwrap();
            for t in &tips {
                walk.push(*t).unwrap();
            }
            walk.collect::<Result<_, _>>().unwrap()
        });
        if name.starts_with("topo|time (verifying") {
            time("find_commit + parent_count for all", || {
                let mut n = 0usize;
                for oid in &order {
                    n += repo.find_commit(*oid).unwrap().parent_count();
                }
                n
            });
        }
    }
}

/// Files touched by the largest commit found among the newest 20k, to exercise
/// the commit detail on a commit touching many files.
#[test]
#[ignore]
fn bench_big_commit_detail() {
    let Some(path) = bench_repo() else { return };
    let repo = git2::Repository::open(&path).unwrap();
    // A commit with thousands of files: the root-adjacent import commits are typical.
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    let mut best = (0usize, String::new());
    for oid in walk.take(3000).flatten() {
        let c = repo.find_commit(oid).unwrap();
        if c.parent_count() != 1 {
            continue;
        }
        let d = repo
            .diff_tree_to_tree(
                Some(&c.parent(0).unwrap().tree().unwrap()),
                Some(&c.tree().unwrap()),
                None,
            )
            .unwrap();
        let n = d.deltas().len();
        if n > best.0 {
            best = (n, oid.to_string());
        }
    }
    println!(
        "bench biggest commit in 3000: {} files ({})",
        best.0, best.1
    );
    time("commit_detail (biggest)", || {
        diff::commit_detail(&path, &best.1).unwrap()
    });

    // Where the time goes.
    let c = repo
        .find_commit(git2::Oid::from_str(&best.1).unwrap())
        .unwrap();
    let (old, new) = (c.parent(0).unwrap().tree().unwrap(), c.tree().unwrap());
    let mut opts = git2::DiffOptions::new();
    opts.context_lines(0);
    let mut d = time("  diff_tree_to_tree", || {
        repo.diff_tree_to_tree(Some(&old), Some(&new), Some(&mut opts))
            .unwrap()
    });
    time("  find_similar(renames)", || {
        let mut find = git2::DiffFindOptions::new();
        find.renames(true);
        d.find_similar(Some(&mut find)).unwrap();
    });
    time("  Patch::from_diff + line_stats", || {
        for idx in 0..d.deltas().len() {
            if let Some(p) = git2::Patch::from_diff(&d, idx).unwrap() {
                let _ = p.line_stats().unwrap();
            }
        }
    });
    time("  diff.stats()", || d.stats().unwrap());
    time("  Patch::from_blobs + line_stats", || {
        let mut o = git2::DiffOptions::new();
        o.context_lines(0);
        let (mut a, mut r) = (0, 0);
        for delta in d.deltas() {
            let old = (!delta.old_file().id().is_zero())
                .then(|| repo.find_blob(delta.old_file().id()).ok())
                .flatten();
            let new = (!delta.new_file().id().is_zero())
                .then(|| repo.find_blob(delta.new_file().id()).ok())
                .flatten();
            let ob = old.as_ref().map_or(&[][..], |b| b.content());
            let nb = new.as_ref().map_or(&[][..], |b| b.content());
            if let Ok(p) = git2::Patch::from_buffers(ob, None, nb, None, Some(&mut o)) {
                let (_, x, y) = p.line_stats().unwrap();
                a += x;
                r += y;
            }
        }
        (a, r)
    });
}

#[test]
#[ignore]
fn bench_graph_phases() {
    use git2::{Oid, Repository, Sort};
    let Some(path) = bench_repo() else {
        return;
    };
    git2::opts::strict_hash_verification(false);
    let repo = Repository::open(&path).unwrap();
    let tips: Vec<Oid> = repo
        .references()
        .unwrap()
        .filter_map(|r| r.ok()?.peel_to_commit().ok().map(|c| c.id()))
        .collect();
    println!("bench tips: {}", tips.len());
    time("fingerprint", || {
        crate::git::graph::fingerprint(&path, &GraphFilter::default()).unwrap()
    });
    for (name, sort) in [
        ("topo|time", Sort::TOPOLOGICAL | Sort::TIME),
        ("time", Sort::TIME),
        ("none", Sort::NONE),
    ] {
        let order: Vec<Oid> = time(&format!("revwalk {name}"), || {
            let mut walk = repo.revwalk().unwrap();
            walk.set_sorting(sort).unwrap();
            for t in &tips {
                walk.push(*t).unwrap();
            }
            walk.collect::<Result<_, _>>().unwrap()
        });
        if name == "topo|time" {
            time("find_commit parents (all)", || {
                let mut n = 0usize;
                for o in &order {
                    n += repo.find_commit(*o).unwrap().parent_count();
                }
                n
            });
        }
    }
}

/// 50 local branches at the root commit whose upstreams sit `COMMITS` commits ahead: the shape
/// of a long-neglected clone right after a fetch. Compares the former libgit2 loop (one history
/// walk per branch) with `list_refs`.
///
/// ```text
/// cargo test --release bench_far_behind -- --ignored --nocapture
/// ```
#[test]
#[ignore]
fn bench_far_behind_upstreams() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    const COMMITS: usize = 5_000;
    const BRANCHES: usize = 50;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap().to_string();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&path)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q", "-b", "main"]);
    let mut stream = String::new();
    for i in 0..COMMITS {
        stream.push_str(&format!(
            "commit refs/heads/main\nmark :{}\ncommitter T <t@x> {} +0000\ndata 1\nx\n",
            i + 1,
            1_600_000_000 + i
        ));
        if i > 0 {
            stream.push_str(&format!("from :{i}\n"));
        }
        stream.push('\n');
    }
    let mut child = Command::new("git")
        .current_dir(&path)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    git(&["remote", "add", "origin", "https://example.com/x.git"]);
    let root = String::from_utf8(
        Command::new("git")
            .current_dir(&path)
            .args(["rev-list", "--max-parents=0", "main"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();
    let tip = String::from_utf8(
        Command::new("git")
            .current_dir(&path)
            .args(["rev-parse", "main"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();
    for b in 0..BRANCHES {
        git(&["update-ref", &format!("refs/heads/b{b}"), &root]);
        git(&["update-ref", &format!("refs/remotes/origin/b{b}"), &tip]);
        git(&["config", &format!("branch.b{b}.remote"), "origin"]);
        git(&[
            "config",
            &format!("branch.b{b}.merge"),
            &format!("refs/heads/b{b}"),
        ]);
    }
    let repo = git2::Repository::open(&path).unwrap();
    time("old: libgit2 graph_ahead_behind x branches", || {
        for b in 0..BRANCHES {
            let l = repo.refname_to_id(&format!("refs/heads/b{b}")).unwrap();
            let r = repo
                .refname_to_id(&format!("refs/remotes/origin/b{b}"))
                .unwrap();
            repo.graph_ahead_behind(l, r).unwrap();
        }
    });
    time("new: list_refs (cold, no commit-graph)", || {
        refs::list_refs(&path).unwrap()
    });
    time("new: list_refs (cached)", || {
        refs::list_refs(&path).unwrap()
    });
    git(&["commit-graph", "write", "--reachable"]);
    println!("-- with a commit-graph --");
    time("old: libgit2 graph_ahead_behind x branches", || {
        for b in 0..BRANCHES {
            let l = repo.refname_to_id(&format!("refs/heads/b{b}")).unwrap();
            let r = repo
                .refname_to_id(&format!("refs/remotes/origin/b{b}"))
                .unwrap();
            repo.graph_ahead_behind(l, r).unwrap();
        }
    });
    // A different spelling of the path misses the in-process cache.
    let other = format!("{path}/");
    time("new: list_refs (cold, git for-each-ref)", || {
        refs::list_refs(&other).unwrap()
    });
    time("graph: build_graph_filtered", || {
        build_graph_filtered(&path, &GraphFilter::default()).unwrap()
    });
}
