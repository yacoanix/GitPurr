import type { TextEncodingArg } from "#lib/api/encoding.ts";
import { invoke } from "@tauri-apps/api/core";

export type FileStatus = "added" | "modified" | "deleted" | "renamed" | "copied" | "typechange";

export interface FileChange {
  path: string;
  oldPath: string | null;
  status: FileStatus;
  additions: number;
  deletions: number;
  isBinary: boolean;
  /** Set for a submodule entry: a commit range instead of a line diff. */
  submodule?: SubmoduleChange | null;
}

/** Commit range of a changed submodule pointer (`null`: absent on that side). */
export interface SubmoduleChange {
  oldSha: string | null;
  newSha: string | null;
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
  /** Set for a submodule entry: no hunks, only a commit range. */
  submodule?: SubmoduleChange | null;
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
  ignoreWhitespace = false,
  contextLines?: number,
  encoding?: TextEncodingArg,
): Promise<FileDiff> {
  return invoke<FileDiff>("get_file_diff", {
    path,
    sha,
    filePath,
    contextLines,
    ignoreWhitespace,
    encoding,
  });
}

export interface CommitBrief {
  sha: string;
  shortSha: string;
  summary: string;
  authorName: string;
  /** Unix seconds. */
  authorTime: number;
}

/** Files changed between two commits (`from` is the base, `to` the target). */
export interface CompareDetail {
  from: CommitBrief;
  to: CommitBrief;
  files: FileChange[];
  stats: DiffStats;
}

/** Files changed between two commits. */
export function getCompareDetail(path: string, from: string, to: string): Promise<CompareDetail> {
  return invoke<CompareDetail>("get_compare_detail", { path, from, to });
}

/** Line diff of one file between two commits. */
export function getCompareFileDiff(
  path: string,
  from: string,
  to: string,
  filePath: string,
  ignoreWhitespace = false,
  contextLines?: number,
  encoding?: TextEncodingArg,
): Promise<FileDiff> {
  return invoke<FileDiff>("get_compare_file_diff", {
    path,
    from,
    to,
    filePath,
    contextLines,
    ignoreWhitespace,
    encoding,
  });
}

/** Row indices (graph order) of the commits matching `query`. */
export function searchCommits(path: string, query: string, limit?: number): Promise<number[]> {
  return invoke<number[]>("search_commits", { path, query, limit });
}
