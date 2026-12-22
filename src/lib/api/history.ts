import { invoke } from "@tauri-apps/api/core";
import type { TextEncodingArg } from "#lib/api/encoding.ts";
import type { FileStatus } from "#lib/api/diff.ts";

export interface HistoryEntry {
  sha: string;
  shortSha: string;
  summary: string;
  authorName: string;
  /** Unix seconds. */
  authorTime: number;
  /** Path of the file in this commit (the old path for deletions). */
  path: string;
  /** Previous path when the commit renamed the file. */
  oldPath: string | null;
  status: FileStatus;
  /** Lines this commit added to the file (0 for binary files). */
  additions: number;
  /** Lines this commit removed from the file (0 for binary files). */
  deletions: number;
}

export interface HistoryPage {
  entries: HistoryEntry[];
  hasMore: boolean;
  /** Commits walked so far; hand it back to get the next page. */
  scanned: number;
  /** Path tracked after the last walked commit; hand it back with `scanned`. */
  nextPath: string;
}

export interface BlameHunk {
  sha: string;
  shortSha: string;
  summary: string;
  authorName: string;
  /** Unix seconds. */
  authorTime: number;
  /** First line of the hunk (1-based). */
  startLine: number;
  lineCount: number;
  /** The commit is a root of the history. */
  boundary: boolean;
}

export interface BlameResult {
  /** Commit the file was read from. */
  sha: string;
  path: string;
  lines: string[];
  hunks: BlameHunk[];
  isBinary: boolean;
  /** The file has too many lines: nothing was computed. */
  tooLarge: boolean;
}

export interface HistoryCursor {
  scanned: number;
  trackedPath: string;
}

/** One page of the commits that changed `filePath` (renames followed), newest first. */
export function getFileHistory(
  path: string,
  filePath: string,
  startSha: string | null,
  cursor: HistoryCursor | null,
  limit?: number,
): Promise<HistoryPage> {
  return invoke<HistoryPage>("get_file_history", {
    path,
    filePath,
    startSha,
    scanned: cursor?.scanned,
    trackedPath: cursor?.trackedPath,
    limit,
  });
}

/** Paths of the files tracked at HEAD, in tree order. */
export function listRepoFiles(path: string): Promise<string[]> {
  return invoke<string[]>("list_repo_files", { path });
}

/** Per-line authorship of `filePath` as of `sha` (HEAD when `null`). */
export function getBlame(
  path: string,
  filePath: string,
  sha: string | null,
  encoding?: TextEncodingArg,
): Promise<BlameResult> {
  return invoke<BlameResult>("get_blame", { path, filePath, sha, encoding });
}
