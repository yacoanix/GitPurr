import { invoke } from "@tauri-apps/api/core";

export type FileStatus = "added" | "modified" | "deleted" | "renamed" | "copied" | "typechange";

export interface FileChange {
  path: string;
  oldPath: string | null;
  status: FileStatus;
  additions: number;
  deletions: number;
  isBinary: boolean;
}

export interface DiffStats {
  filesChanged: number;
  additions: number;
  deletions: number;
}

export interface CommitDetail {
  sha: string;
  summary: string;
  /** Message without the summary, trimmed. */
  body: string;
  authorName: string;
  authorEmail: string;
  /** Unix seconds. */
  authorTime: number;
  committerName: string;
  committerEmail: string;
  committerTime: number;
  parents: string[];
  files: FileChange[];
  stats: DiffStats;
}

export type DiffLineKind = "context" | "add" | "del" | "meta";

export interface DiffLine {
  kind: DiffLineKind;
  oldNo: number | null;
  newNo: number | null;
  content: string;
}

export interface Hunk {
  header: string;
  oldStart: number;
  oldLines: number;
  newStart: number;
  newLines: number;
  lines: DiffLine[];
}

export interface FileDiff {
  path: string;
  oldPath: string | null;
  status: FileStatus;
  isBinary: boolean;
  hunks: Hunk[];
  /** The backend capped the number of lines. */
  truncated: boolean;
}

/** Metadata, changed files and totals of a commit (first parent diff). */
export function getCommitDetail(path: string, sha: string): Promise<CommitDetail> {
  return invoke<CommitDetail>("get_commit_detail", { path, sha });
}

/** Line diff of one file of a commit. */
export function getFileDiff(
  path: string,
  sha: string,
  filePath: string,
  contextLines?: number,
): Promise<FileDiff> {
  return invoke<FileDiff>("get_file_diff", { path, sha, filePath, contextLines });
}

/** Row indices (graph order) of the commits matching `query`. */
export function searchCommits(path: string, query: string, limit?: number): Promise<number[]> {
  return invoke<number[]>("search_commits", { path, query, limit });
}
