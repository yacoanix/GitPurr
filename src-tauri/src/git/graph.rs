//! Commit graph: history walk, lane layout and paged rows for the frontend.
//!
//! # Data format
//!
//! Every commit row carries a [`GraphRow`] with the column of its node and the
//! `lines` drawn in the band **below** the node, i.e. between this row's node
//! center and the next row's node center. A line goes from column `from` (at the
//! top of the band, this row) to column `to` (at the bottom of the band, next
//! row). To draw the band **above** row `i` the frontend uses `rows[i - 1].lines`.
//! Lanes that converge into a node end at that node: they appear as lines in the
//! band above it whose `to` equals the node's column.
//!
//! ```text
//! M (merge of A and B)   col 0   lines: {0->0 c0}, {0->1 c1 merge}
//! A                      col 0   lines: {0->0 c0}, {1->1 c1}
//! B                      col 1   lines: {0->0 c0}, {1->0 c1}
//! R                      col 0   lines: (none)
//! ```

use std::cmp::Ordering;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex};

use git2::{Oid, Repository, Sort};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::git::cli;

/// Number of lane colors; the frontend maps them to `--lane-0..7`.
pub const LANE_COLORS: u8 = 8;

// ---------------------------------------------------------------------------
// Pure lane layout
// ---------------------------------------------------------------------------

/// One segment in the band between a row's node and the next row's node.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// Column at this row.
    pub from: u16,
    /// Column at the next row.
    pub to: u16,
    pub color: u8,
    /// True for the edge from a merge commit to a non-first parent.
    pub is_merge: bool,
}

/// Layout of one row as sent to the frontend.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphRow {
    pub column: u16,
    pub color: u8,
    /// Segments below the node. The band above row `i` is `rows[i - 1].lines`.
    pub lines: Vec<Line>,
}

/// Commits in walk order (children before parents) with their parents, stored
/// compactly in flat vectors.
pub struct LayoutInput<T> {
    ids: Vec<T>,
    parent_offsets: Vec<u32>,
    parents: Vec<T>,
}

impl<T: Copy> LayoutInput<T> {
    pub fn with_capacity(n: usize) -> Self {
        let mut parent_offsets = Vec::with_capacity(n + 1);
        parent_offsets.push(0);
        LayoutInput {
            ids: Vec::with_capacity(n),
            parent_offsets,
            parents: Vec::with_capacity(n + n / 8),
        }
    }

    pub fn push(&mut self, id: T, parents: &[T]) {
        self.ids.push(id);
        self.parents.extend_from_slice(parents);
        self.parent_offsets.push(self.parents.len() as u32);
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    fn parents_of(&self, i: usize) -> &[T] {
        &self.parents[self.parent_offsets[i] as usize..self.parent_offsets[i + 1] as usize]
    }
}

#[derive(Debug, Clone, Copy)]
struct RowLayout {
    column: u16,
    color: u8,
    line_end: u32,
}

/// Result of [`compute_layout`]: per-row node data plus all lines in one flat vector.
#[derive(Debug, Default)]
pub struct Layout {
    rows: Vec<RowLayout>,
    lines: Vec<Line>,
    pub max_columns: u16,
}

impl Layout {
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Lines of the band below row `i`.
    pub fn lines_of(&self, i: usize) -> &[Line] {
        let start = if i == 0 {
            0
        } else {
            self.rows[i - 1].line_end as usize
        };
        &self.lines[start..self.rows[i].line_end as usize]
    }

    #[cfg(test)]
    pub fn column_of(&self, i: usize) -> u16 {
        self.rows[i].column
    }

    #[cfg(test)]
    pub fn color_of(&self, i: usize) -> u8 {
        self.rows[i].color
    }

    pub fn graph_row(&self, i: usize) -> GraphRow {
        GraphRow {
            column: self.rows[i].column,
            color: self.rows[i].color,
            lines: self.lines_of(i).to_vec(),
        }
    }
}

type Lane<T> = Option<(T, u8)>;

/// First free slot, appending a new one when all are taken.
fn alloc_slot<T>(lanes: &mut Vec<Lane<T>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(slot) => slot,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

/// Next color in the cycle that differs from the neighbours of `slot`.
fn pick_color<T>(lanes: &[Lane<T>], slot: usize, next_color: &mut u8) -> u8 {
    let color_at = |s: Option<usize>| {
        s.and_then(|s| lanes.get(s))
            .and_then(|l| l.as_ref().map(|l| l.1))
    };
    let left = color_at(slot.checked_sub(1));
    let right = color_at(Some(slot + 1));
    let mut chosen = *next_color % LANE_COLORS;
    for k in 0..LANE_COLORS {
        let candidate = (*next_color + k) % LANE_COLORS;
        if Some(candidate) != left && Some(candidate) != right {
            chosen = candidate;
            break;
        }
    }
    *next_color = (chosen + 1) % LANE_COLORS;
    chosen
}

/// Computes lane columns, colors and per-band lines in O(n * lanes).
pub fn compute_layout<T: Copy + PartialEq>(input: &LayoutInput<T>) -> Layout {
    let n = input.len();
    let mut layout = Layout {
        rows: Vec::with_capacity(n),
        lines: Vec::with_capacity(n + n / 4),
        max_columns: 0,
    };
    // Lanes after the previous row: the commit each lane expects next and its color.
    let mut lanes: Vec<Lane<T>> = Vec::new();
    // Per slot: column of the previous row's node the lane starts from, and
    // whether it is a merge edge. Extra merge edges into already-existing lanes.
    let mut origin: Vec<u16> = Vec::new();
    let mut is_merge: Vec<bool> = Vec::new();
    let mut merge_targets: Vec<usize> = Vec::new();
    let mut new_extras: Vec<usize> = Vec::new();
    let mut prev_col: u16 = 0;
    let mut next_color: u8 = 0;

    for i in 0..n {
        let id = input.ids[i];
        let found = lanes
            .iter()
            .position(|l| matches!(l, Some((e, _)) if *e == id));

        // Close the band of the previous row now that this row's column is known.
        if i > 0 {
            let target = |expected: T, slot: usize| -> u16 {
                match found {
                    Some(c) if expected == id => c as u16,
                    _ => slot as u16,
                }
            };
            for (j, lane) in lanes.iter().enumerate() {
                if let Some((e, color)) = *lane {
                    layout.lines.push(Line {
                        from: origin[j],
                        to: target(e, j),
                        color,
                        is_merge: is_merge[j],
                    });
                }
            }
            for &k in &merge_targets {
                if let Some((e, color)) = lanes[k] {
                    layout.lines.push(Line {
                        from: prev_col,
                        to: target(e, k),
                        color,
                        is_merge: true,
                    });
                }
            }
            layout.rows[i - 1].line_end = layout.lines.len() as u32;
        }

        let col = match found {
            Some(c) => c,
            None => {
                let slot = alloc_slot(&mut lanes);
                let color = pick_color(&lanes, slot, &mut next_color);
                lanes[slot] = Some((id, color));
                slot
            }
        };
        let color = lanes[col].map_or(0, |l| l.1);
        // Other lanes expecting this commit converge here and end.
        for lane in lanes.iter_mut().skip(col + 1) {
            if matches!(lane, Some((e, _)) if *e == id) {
                *lane = None;
            }
        }

        let parents = input.parents_of(i);
        lanes[col] = parents.first().map(|&p| (p, color));
        merge_targets.clear();
        new_extras.clear();
        for (k, &p) in parents.iter().enumerate().skip(1) {
            if parents[..k].contains(&p) {
                continue;
            }
            if let Some(slot) = lanes
                .iter()
                .position(|l| matches!(l, Some((e, _)) if *e == p))
            {
                merge_targets.push(slot);
            } else {
                let slot = alloc_slot(&mut lanes);
                let c = pick_color(&lanes, slot, &mut next_color);
                lanes[slot] = Some((p, c));
                new_extras.push(slot);
            }
        }
        layout.max_columns = layout.max_columns.max(lanes.len() as u16);
        while matches!(lanes.last(), Some(None)) {
            lanes.pop();
        }
        origin.clear();
        origin.extend(0..lanes.len() as u16);
        is_merge.clear();
        is_merge.resize(lanes.len(), false);
        for &slot in &new_extras {
            origin[slot] = col as u16;
            is_merge[slot] = true;
        }
        prev_col = col as u16;
        layout.rows.push(RowLayout {
            column: col as u16,
            color,
            line_end: 0,
        });
    }

    // Band of the last row: whatever lanes remain (dangling parents) go straight down.
    if n > 0 {
        for (j, lane) in lanes.iter().enumerate() {
            if let Some((_, color)) = *lane {
                layout.lines.push(Line {
                    from: origin[j],
                    to: j as u16,
                    color,
                    is_merge: is_merge[j],
                });
            }
        }
        for &k in &merge_targets {
            if let Some((_, color)) = lanes[k] {
                layout.lines.push(Line {
                    from: prev_col,
                    to: k as u16,
                    color,
                    is_merge: true,
                });
            }
        }
        layout.rows[n - 1].line_end = layout.lines.len() as u32;
    }
    layout
}

// ---------------------------------------------------------------------------
// Git-backed graph
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    Head,
    Local,
    Remote,
    Tag,
    Stash,
}

/// A ref decoration shown next to a commit.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RefLabel {
    pub name: String,
    pub kind: RefKind,
    /// True for the checked-out branch (or the detached HEAD label).
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommitRow {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// Unix seconds.
    pub author_time: i64,
    pub committer_time: i64,
    pub parents: Vec<String>,
    pub is_merge: bool,
    pub is_stash: bool,
    pub refs: Vec<RefLabel>,
    pub graph: GraphRow,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphMeta {
    pub total: u32,
    pub max_columns: u16,
    pub head_sha: Option<String>,
}

/// A computed graph: commit ids in display order plus layout and decorations.
pub struct Graph {
    ids: Vec<Oid>,
    layout: Layout,
    refs: HashMap<Oid, Vec<RefLabel>>,
    stashes: HashSet<Oid>,
    head_sha: Option<String>,
    /// [`fingerprint`] of the refs and filter this graph was built from.
    fingerprint: u64,
    /// Ticket of the most recent search; older searches notice and stop.
    search_ticket: AtomicU64,
}

/// Hash of everything a graph depends on besides immutable commit objects: every ref and
/// its target, HEAD, the stash list and the filter. Equal fingerprints give equal graphs,
/// so a reload can be skipped.
pub fn fingerprint(path: &str, filter: &GraphFilter) -> AppResult<u64> {
    let mut repo = Repository::open(path)?;
    let mut hasher = DefaultHasher::new();
    filter.hash(&mut hasher);
    for reference in repo.references()? {
        let reference = reference?;
        reference.name_bytes().hash(&mut hasher);
        match reference.target() {
            Some(oid) => oid.as_bytes().hash(&mut hasher),
            None => reference.symbolic_target_bytes().hash(&mut hasher),
        }
    }
    match repo.head() {
        Ok(head) => {
            head.name_bytes().hash(&mut hasher);
            head.target()
                .map(|o| o.as_bytes().to_vec())
                .hash(&mut hasher);
        }
        Err(_) => 0u8.hash(&mut hasher),
    }
    repo.stash_foreach(|index, _, oid| {
        index.hash(&mut hasher);
        oid.as_bytes().hash(&mut hasher);
        true
    })?;
    Ok(hasher.finish())
}

/// Graphs per repository path, kept in Tauri managed state.
#[derive(Clone, Default)]
pub struct GraphCache(Arc<Mutex<HashMap<String, Arc<Graph>>>>);

impl GraphCache {
    /// The cached graph of `path`, if any.
    pub fn peek(&self, path: &str) -> Option<Arc<Graph>> {
        self.0.lock().ok().and_then(|map| map.get(path).cloned())
    }

    pub fn insert(&self, path: &str, graph: Arc<Graph>) {
        if let Ok(mut map) = self.0.lock() {
            map.insert(path.to_string(), graph);
        }
    }

    pub fn get(&self, path: &str) -> AppResult<Arc<Graph>> {
        self.0
            .lock()
            .ok()
            .and_then(|map| map.get(path).cloned())
            .ok_or_else(|| AppError::Other(format!("graph not loaded: {path}")))
    }

    pub fn remove(&self, path: &str) {
        if let Ok(mut map) = self.0.lock() {
            map.remove(path);
        }
    }
}

fn label_order(a: &RefLabel, b: &RefLabel) -> Ordering {
    b.is_current
        .cmp(&a.is_current)
        .then(a.kind.cmp(&b.kind))
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
}

/// Which branches seed the history walk.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum RefScope {
    /// Every branch and tag.
    #[default]
    All,
    /// Only the checked-out branch (or the detached HEAD).
    Current,
    /// Every branch except those listed in [`GraphFilter::hidden`].
    Selected,
}

/// What the graph shows. The default shows everything.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphFilter {
    pub scope: RefScope,
    /// Full ref names (`refs/heads/x`, `refs/remotes/origin/x`) hidden in `Selected` scope.
    pub hidden: Vec<String>,
    pub hide_remotes: bool,
    /// Case-insensitive substring of the author name or email.
    pub author: String,
    /// File or folder the commits must touch (relative to the repository root).
    pub path: String,
}

impl GraphFilter {
    /// True when the branch tips are restricted (tags then stop being walk tips).
    fn restricts_refs(&self) -> bool {
        self.hide_remotes
            || self.scope == RefScope::Current
            || (self.scope == RefScope::Selected && !self.hidden.is_empty())
    }

    /// True when commits are dropped by author or path.
    pub fn filters_commits(&self) -> bool {
        !self.author.trim().is_empty() || !normalize_path(&self.path).is_empty()
    }

    fn branch_visible(&self, full: &str, kind: RefKind, is_current: bool) -> bool {
        if kind == RefKind::Remote && self.hide_remotes {
            return false;
        }
        match self.scope {
            RefScope::All => true,
            RefScope::Current => kind == RefKind::Local && is_current,
            RefScope::Selected => !self.hidden.iter().any(|h| h == full),
        }
    }
}

/// Forward slashes, no leading or trailing slash.
fn normalize_path(path: &str) -> String {
    path.trim().replace('\\', "/").trim_matches('/').to_string()
}

struct Collected {
    tips: Vec<Oid>,
    labels: HashMap<Oid, Vec<RefLabel>>,
}

fn collect_refs(repo: &Repository, filter: &GraphFilter) -> AppResult<Collected> {
    let head_ref = repo.head().ok();
    let current_branch = head_ref
        .as_ref()
        .filter(|h| h.is_branch())
        .and_then(|h| h.name().ok().map(str::to_string));
    let restricted = filter.restricts_refs();
    let mut tips = Vec::new();
    let mut labels: HashMap<Oid, Vec<RefLabel>> = HashMap::new();
    let mut add = |oid: Oid, label: RefLabel, tip: bool| {
        if tip {
            tips.push(oid);
        }
        labels.entry(oid).or_default().push(label);
    };

    for reference in repo.references()? {
        let reference = reference?;
        let Ok(full) = reference.name() else { continue };
        let (kind, name) = if let Some(n) = full.strip_prefix("refs/heads/") {
            (RefKind::Local, n)
        } else if let Some(n) = full.strip_prefix("refs/remotes/") {
            if n.ends_with("/HEAD") {
                continue;
            }
            (RefKind::Remote, n)
        } else if let Some(n) = full.strip_prefix("refs/tags/") {
            (RefKind::Tag, n)
        } else {
            continue;
        };
        let Ok(commit) = reference.peel_to_commit() else {
            continue;
        };
        let is_current = kind == RefKind::Local && current_branch.as_deref() == Some(full);
        // Tags only seed the walk while no branch is hidden; otherwise they stay as labels.
        let tip = match kind {
            RefKind::Tag => !restricted,
            _ => filter.branch_visible(full, kind, is_current),
        };
        if kind != RefKind::Tag && !tip {
            continue;
        }
        add(
            commit.id(),
            RefLabel {
                name: name.to_string(),
                kind,
                is_current,
            },
            tip,
        );
    }

    // A detached HEAD is decorated and also walked as a tip.
    if let Some(head) = &head_ref
        && !head.is_branch()
        && let Ok(commit) = head.peel_to_commit()
    {
        add(
            commit.id(),
            RefLabel {
                name: "HEAD".to_string(),
                kind: RefKind::Head,
                is_current: true,
            },
            true,
        );
    }

    for labels in labels.values_mut() {
        labels.sort_by(label_order);
    }
    Ok(Collected { tips, labels })
}

/// Kept commits in display order and their rewritten parents.
type Simplified = (Vec<Oid>, HashMap<Oid, Vec<Oid>>);

/// Commits matching the author/path filter, with their parents rewritten to the nearest kept
/// ancestors so the lane layout stays connected. `order` is children-first.
fn simplify_history(
    repo: &Repository,
    order: &[Oid],
    filter: &GraphFilter,
) -> AppResult<Simplified> {
    let author = filter.author.trim().to_lowercase();
    let path = normalize_path(&filter.path);
    let mut resolved: HashMap<Oid, Vec<Oid>> = HashMap::with_capacity(order.len());
    // Id of the filtered path's entry per commit (`None` when absent).
    let mut entries: HashMap<Oid, Option<Oid>> = HashMap::new();
    let mut display: HashMap<Oid, Vec<Oid>> = HashMap::new();
    let mut kept: HashSet<Oid> = HashSet::new();
    for &oid in order.iter().rev() {
        let commit = repo.find_commit(oid)?;
        let mut parents: Vec<Oid> = Vec::new();
        for parent in commit.parent_ids() {
            if let Some(list) = resolved.get(&parent) {
                for &p in list {
                    if !parents.contains(&p) {
                        parents.push(p);
                    }
                }
            }
        }
        let mut keep = true;
        if !author.is_empty() {
            let a = commit.author();
            let text = format!("{} <{}>", lossy(a.name_bytes()), lossy(a.email_bytes()));
            keep = text.to_lowercase().contains(&author);
        }
        if !path.is_empty() {
            let entry = commit
                .tree()?
                .get_path(std::path::Path::new(&path))
                .ok()
                .map(|e| e.id());
            entries.insert(oid, entry);
            // A commit touches the path when it differs from every parent (or is a root).
            let touches = match commit.parent_count() {
                0 => entry.is_some(),
                _ => commit
                    .parent_ids()
                    .all(|p| entries.get(&p).copied().flatten() != entry),
            };
            keep = keep && touches;
        }
        if keep {
            kept.insert(oid);
            display.insert(oid, parents);
            resolved.insert(oid, vec![oid]);
        } else {
            resolved.insert(oid, parents);
        }
    }
    let kept_order = order.iter().copied().filter(|o| kept.contains(o)).collect();
    Ok((kept_order, display))
}

/// Builds the full, unfiltered graph for the repository at `path`.
#[cfg(test)]
pub fn build_graph(path: &str) -> AppResult<Graph> {
    build_graph_filtered(path, &GraphFilter::default())
}

/// Everything the walk needs, gathered from the refs before any history is read.
struct Plan {
    repo: Repository,
    fingerprint: u64,
    /// Walk roots: visible tips, then the bases of the stashes shown.
    roots: Vec<Oid>,
    labels: HashMap<Oid, Vec<RefLabel>>,
    /// Stash commit -> the commit it was made on.
    stash_base: HashMap<Oid, Oid>,
    /// `(stash commit, base)` in stash order.
    stash_entries: Vec<(Oid, Oid)>,
}

fn plan(path: &str, filter: &GraphFilter, known: Option<u64>) -> AppResult<Plan> {
    // Taken before reading anything else: a ref moving during the build then makes the
    // next reload see a different fingerprint and rebuild.
    let fingerprint = match known {
        Some(fp) => fp,
        None => fingerprint(path, filter)?,
    };
    let mut repo = Repository::open(path)?;
    let Collected { tips, mut labels } = collect_refs(&repo, filter)?;
    let commit_filter = filter.filters_commits();
    let restricted = filter.restricts_refs();

    // Stash commits: (stash commit, its first parent, index). Hidden while commits are filtered.
    let mut stash_list: Vec<(Oid, usize)> = Vec::new();
    if !commit_filter {
        repo.stash_foreach(|index, _, oid| {
            stash_list.push((*oid, index));
            true
        })?;
    }
    let mut stash_base: HashMap<Oid, Oid> = HashMap::new();
    let mut stash_entries: Vec<(Oid, Oid)> = Vec::new();
    for (oid, index) in &stash_list {
        let Ok(base) = repo.find_commit(*oid).and_then(|c| c.parent_id(0)) else {
            continue;
        };
        stash_base.insert(*oid, base);
        stash_entries.push((*oid, base));
        labels.entry(*oid).or_default().push(RefLabel {
            name: format!("stash@{{{index}}}"),
            kind: RefKind::Stash,
            is_current: false,
        });
    }

    // The walk includes each stash's base commit unless branches are hidden, in which case
    // only stashes sitting on visible commits remain.
    if restricted {
        let mut probe = repo.revwalk()?;
        for tip in &tips {
            probe.push(*tip)?;
        }
        let reachable: HashSet<Oid> = probe.collect::<Result<_, _>>()?;
        stash_entries.retain(|(stash, base)| {
            let keep = reachable.contains(base);
            if !keep {
                stash_base.remove(stash);
                labels.remove(stash);
            }
            keep
        });
    }
    let mut roots = tips;
    roots.extend(stash_entries.iter().map(|(_, base)| *base));
    Ok(Plan {
        repo,
        fingerprint,
        roots,
        labels,
        stash_base,
        stash_entries,
    })
}

/// True when the repository has a commit-graph file git can use.
pub(crate) fn has_commit_graph(repo: &Repository) -> bool {
    let info = repo.commondir().join("objects").join("info");
    info.join("commit-graph").is_file()
        || info
            .join("commit-graphs")
            .join("commit-graph-chain")
            .is_file()
}

/// Commit ids with their parents, in display order.
type Walked = Vec<(Oid, Vec<Oid>)>;

/// Display order from `git rev-list --date-order` (children first, ties by time). With a
/// commit-graph this is several times faster than the libgit2 walk and yields its first lines
/// quickly; `limit` keeps only the first commits.
fn walk_cli(path: &str, roots: &[Oid], limit: Option<usize>) -> AppResult<Walked> {
    if roots.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = String::with_capacity(roots.len() * 41);
    for root in roots {
        input.push_str(&root.to_string());
        input.push('\n');
    }
    let max = limit.map(|n| format!("--max-count={n}"));
    let mut args = vec!["rev-list", "--parents", "--date-order", "--stdin"];
    if let Some(max) = &max {
        args.push(max);
    }
    let out = cli::run_git(path, &args, Some(input.as_bytes()))?;
    let mut walked = Vec::with_capacity(limit.unwrap_or(out.len() / 82));
    for line in out.lines() {
        let mut ids = line.split_ascii_whitespace().map(Oid::from_str);
        let Some(Ok(id)) = ids.next() else { continue };
        walked.push((id, ids.filter_map(Result::ok).collect()));
    }
    Ok(walked)
}

/// Places each stash node above its base commit, by time where possible. With `partial`,
/// `order` is only a prefix of the full order: a base beyond it counts as sitting right after
/// the prefix, so the prefix stays exact.
fn insert_stashes(
    repo: &Repository,
    order: &mut Vec<Oid>,
    stash_entries: &[(Oid, Oid)],
    partial: bool,
) -> AppResult<()> {
    for (stash, base) in stash_entries {
        let base_pos = match order.iter().position(|o| o == base) {
            Some(pos) => pos,
            None if partial => order.len(),
            None => continue,
        };
        let stash_time = repo.find_commit(*stash)?.time().seconds();
        let mut earlier = None;
        for (k, oid) in order.iter().enumerate().take(base_pos) {
            if repo.find_commit(*oid)?.time().seconds() <= stash_time {
                earlier = Some(k);
                break;
            }
        }
        match earlier {
            Some(k) => order.insert(k, *stash),
            None if base_pos < order.len() || !partial => order.insert(base_pos, *stash),
            // Beyond the prefix: no effect on it.
            None => {}
        }
    }
    Ok(())
}

/// Builds the graph for the repository at `path`, showing only what `filter` allows.
#[cfg(test)]
pub fn build_graph_filtered(path: &str, filter: &GraphFilter) -> AppResult<Graph> {
    build_graph_with_fingerprint(path, filter, None)
}

/// [`build_graph_filtered`] reusing a fingerprint the caller just computed (taken before any
/// history is read), so the refs are not hashed twice per load.
pub fn build_graph_with_fingerprint(
    path: &str,
    filter: &GraphFilter,
    known: Option<u64>,
) -> AppResult<Graph> {
    let Plan {
        repo,
        fingerprint,
        roots,
        mut labels,
        stash_base,
        stash_entries,
    } = plan(path, filter, known)?;
    let commit_filter = filter.filters_commits();

    let cli_order = if has_commit_graph(&repo) {
        walk_cli(path, &roots, None).ok()
    } else {
        None
    };
    // Parents read by the CLI walk, so no commit object has to be loaded for the layout.
    let mut cli_parents: Option<HashMap<Oid, Vec<Oid>>> = None;
    let mut order: Vec<Oid> = match cli_order {
        Some(walked) => {
            let order = walked.iter().map(|(id, _)| *id).collect();
            cli_parents = Some(walked.into_iter().collect());
            order
        }
        None => {
            let mut walk = repo.revwalk()?;
            walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
            for root in &roots {
                walk.push(*root)?;
            }
            walk.collect::<Result<_, _>>()?
        }
    };
    insert_stashes(&repo, &mut order, &stash_entries, false)?;

    let mut simplified: Option<HashMap<Oid, Vec<Oid>>> = None;
    if commit_filter {
        let (kept, parents) = simplify_history(&repo, &order, filter)?;
        order = kept;
        simplified = Some(parents);
    }

    let present: HashSet<Oid> = order.iter().copied().collect();
    let mut input = LayoutInput::with_capacity(order.len());
    let mut parent_buf: Vec<Oid> = Vec::with_capacity(4);
    for oid in &order {
        parent_buf.clear();
        if let Some(base) = stash_base.get(oid) {
            parent_buf.push(*base);
        } else if let Some(map) = &simplified {
            parent_buf.extend(map.get(oid).into_iter().flatten().copied());
        } else if let Some(map) = &cli_parents {
            parent_buf.extend(
                map.get(oid)
                    .into_iter()
                    .flatten()
                    .filter(|p| present.contains(p)),
            );
        } else {
            let commit = repo.find_commit(*oid)?;
            parent_buf.extend(commit.parent_ids().filter(|p| present.contains(p)));
        }
        input.push(*oid, &parent_buf);
    }
    let layout = compute_layout(&input);

    let head_sha = repo
        .head()
        .ok()
        .and_then(|h| h.target())
        .map(|o| o.to_string());
    let stashes: HashSet<Oid> = stash_base.keys().copied().collect();
    labels.retain(|oid, _| present.contains(oid));

    Ok(Graph {
        ids: input.ids,
        layout,
        refs: labels,
        stashes,
        head_sha,
        fingerprint,
        search_ticket: AtomicU64::new(0),
    })
}

/// The first rows of the graph, computed without walking the whole history.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphPreview {
    pub rows: Vec<CommitRow>,
    pub max_columns: u16,
    pub head_sha: Option<String>,
}

/// Rows `0..limit` of the graph [`build_graph_filtered`] would build, identical to its first
/// rows, read from the commit-graph without walking everything. `None` when that is not
/// possible (no commit-graph, or a filter that needs the whole history); callers then use the
/// full build.
pub fn build_graph_preview(
    path: &str,
    filter: &GraphFilter,
    limit: usize,
) -> AppResult<Option<GraphPreview>> {
    if filter.filters_commits() || filter.restricts_refs() || limit == 0 {
        return Ok(None);
    }
    let repo = Repository::open(path)?;
    if !has_commit_graph(&repo) {
        return Ok(None);
    }
    drop(repo);
    let Plan {
        repo,
        roots,
        labels,
        stash_base,
        stash_entries,
        ..
    } = plan(path, filter, None)?;
    // One extra commit closes the band of the last row.
    let Ok(walked) = walk_cli(path, &roots, Some(limit + 1)) else {
        return Ok(None);
    };
    let parents_of: HashMap<Oid, Vec<Oid>> = walked.iter().cloned().collect();
    let mut order: Vec<Oid> = walked.into_iter().map(|(id, _)| id).collect();
    insert_stashes(&repo, &mut order, &stash_entries, true)?;
    order.truncate(limit + 1);

    let mut input = LayoutInput::with_capacity(order.len());
    for oid in &order {
        match (stash_base.get(oid), parents_of.get(oid)) {
            (Some(base), _) => input.push(*oid, &[*base]),
            (None, Some(parents)) => input.push(*oid, parents),
            (None, None) => {
                let parents: Vec<Oid> = repo.find_commit(*oid)?.parent_ids().collect();
                input.push(*oid, &parents);
            }
        }
    }
    let layout = compute_layout(&input);
    let max_columns = layout.max_columns;
    let stashes: HashSet<Oid> = stash_base.keys().copied().collect();
    let head_sha = repo
        .head()
        .ok()
        .and_then(|h| h.target())
        .map(|o| o.to_string());
    let graph = Graph {
        ids: input.ids,
        layout,
        refs: labels,
        stashes,
        head_sha: head_sha.clone(),
        fingerprint: 0,
        search_ticket: AtomicU64::new(0),
    };
    let rows = graph.rows(path, 0, limit)?;
    Ok(Some(GraphPreview {
        rows,
        max_columns,
        head_sha,
    }))
}

/// Writes a commit-graph in the background when the repository has none and is big enough
/// for it to matter, so the next load can use it. `git commit-graph write` only adds files
/// under `objects/info`; failures are ignored.
pub fn ensure_commit_graph(path: &str, commits: usize) {
    const MIN_COMMITS: usize = 2_000;
    static RUNNING: Mutex<Vec<String>> = Mutex::new(Vec::new());
    if commits < MIN_COMMITS {
        return;
    }
    match Repository::open(path) {
        Ok(repo) if !has_commit_graph(&repo) => {}
        _ => return,
    }
    {
        let Ok(mut running) = RUNNING.lock() else {
            return;
        };
        if running.iter().any(|p| p == path) {
            return;
        }
        running.push(path.to_string());
    }
    let path = path.to_string();
    std::thread::spawn(move || {
        let _ = cli::run_git(&path, &["commit-graph", "write", "--reachable"], None);
        if let Ok(mut running) = RUNNING.lock() {
            running.retain(|p| p != &path);
        }
    });
}

/// Brings an existing commit-graph up to date in the background after new commits arrived
/// (fetch, pull): an incremental, `--split` write that only covers the new commits. Without a
/// commit-graph nothing happens here; [`ensure_commit_graph`] creates the first one.
pub fn refresh_commit_graph(path: &str) {
    static RUNNING: Mutex<Vec<String>> = Mutex::new(Vec::new());
    match Repository::open(path) {
        Ok(repo) if has_commit_graph(&repo) => {}
        _ => return,
    }
    {
        let Ok(mut running) = RUNNING.lock() else {
            return;
        };
        if running.iter().any(|p| p == path) {
            return;
        }
        running.push(path.to_string());
    }
    let path = path.to_string();
    std::thread::spawn(move || {
        let _ = cli::run_git(
            &path,
            &["commit-graph", "write", "--reachable", "--split"],
            None,
        );
        if let Ok(mut running) = RUNNING.lock() {
            running.retain(|p| p != &path);
        }
    });
}

/// Resolves a sha prefix, branch, tag or any revision expression to a commit id.
pub fn resolve_commit(path: &str, query: &str) -> AppResult<Option<String>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(None);
    }
    let repo = Repository::open(path)?;
    // Ambiguous or unknown names simply do not resolve.
    Ok(repo
        .revparse_single(query)
        .ok()
        .and_then(|obj| obj.peel_to_commit().ok())
        .map(|c| c.id().to_string()))
}

pub(crate) fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// True when the hex `prefix` (any case) is a prefix of `oid`.
pub(crate) fn oid_has_prefix(oid: &Oid, prefix: &str) -> bool {
    let bytes = oid.as_bytes();
    prefix.bytes().enumerate().all(|(i, c)| {
        let Some(want) = (c as char).to_digit(16) else {
            return false;
        };
        let byte = bytes[i / 2];
        let have = if i % 2 == 0 { byte >> 4 } else { byte & 0x0f };
        u32::from(have) == want
    })
}

impl Graph {
    #[cfg(test)]
    pub fn total(&self) -> usize {
        self.ids.len()
    }

    /// Commit ids in display order.
    pub fn ids(&self) -> &[Oid] {
        &self.ids
    }

    /// See [`fingerprint`].
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    /// Starts a search: returns its ticket and cancels every older search on this graph.
    pub fn begin_search(&self) -> u64 {
        self.search_ticket.fetch_add(1, AtomicOrdering::SeqCst) + 1
    }

    /// True once a newer search than `ticket` started.
    pub fn search_cancelled(&self, ticket: u64) -> bool {
        self.search_ticket.load(AtomicOrdering::SeqCst) != ticket
    }

    pub fn meta(&self) -> GraphMeta {
        GraphMeta {
            total: self.ids.len() as u32,
            max_columns: self.layout.max_columns,
            head_sha: self.head_sha.clone(),
        }
    }

    /// Clamped index range for a page request.
    pub fn page_range(&self, offset: usize, limit: usize) -> std::ops::Range<usize> {
        let start = offset.min(self.ids.len());
        let end = start.saturating_add(limit).min(self.ids.len());
        start..end
    }

    /// Index of the commit whose id starts with `sha`.
    pub fn find_row(&self, sha: &str) -> Option<u32> {
        let sha = sha.trim();
        if sha.is_empty() || sha.len() > 40 {
            return None;
        }
        self.ids
            .iter()
            .position(|oid| oid_has_prefix(oid, sha))
            .map(|i| i as u32)
    }

    /// Builds the rows `offset..offset + limit` (clamped).
    pub fn rows(&self, path: &str, offset: usize, limit: usize) -> AppResult<Vec<CommitRow>> {
        let repo = Repository::open(path)?;
        let range = self.page_range(offset, limit);
        let mut out = Vec::with_capacity(range.len());
        for i in range {
            let oid = self.ids[i];
            let commit = repo.find_commit(oid)?;
            let is_stash = self.stashes.contains(&oid);
            let sha = oid.to_string();
            let parents: Vec<String> = if is_stash {
                commit.parent_ids().take(1).map(|p| p.to_string()).collect()
            } else {
                commit.parent_ids().map(|p| p.to_string()).collect()
            };
            let author = commit.author();
            out.push(CommitRow {
                short_sha: sha[..7].to_string(),
                sha,
                summary: lossy(commit.summary_bytes().unwrap_or_default()),
                author_name: lossy(author.name_bytes()),
                author_email: lossy(author.email_bytes()),
                author_time: author.when().seconds(),
                committer_time: commit.committer().when().seconds(),
                is_merge: parents.len() > 1,
                parents,
                is_stash,
                refs: self.refs.get(&oid).cloned().unwrap_or_default(),
                graph: self.layout.graph_row(i),
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_utils::Fixture;
    use std::time::Instant;

    fn input(nodes: &[(u32, &[u32])]) -> LayoutInput<u32> {
        let mut input = LayoutInput::with_capacity(nodes.len());
        for (id, parents) in nodes {
            input.push(*id, parents);
        }
        input
    }

    fn line(from: u16, to: u16, color: u8, is_merge: bool) -> Line {
        Line {
            from,
            to,
            color,
            is_merge,
        }
    }

    /// Sanity checks every layout must satisfy.
    fn check_invariants(layout: &Layout) {
        for i in 0..layout.len() {
            assert!(layout.column_of(i) < layout.max_columns);
            assert!(layout.color_of(i) < LANE_COLORS);
            for l in layout.lines_of(i) {
                assert!(l.from < layout.max_columns && l.to < layout.max_columns);
                assert!(l.color < LANE_COLORS);
            }
        }
    }

    #[test]
    fn linear_history_stays_in_column_zero() {
        let layout = compute_layout(&input(&[(0, &[1]), (1, &[2]), (2, &[])]));
        assert_eq!(layout.max_columns, 1);
        for i in 0..3 {
            assert_eq!(layout.column_of(i), 0);
            assert_eq!(layout.color_of(i), 0);
        }
        assert_eq!(layout.lines_of(0), &[line(0, 0, 0, false)]);
        assert_eq!(layout.lines_of(1), &[line(0, 0, 0, false)]);
        assert!(layout.lines_of(2).is_empty());
        check_invariants(&layout);
    }

    #[test]
    fn branch_and_merge() {
        // M(A, B), A(R), B(R), R
        let layout = compute_layout(&input(&[(0, &[1, 2]), (1, &[3]), (2, &[3]), (3, &[])]));
        assert_eq!(layout.max_columns, 2);
        assert_eq!(layout.column_of(0), 0);
        assert_eq!(layout.column_of(1), 0);
        assert_eq!(layout.column_of(2), 1);
        assert_eq!(layout.column_of(3), 0);
        assert_eq!(
            layout.lines_of(0),
            &[line(0, 0, 0, false), line(0, 1, 1, true)]
        );
        assert_eq!(
            layout.lines_of(1),
            &[line(0, 0, 0, false), line(1, 1, 1, false)]
        );
        assert_eq!(
            layout.lines_of(2),
            &[line(0, 0, 0, false), line(1, 0, 1, false)]
        );
        assert!(layout.lines_of(3).is_empty());
        check_invariants(&layout);
    }

    #[test]
    fn freed_lane_is_reused() {
        // 0 merges 1 and 2; 2 ends lane 1; the next unrelated tip reuses slot 1.
        let layout = compute_layout(&input(&[(0, &[1, 2]), (2, &[]), (9, &[]), (1, &[])]));
        assert_eq!(layout.column_of(1), 1);
        assert_eq!(layout.column_of(2), 1);
        assert_eq!(layout.max_columns, 2);
        check_invariants(&layout);
    }

    #[test]
    fn two_branches_from_common_parent() {
        let layout = compute_layout(&input(&[(0, &[2]), (1, &[2]), (2, &[])]));
        assert_eq!(layout.column_of(0), 0);
        assert_eq!(layout.column_of(1), 1);
        assert_eq!(layout.column_of(2), 0);
        assert_eq!(layout.max_columns, 2);
        assert_eq!(
            layout.lines_of(1),
            &[line(0, 0, 0, false), line(1, 0, 1, false)]
        );
        check_invariants(&layout);
    }

    #[test]
    fn criss_cross_merges() {
        // A(X, Y), B(Y, X), X(R), Y(R), R
        let layout = compute_layout(&input(&[
            (0, &[2, 3]),
            (1, &[3, 2]),
            (2, &[4]),
            (3, &[4]),
            (4, &[]),
        ]));
        check_invariants(&layout);
        // B's second parent X already has a lane: a merge line reaches it.
        assert!(layout.lines_of(1).iter().any(|l| l.is_merge && l.to == 0));
        assert_eq!(layout.column_of(2), 0);
        assert_eq!(layout.column_of(3), 1);
        assert_eq!(layout.column_of(4), 0);
        assert!(layout.lines_of(4).is_empty());
    }

    #[test]
    fn octopus_merge_spreads_three_parents() {
        let layout = compute_layout(&input(&[
            (0, &[1, 2, 3]),
            (1, &[4]),
            (2, &[4]),
            (3, &[4]),
            (4, &[]),
        ]));
        assert_eq!(layout.max_columns, 3);
        let first = layout.lines_of(0);
        assert_eq!(first.len(), 3);
        assert_eq!(first.iter().filter(|l| l.is_merge).count(), 2);
        assert_eq!(layout.column_of(4), 0);
        check_invariants(&layout);
    }

    #[test]
    fn first_parent_chain_keeps_color() {
        let layout = compute_layout(&input(&[
            (0, &[1, 5]),
            (1, &[2]),
            (5, &[2]),
            (2, &[3]),
            (3, &[]),
        ]));
        let c = layout.color_of(0);
        assert_eq!(layout.color_of(1), c);
        assert_eq!(layout.color_of(3), c);
        assert_ne!(layout.color_of(2), c);
    }

    #[test]
    fn new_lane_avoids_neighbour_colors() {
        // Many simultaneous tips: adjacent lanes never share a color.
        let nodes: Vec<(u32, Vec<u32>)> = (0..12).map(|i| (i, vec![100])).collect();
        let mut inp = LayoutInput::with_capacity(13);
        for (id, p) in &nodes {
            inp.push(*id, p);
        }
        inp.push(100, &[]);
        let layout = compute_layout(&inp);
        for i in 1..12 {
            assert_ne!(layout.color_of(i), layout.color_of(i - 1));
        }
        assert_eq!(layout.max_columns, 12);
    }

    #[test]
    fn empty_input_gives_empty_layout() {
        let layout = compute_layout(&input(&[]));
        assert_eq!(layout.len(), 0);
        assert_eq!(layout.max_columns, 0);
    }

    #[test]
    fn fingerprint_tracks_refs_head_stashes_and_filter() {
        let mut fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1", "one");
        let p = fx.path_str();
        let all = GraphFilter::default();
        let base = fingerprint(p, &all).unwrap();
        assert_eq!(fingerprint(p, &all).unwrap(), base);
        assert_eq!(build_graph(p).unwrap().fingerprint(), base);

        // A new branch, a moved branch, a tag, a stash and another filter all differ.
        fx.branch("side", c1);
        let with_branch = fingerprint(p, &all).unwrap();
        assert_ne!(with_branch, base);
        let c2 = fx.commit("a.txt", "2", "two");
        let moved = fingerprint(p, &all).unwrap();
        assert_ne!(moved, with_branch);
        fx.lightweight_tag("v1", c2);
        let tagged = fingerprint(p, &all).unwrap();
        assert_ne!(tagged, moved);
        let current = GraphFilter {
            scope: RefScope::Current,
            ..GraphFilter::default()
        };
        assert_ne!(fingerprint(p, &current).unwrap(), tagged);
        fx.stash("a.txt", "wip");
        assert_ne!(fingerprint(fx.path_str(), &all).unwrap(), tagged);
    }

    #[test]
    #[ignore]
    fn perf_layout_50k() {
        let n: u32 = 50_000;
        let mut seed: u64 = 12345;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) as u32
        };
        let mut inp = LayoutInput::with_capacity(n as usize);
        for i in 0..n {
            let mut parents = Vec::new();
            if i + 1 < n {
                parents.push(i + 1);
                let r = rnd() % 100;
                if r < 12 {
                    let j = i + 2 + rnd() % 30;
                    if j < n {
                        parents.push(j);
                    }
                }
            }
            inp.push(i, &parents);
        }
        let start = Instant::now();
        let layout = compute_layout(&inp);
        println!(
            "layout of {n} commits: {:?} (maxColumns {}, lines {})",
            start.elapsed(),
            layout.max_columns,
            layout.lines.len()
        );
    }

    #[test]
    #[ignore]
    fn perf_load_graph_self() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let start = Instant::now();
        let graph = build_graph(path).unwrap();
        println!(
            "load_graph on repo: {:?} ({} commits, maxColumns {})",
            start.elapsed(),
            graph.total(),
            graph.layout.max_columns
        );
    }

    // --- git-backed -------------------------------------------------------

    fn rows(fx: &Fixture) -> Vec<CommitRow> {
        let graph = build_graph(fx.path_str()).unwrap();
        graph.rows(fx.path_str(), 0, usize::MAX).unwrap()
    }

    #[test]
    fn empty_repo_has_no_rows() {
        let fx = Fixture::new();
        let graph = build_graph(fx.path_str()).unwrap();
        assert_eq!(graph.total(), 0);
        assert_eq!(graph.meta().head_sha, None);
        assert!(graph.rows(fx.path_str(), 0, 10).unwrap().is_empty());
    }

    #[test]
    fn includes_all_refs_with_labels() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1", "first");
        fx.branch("topic", c1);
        let c2 = fx.commit("a.txt", "2", "second");
        fx.branch("other", c2);
        // Commit only reachable from a remote ref and one only from a tag.
        let tree = fx.repo.find_commit(c2).unwrap().tree().unwrap();
        let sig = Fixture::sig();
        let parent = fx.repo.find_commit(c2).unwrap();
        let r = fx
            .repo
            .commit(None, &sig, &sig, "remote only", &tree, &[&parent])
            .unwrap();
        fx.remote_ref("origin", "feat", r);
        let t = fx
            .repo
            .commit(None, &sig, &sig, "tag only", &tree, &[&parent])
            .unwrap();
        fx.annotated_tag("v1", t);
        fx.remote_ref("origin", "HEAD", c1);

        let rows = rows(&fx);
        assert_eq!(rows.len(), 4);
        let by_sha = |oid: Oid| rows.iter().find(|r| r.sha == oid.to_string()).unwrap();

        let top = by_sha(c2);
        let names: Vec<_> = top
            .refs
            .iter()
            .map(|l| (l.name.as_str(), l.kind, l.is_current))
            .collect();
        assert_eq!(
            names,
            vec![
                ("main", RefKind::Local, true),
                ("other", RefKind::Local, false)
            ]
        );
        assert_eq!(by_sha(r).refs[0].name, "origin/feat");
        assert_eq!(by_sha(r).refs[0].kind, RefKind::Remote);
        assert_eq!(by_sha(t).refs[0].name, "v1");
        assert_eq!(by_sha(t).refs[0].kind, RefKind::Tag);
        // origin/HEAD is not a decoration.
        assert_eq!(by_sha(c1).refs.len(), 1);
        assert_eq!(by_sha(c1).refs[0].name, "topic");
        assert_eq!(by_sha(c1).short_sha.len(), 7);
        assert_eq!(by_sha(c1).summary, "first");
        assert_eq!(by_sha(c1).author_name, "Tester");
    }

    #[test]
    fn label_order_is_current_local_remote_tag() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1", "first");
        fx.branch("a-branch", c1);
        fx.remote_ref("origin", "main", c1);
        fx.lightweight_tag("v1", c1);
        let rows = rows(&fx);
        let kinds: Vec<_> = rows[0].refs.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                RefKind::Local,
                RefKind::Local,
                RefKind::Remote,
                RefKind::Tag
            ]
        );
        assert!(rows[0].refs[0].is_current);
        assert_eq!(rows[0].refs[0].name, "main");
    }

    #[test]
    fn detached_head_gets_head_label() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1", "first");
        let c2 = fx.commit("a.txt", "2", "second");
        fx.repo.set_head_detached(c1).unwrap();
        let rows = rows(&fx);
        assert_eq!(rows.len(), 2);
        let row = rows.iter().find(|r| r.sha == c1.to_string()).unwrap();
        assert_eq!(row.refs[0].kind, RefKind::Head);
        assert!(row.refs[0].is_current);
        let main = rows.iter().find(|r| r.sha == c2.to_string()).unwrap();
        assert!(main.refs.iter().all(|l| !l.is_current));
    }

    #[test]
    fn stash_shows_only_the_stash_commit() {
        let mut fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1", "first");
        let stash = fx.stash("a.txt", "wip");
        let stash_commit = fx.repo.find_commit(stash).unwrap();
        let index_parent = stash_commit.parent_id(1).unwrap();

        let graph = build_graph(fx.path_str()).unwrap();
        assert_eq!(graph.total(), 2);
        assert!(graph.find_row(&index_parent.to_string()).is_none());
        let rows = graph.rows(fx.path_str(), 0, 10).unwrap();
        let s = rows.iter().find(|r| r.is_stash).unwrap();
        assert_eq!(s.sha, stash.to_string());
        assert_eq!(s.parents, vec![c1.to_string()]);
        assert!(!s.is_merge);
        assert_eq!(s.refs[0].kind, RefKind::Stash);
        assert_eq!(s.refs[0].name, "stash@{0}");
        // Stash sits above its base commit.
        assert!(graph.find_row(&stash.to_string()) < graph.find_row(&c1.to_string()));
    }

    #[test]
    fn graph_layout_matches_branching_history() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1", "base");
        fx.branch("side", c1);
        let c2 = fx.commit("a.txt", "2", "main work");
        let rows = rows(&fx);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].sha, c2.to_string());
        assert_eq!(rows[0].graph.column, 0);
        assert_eq!(rows[1].graph.column, 0);
    }

    #[test]
    fn paging_clamps_and_find_row_matches_prefix() {
        let fx = Fixture::new();
        let c1 = fx.commit("a.txt", "1", "one");
        let c2 = fx.commit("a.txt", "2", "two");
        let c3 = fx.commit("a.txt", "3", "three");
        let graph = build_graph(fx.path_str()).unwrap();
        assert_eq!(graph.meta().total, 3);
        assert_eq!(graph.meta().head_sha, Some(c3.to_string()));
        assert_eq!(graph.rows(fx.path_str(), 1, 1).unwrap().len(), 1);
        assert_eq!(graph.rows(fx.path_str(), 2, 50).unwrap().len(), 1);
        assert!(graph.rows(fx.path_str(), 99, 5).unwrap().is_empty());
        assert!(graph.rows(fx.path_str(), 0, 0).unwrap().is_empty());
        assert_eq!(graph.rows(fx.path_str(), usize::MAX, 5).unwrap().len(), 0);

        assert_eq!(graph.find_row(&c3.to_string()), Some(0));
        assert_eq!(graph.find_row(&c2.to_string()[..8]), Some(1));
        assert_eq!(graph.find_row(&c1.to_string()[..6].to_uppercase()), Some(2));
        assert_eq!(graph.find_row("zzzz"), None);
        assert_eq!(graph.find_row(""), None);
    }

    #[test]
    fn cache_stores_and_removes() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1", "one");
        let cache = GraphCache::default();
        assert!(cache.get("x").is_err());
        cache.insert("x", Arc::new(build_graph(fx.path_str()).unwrap()));
        assert_eq!(cache.get("x").unwrap().total(), 1);
        cache.remove("x");
        assert!(cache.get("x").is_err());
    }

    // ------------------------------------------------------------------ filters

    use git2::Signature;

    fn names(graph: &Graph, fx: &Fixture) -> Vec<String> {
        graph
            .rows(fx.path_str(), 0, usize::MAX)
            .unwrap()
            .into_iter()
            .map(|r| r.summary)
            .collect()
    }

    fn filtered(fx: &Fixture, filter: &GraphFilter) -> Graph {
        build_graph_filtered(fx.path_str(), filter).unwrap()
    }

    /// Commits `file` on the current HEAD as `author`.
    fn commit_by(fx: &Fixture, file: &str, content: &str, message: &str, author: &str) -> Oid {
        std::fs::write(fx.dir.path().join(file), content).unwrap();
        let mut index = fx.repo.index().unwrap();
        index.add_path(std::path::Path::new(file)).unwrap();
        index.write().unwrap();
        let tree = fx.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig =
            Signature::now(author, &format!("{}@example.com", author.to_lowercase())).unwrap();
        let parents: Vec<git2::Commit> = match fx.repo.head() {
            Ok(h) => vec![h.peel_to_commit().unwrap()],
            Err(_) => vec![],
        };
        let refs: Vec<&git2::Commit> = parents.iter().collect();
        fx.repo
            .commit(Some("HEAD"), &sig, &sig, message, &tree, &refs)
            .unwrap()
    }

    /// base on main, then `side` (from base) with one commit and `main` with one commit.
    fn forked() -> (Fixture, Oid, Oid, Oid) {
        let fx = Fixture::new();
        let base = fx.commit("a.txt", "base", "base");
        fx.branch("side", base);
        let main = fx.commit("a.txt", "main", "on main");
        fx.repo.set_head("refs/heads/side").unwrap();
        let side = fx.commit("s.txt", "side", "on side");
        fx.repo.set_head("refs/heads/main").unwrap();
        (fx, base, main, side)
    }

    #[test]
    fn default_filter_changes_nothing() {
        let (fx, ..) = forked();
        assert_eq!(filtered(&fx, &GraphFilter::default()).total(), 3);
        assert_eq!(build_graph(fx.path_str()).unwrap().total(), 3);
    }

    #[test]
    fn hidden_branch_is_not_walked_or_labelled() {
        let (fx, _, _, side) = forked();
        let filter = GraphFilter {
            scope: RefScope::Selected,
            hidden: vec!["refs/heads/side".into()],
            ..GraphFilter::default()
        };
        let graph = filtered(&fx, &filter);
        assert_eq!(names(&graph, &fx), ["on main", "base"]);
        assert!(graph.find_row(&side.to_string()).is_none());
        let rows = graph.rows(fx.path_str(), 0, 10).unwrap();
        assert!(rows.iter().flat_map(|r| &r.refs).all(|l| l.name != "side"));
    }

    #[test]
    fn selected_scope_without_hidden_refs_shows_everything() {
        let (fx, ..) = forked();
        let filter = GraphFilter {
            scope: RefScope::Selected,
            ..GraphFilter::default()
        };
        assert_eq!(filtered(&fx, &filter).total(), 3);
    }

    #[test]
    fn current_scope_walks_only_head() {
        let (fx, _, _, side) = forked();
        let filter = GraphFilter {
            scope: RefScope::Current,
            ..GraphFilter::default()
        };
        let graph = filtered(&fx, &filter);
        assert_eq!(names(&graph, &fx), ["on main", "base"]);
        assert!(graph.find_row(&side.to_string()).is_none());
        // The checked-out branch follows HEAD.
        fx.repo.set_head("refs/heads/side").unwrap();
        assert_eq!(names(&filtered(&fx, &filter), &fx), ["on side", "base"]);
    }

    #[test]
    fn current_scope_keeps_a_detached_head() {
        let (fx, base, ..) = forked();
        fx.repo.set_head_detached(base).unwrap();
        let filter = GraphFilter {
            scope: RefScope::Current,
            ..GraphFilter::default()
        };
        assert_eq!(names(&filtered(&fx, &filter), &fx), ["base"]);
    }

    #[test]
    fn hiding_remotes_drops_their_unique_commits() {
        let (fx, _, _, side) = forked();
        // Only a remote-tracking ref reaches the side commit.
        fx.remote_ref("origin", "side", side);
        fx.repo
            .find_branch("side", git2::BranchType::Local)
            .unwrap()
            .delete()
            .unwrap();
        assert_eq!(filtered(&fx, &GraphFilter::default()).total(), 3);
        let filter = GraphFilter {
            hide_remotes: true,
            ..GraphFilter::default()
        };
        let graph = filtered(&fx, &filter);
        assert_eq!(graph.total(), 2);
        assert!(graph.find_row(&side.to_string()).is_none());
    }

    #[test]
    fn tags_do_not_resurrect_hidden_branches() {
        let (fx, _, _, side) = forked();
        fx.lightweight_tag("v1", side);
        let hide = GraphFilter {
            scope: RefScope::Selected,
            hidden: vec!["refs/heads/side".into()],
            ..GraphFilter::default()
        };
        assert_eq!(filtered(&fx, &hide).total(), 2);
        // Tags are still decorations of visible commits.
        let main_tag = fx.commit("a.txt", "again", "tagged");
        fx.lightweight_tag("v2", main_tag);
        let graph = filtered(&fx, &hide);
        let rows = graph.rows(fx.path_str(), 0, 10).unwrap();
        assert!(rows[0].refs.iter().any(|l| l.name == "v2"));
        assert_eq!(filtered(&fx, &GraphFilter::default()).total(), 4);
    }

    #[test]
    fn stash_on_a_hidden_commit_disappears() {
        let (mut fx, _, _, _) = forked();
        let stash = fx.stash("a.txt", "wip");
        let all = filtered(&fx, &GraphFilter::default());
        assert!(all.find_row(&stash.to_string()).is_some());
        let current = GraphFilter {
            scope: RefScope::Current,
            ..GraphFilter::default()
        };
        assert!(
            filtered(&fx, &current)
                .find_row(&stash.to_string())
                .is_some()
        );
        // On the side branch the stash base (main tip) is no longer visible.
        fx.repo.set_head("refs/heads/side").unwrap();
        assert!(
            filtered(&fx, &current)
                .find_row(&stash.to_string())
                .is_none()
        );
        // Commit filters hide stashes altogether.
        let by_author = GraphFilter {
            author: "tester".into(),
            ..GraphFilter::default()
        };
        assert!(
            filtered(&fx, &by_author)
                .find_row(&stash.to_string())
                .is_none()
        );
    }

    #[test]
    fn author_filter_matches_name_or_email_case_insensitively() {
        let fx = Fixture::new();
        commit_by(&fx, "a.txt", "1", "ann one", "Ann");
        commit_by(&fx, "a.txt", "2", "bob one", "Bob");
        commit_by(&fx, "a.txt", "3", "ann two", "Ann");
        let by = |author: &str| GraphFilter {
            author: author.into(),
            ..GraphFilter::default()
        };
        assert_eq!(
            names(&filtered(&fx, &by("ANN")), &fx),
            ["ann two", "ann one"]
        );
        assert_eq!(names(&filtered(&fx, &by("bob@example")), &fx), ["bob one"]);
        assert_eq!(filtered(&fx, &by("nobody")).total(), 0);
        assert_eq!(filtered(&fx, &by("  ")).total(), 3);
    }

    #[test]
    fn author_filter_keeps_the_lane_layout_connected() {
        // base(Ann) <- m1(Bob) <- M(Ann, merge of m1 and s1); s1(Ann) <- base
        let fx = Fixture::new();
        let base = commit_by(&fx, "a.txt", "base", "base", "Ann");
        fx.branch("side", base);
        let m1 = commit_by(&fx, "a.txt", "m1", "m1", "Bob");
        fx.repo.set_head("refs/heads/side").unwrap();
        let s1 = commit_by(&fx, "s.txt", "s1", "s1", "Ann");
        fx.repo.set_head("refs/heads/main").unwrap();
        let sig = Signature::now("Ann", "ann@example.com").unwrap();
        let m1c = fx.repo.find_commit(m1).unwrap();
        let s1c = fx.repo.find_commit(s1).unwrap();
        let tree = m1c.tree().unwrap();
        let merge = fx
            .repo
            .commit(Some("HEAD"), &sig, &sig, "M", &tree, &[&m1c, &s1c])
            .unwrap();

        let filter = GraphFilter {
            author: "ann".into(),
            ..GraphFilter::default()
        };
        let graph = filtered(&fx, &filter);
        assert_eq!(graph.total(), 3);
        assert!(graph.find_row(&m1.to_string()).is_none());
        check_invariants(&graph.layout);
        // M links straight to base (through the dropped m1) and merges s1: two lanes.
        assert_eq!(graph.find_row(&merge.to_string()), Some(0));
        assert_eq!(graph.layout.lines_of(0).len(), 2);
        assert!(graph.layout.lines_of(0).iter().any(|l| l.is_merge));
        // Nothing dangles below the last row.
        assert!(graph.layout.lines_of(graph.total() - 1).is_empty());
        assert_eq!(graph.layout.max_columns, 2);
    }

    #[test]
    fn path_filter_keeps_only_commits_that_touch_it() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1", "add a");
        std::fs::create_dir(fx.dir.path().join("dir")).unwrap();
        fx.commit("dir/b.txt", "1", "add b");
        fx.commit("a.txt", "2", "change a");
        fx.commit("dir/b.txt", "2", "change b");
        let by = |path: &str| GraphFilter {
            path: path.into(),
            ..GraphFilter::default()
        };
        assert_eq!(
            names(&filtered(&fx, &by("a.txt")), &fx),
            ["change a", "add a"]
        );
        assert_eq!(
            names(&filtered(&fx, &by("dir/b.txt")), &fx),
            ["change b", "add b"]
        );
        // Folders and Windows separators work too.
        assert_eq!(
            names(&filtered(&fx, &by("dir")), &fx),
            ["change b", "add b"]
        );
        assert_eq!(
            names(&filtered(&fx, &by("\\dir\\")), &fx),
            ["change b", "add b"]
        );
        assert_eq!(filtered(&fx, &by("missing.txt")).total(), 0);
        let graph = filtered(&fx, &by("a.txt"));
        check_invariants(&graph.layout);
        assert!(graph.layout.lines_of(graph.total() - 1).is_empty());
    }

    #[test]
    fn author_and_path_filters_combine() {
        let fx = Fixture::new();
        commit_by(&fx, "a.txt", "1", "ann a", "Ann");
        commit_by(&fx, "b.txt", "1", "ann b", "Ann");
        commit_by(&fx, "a.txt", "2", "bob a", "Bob");
        let filter = GraphFilter {
            author: "ann".into(),
            path: "a.txt".into(),
            ..GraphFilter::default()
        };
        assert_eq!(names(&filtered(&fx, &filter), &fx), ["ann a"]);
    }

    #[test]
    fn commit_filters_apply_together_with_hidden_branches() {
        let (fx, _, _, side) = forked();
        let filter = GraphFilter {
            scope: RefScope::Current,
            path: "s.txt".into(),
            ..GraphFilter::default()
        };
        // s.txt only exists on the hidden branch.
        assert_eq!(filtered(&fx, &filter).total(), 0);
        let all = GraphFilter {
            path: "s.txt".into(),
            ..GraphFilter::default()
        };
        assert_eq!(filtered(&fx, &all).find_row(&side.to_string()), Some(0));
    }

    #[test]
    fn filter_deserializes_from_the_frontend_shape() {
        let filter: GraphFilter = serde_json::from_str(
            r#"{"scope":"selected","hidden":["refs/heads/x"],"hideRemotes":true,"author":"a","path":"p"}"#,
        )
        .unwrap();
        assert_eq!(filter.scope, RefScope::Selected);
        assert!(filter.hide_remotes && filter.filters_commits());
        let empty: GraphFilter = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, GraphFilter::default());
    }

    #[test]
    fn resolves_prefixes_branches_and_tags() {
        let (fx, base, main, side) = forked();
        fx.lightweight_tag("v1", base);
        fx.annotated_tag("v2", side);
        let p = fx.path_str();
        let sha = |o: Oid| Some(o.to_string());
        assert_eq!(
            resolve_commit(p, &main.to_string()[..8]).unwrap(),
            sha(main)
        );
        assert_eq!(resolve_commit(p, "side").unwrap(), sha(side));
        assert_eq!(resolve_commit(p, " main ").unwrap(), sha(main));
        assert_eq!(resolve_commit(p, "v1").unwrap(), sha(base));
        assert_eq!(
            resolve_commit(p, "v2").unwrap(),
            sha(side),
            "annotated tags peel"
        );
        assert_eq!(resolve_commit(p, "HEAD~1").unwrap(), sha(base));
        assert_eq!(resolve_commit(p, "nope").unwrap(), None);
        assert_eq!(resolve_commit(p, "").unwrap(), None);
        assert_eq!(resolve_commit(p, "zzzzzzz").unwrap(), None);
    }

    // ------------------------------------------------------------ preview / chunks

    /// Random DAG in display order: every commit has its first parent right below it or a
    /// little further, plus occasional merge parents.
    fn synthetic(n: u32, seed: u64) -> LayoutInput<u32> {
        let mut seed = seed;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) as u32
        };
        let mut inp = LayoutInput::with_capacity(n as usize);
        for i in 0..n {
            let mut parents = Vec::new();
            if i + 1 < n {
                parents.push(i + 1 + rnd() % 3.min(n - i - 1));
                if rnd() % 100 < 20 {
                    let j = i + 1 + rnd() % 40;
                    if j < n && !parents.contains(&j) {
                        parents.push(j);
                    }
                }
                if rnd() % 100 < 3 {
                    let j = i + 1 + rnd() % 60;
                    if j < n && !parents.contains(&j) {
                        parents.push(j);
                    }
                }
            }
            inp.push(i, &parents);
        }
        inp
    }

    fn prefix(input: &LayoutInput<u32>, len: usize) -> LayoutInput<u32> {
        let mut out = LayoutInput::with_capacity(len);
        for i in 0..len {
            out.push(input.ids[i], input.parents_of(i));
        }
        out
    }

    #[test]
    fn layout_of_a_prefix_equals_the_prefix_of_the_layout() {
        for seed in 1..6 {
            let full_input = synthetic(600, seed);
            let full = compute_layout(&full_input);
            check_invariants(&full);
            // Chunks of any size (one extra row closes the last band) match the full layout.
            for chunk in [1usize, 7, 50, 199, 200, 599] {
                let part = compute_layout(&prefix(&full_input, chunk + 1));
                for i in 0..chunk {
                    assert_eq!(
                        part.graph_row(i),
                        full.graph_row(i),
                        "seed {seed} chunk {chunk} row {i}"
                    );
                }
            }
        }
    }

    /// Writes a commit with explicit parents and time (no ref is moved).
    fn make_commit(fx: &Fixture, parents: &[Oid], time: i64, msg: &str) -> Oid {
        let tree = fx
            .repo
            .find_tree(fx.repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let sig =
            Signature::new("Tester", "tester@example.com", &git2::Time::new(time, 0)).unwrap();
        let parents: Vec<git2::Commit> = parents
            .iter()
            .map(|p| fx.repo.find_commit(*p).unwrap())
            .collect();
        let refs: Vec<&git2::Commit> = parents.iter().collect();
        fx.repo.commit(None, &sig, &sig, msg, &tree, &refs).unwrap()
    }

    #[test]
    fn preview_matches_the_first_rows_of_the_full_graph() {
        let mut fx = Fixture::new();
        // Many interleaved branches and merges.
        let base = fx.commit("a.txt", "1", "base");
        let mut time = 1_700_000_000;
        let mut main = base;
        let mut side = base;
        for i in 0..60 {
            time += 10;
            main = make_commit(&fx, &[main], time, &format!("main {i}"));
            time += 10;
            side = make_commit(&fx, &[side], time, &format!("side {i}"));
            if i % 7 == 6 {
                time += 10;
                main = make_commit(&fx, &[main, side], time, &format!("merge {i}"));
            }
        }
        fx.repo
            .reference("refs/heads/main", main, true, "test")
            .unwrap();
        fx.branch("side", side);
        fx.stash("a.txt", "wip");
        cli::run_git(
            fx.path_str(),
            &["commit-graph", "write", "--reachable"],
            None,
        )
        .unwrap();
        assert!(has_commit_graph(&fx.repo));

        let filter = GraphFilter::default();
        let full = build_graph_filtered(fx.path_str(), &filter).unwrap();
        let all = full.rows(fx.path_str(), 0, usize::MAX).unwrap();
        for limit in [1usize, 5, 50, 100] {
            let preview = build_graph_preview(fx.path_str(), &filter, limit)
                .unwrap()
                .expect("preview available");
            assert_eq!(preview.rows, all[..limit], "limit {limit}");
            assert_eq!(preview.head_sha, full.meta().head_sha);
        }
    }

    #[test]
    fn preview_needs_a_commit_graph_and_no_commit_filter() {
        let fx = Fixture::new();
        fx.commit("a.txt", "1", "one");
        let filter = GraphFilter::default();
        assert!(
            build_graph_preview(fx.path_str(), &filter, 10)
                .unwrap()
                .is_none()
        );
        cli::run_git(
            fx.path_str(),
            &["commit-graph", "write", "--reachable"],
            None,
        )
        .unwrap();
        assert!(
            build_graph_preview(fx.path_str(), &filter, 10)
                .unwrap()
                .is_some()
        );
        let by_author = GraphFilter {
            author: "x".into(),
            ..GraphFilter::default()
        };
        assert!(
            build_graph_preview(fx.path_str(), &by_author, 10)
                .unwrap()
                .is_none()
        );
    }
}
