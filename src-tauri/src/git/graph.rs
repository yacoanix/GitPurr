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
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use git2::{Oid, Repository, Sort};
use serde::Serialize;

use crate::error::{AppError, AppResult};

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
}

/// Graphs per repository path, kept in Tauri managed state.
#[derive(Clone, Default)]
pub struct GraphCache(Arc<Mutex<HashMap<String, Arc<Graph>>>>);

impl GraphCache {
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

struct Collected {
    tips: Vec<Oid>,
    labels: HashMap<Oid, Vec<RefLabel>>,
}

fn collect_refs(repo: &Repository) -> AppResult<Collected> {
    let head_ref = repo.head().ok();
    let current_branch = head_ref
        .as_ref()
        .filter(|h| h.is_branch())
        .and_then(|h| h.name().ok().map(str::to_string));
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
        add(
            commit.id(),
            RefLabel {
                name: name.to_string(),
                kind,
                is_current,
            },
            true,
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

/// Builds the full graph for the repository at `path`.
pub fn build_graph(path: &str) -> AppResult<Graph> {
    let mut repo = Repository::open(path)?;
    let Collected { tips, mut labels } = collect_refs(&repo)?;

    // Stash commits: (stash commit, its first parent, index).
    let mut stash_list: Vec<(Oid, usize)> = Vec::new();
    repo.stash_foreach(|index, _, oid| {
        stash_list.push((*oid, index));
        true
    })?;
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

    // Walk everything except stashes; the walk includes each stash's base commit.
    let mut walk = repo.revwalk()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
    for tip in &tips {
        walk.push(*tip)?;
    }
    for (_, base) in &stash_entries {
        walk.push(*base)?;
    }
    let mut order: Vec<Oid> = walk.collect::<Result<_, _>>()?;

    // Place each stash node above its base commit, by time where possible.
    for (stash, base) in &stash_entries {
        let Some(base_pos) = order.iter().position(|o| o == base) else {
            continue;
        };
        let stash_time = repo.find_commit(*stash)?.time().seconds();
        let mut at = base_pos;
        for (k, oid) in order.iter().enumerate().take(base_pos) {
            if repo.find_commit(*oid)?.time().seconds() <= stash_time {
                at = k;
                break;
            }
        }
        order.insert(at, *stash);
    }

    let present: HashSet<Oid> = order.iter().copied().collect();
    let mut input = LayoutInput::with_capacity(order.len());
    let mut parent_buf: Vec<Oid> = Vec::with_capacity(4);
    for oid in &order {
        parent_buf.clear();
        if let Some(base) = stash_base.get(oid) {
            parent_buf.push(*base);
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
    })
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
}
