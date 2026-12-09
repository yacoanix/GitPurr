import { invoke } from "@tauri-apps/api/core";
import type { FileStatus } from "$lib/api/diff";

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

/** Per-line authorship of `filePath` as of `sha` (HEAD when `null`). */
export function getBlame(path: string, filePath: string, sha: string | null): Promise<BlameResult> {
  return invoke<BlameResult>("get_blame", { path, filePath, sha });
}
