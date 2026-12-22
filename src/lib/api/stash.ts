import { invoke } from "@tauri-apps/api/core";
import type { TextEncodingArg } from "#lib/api/encoding.ts";
import type { FileChange, FileDiff } from "#lib/api/diff.ts";
import type { OpResult } from "#lib/api/ops.ts";

export const stashSave = (
  path: string,
  message: string | null,
  includeUntracked: boolean,
  keepIndex: boolean,
  stagedOnly = false,
) => invoke<void>("stash_save", { path, message, includeUntracked, keepIndex, stagedOnly });

/**
 * Saves everything in a backup stash, then resets the working tree to HEAD (and removes the
 * untracked files when asked). Resolves with the message of the backup stash.
 */
export const discardAllChanges = (path: string, includeUntracked: boolean) =>
  invoke<string>("discard_all_changes", { path, includeUntracked });

export const stashApply = (path: string, index: number) =>
  invoke<OpResult>("stash_apply", { path, index });

export const stashPop = (path: string, index: number) =>
  invoke<OpResult>("stash_pop", { path, index });

export const stashDrop = (path: string, index: number) =>
  invoke<void>("stash_drop", { path, index });

export const stashBranch = (path: string, index: number, branchName: string) =>
  invoke<void>("stash_branch", { path, index, branchName });

/** Untracked files saved in the stash commit `sha` (empty when it has none). */
export const getStashUntracked = (path: string, sha: string) =>
  invoke<FileChange[]>("get_stash_untracked", { path, sha });

/** Line diff of one untracked file saved in the stash commit `sha`. */
export const getStashUntrackedDiff = (
  path: string,
  sha: string,
  filePath: string,
  ignoreWhitespace = false,
  contextLines?: number,
  encoding?: TextEncodingArg,
) =>
  invoke<FileDiff>("get_stash_untracked_diff", {
    path,
    sha,
    filePath,
    contextLines,
    ignoreWhitespace,
    encoding,
  });
