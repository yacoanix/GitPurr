import { invoke } from "@tauri-apps/api/core";

/** Segment in the band between a row's node and the next row's node. */
export interface GraphLine {
  /** Column at this row. */
  from: number;
  /** Column at the next row. */
  to: number;
  /** Lane color index 0..7 (`--lane-N`). */
  color: number;
  /** Edge from a merge commit to a non-first parent. */
  isMerge: boolean;
}

export interface GraphRow {
  column: number;
  color: number;
  /** Lines below the node. The band above row `i` is `rows[i - 1].lines`. */
  lines: GraphLine[];
}

export type RefKind = "head" | "local" | "remote" | "tag" | "stash";

export interface RefLabel {
  name: string;
  kind: RefKind;
  /** The checked-out branch, or the detached HEAD label. */
  isCurrent: boolean;
}

export interface CommitRow {
  sha: string;
  shortSha: string;
  summary: string;
  authorName: string;
  authorEmail: string;
  /** Unix seconds. */
  authorTime: number;
  committerTime: number;
  parents: string[];
  isMerge: boolean;
  isStash: boolean;
  refs: RefLabel[];
  graph: GraphRow;
}

export interface GraphMeta {
  total: number;
  maxColumns: number;
  headSha: string | null;
}

/** Which branches seed the history. `selected` hides the refs listed in `hidden`. */
export type RefScope = "all" | "current" | "selected";

/** What the graph shows; mirrors `GraphFilter` in the backend. */
export interface GraphFilter {
  scope: RefScope;
  /** Full ref names (`refs/heads/x`, `refs/remotes/origin/x`) hidden in `selected` scope. */
  hidden: string[];
  hideRemotes: boolean;
  /** Case-insensitive substring of the author name or email. */
  author: string;
  /** File or folder the commits must touch. */
  path: string;
}

/** Recomputes and caches the graph of a repository, showing only what `filter` allows. */
export function loadGraph(path: string, filter?: GraphFilter): Promise<GraphMeta> {
  return invoke<GraphMeta>("load_graph", { path, filter: filter ?? null });
}

/** The first rows of the graph, available before the full history is walked. */
export interface GraphPreview {
  rows: CommitRow[];
  maxColumns: number;
  headSha: string | null;
}

/**
 * The first `limit` rows without walking the whole history (needs a commit-graph file and no
 * author/path filter). `null` when unavailable.
 */
export function loadGraphPreview(
  path: string,
  limit: number,
  filter?: GraphFilter,
): Promise<GraphPreview | null> {
  return invoke<GraphPreview | null>("load_graph_preview", { path, filter: filter ?? null, limit });
}

/** Full sha of the commit a sha prefix, branch or tag name points to, or `null`. */
export function resolveCommit(path: string, query: string): Promise<string | null> {
  return invoke<string | null>("resolve_commit", { path, query });
}

/** Rows `offset..offset + limit` of the cached graph (clamped by the backend). */
export function getGraphRows(path: string, offset: number, limit: number): Promise<CommitRow[]> {
  return invoke<CommitRow[]>("get_graph_rows", { path, offset, limit });
}

/** Row index of a commit (prefix match), or `null` when not in the graph. */
export function findCommitRow(path: string, sha: string): Promise<number | null> {
  return invoke<number | null>("find_commit_row", { path, sha });
}

/** Drops the cached graph of a repository. */
export function unloadGraph(path: string): Promise<void> {
  return invoke<void>("unload_graph", { path });
}
