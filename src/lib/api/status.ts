import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { TextEncodingArg } from "#lib/api/encoding.ts";
import type { FileChange, FileDiff } from "#lib/api/diff.ts";

export interface WorkingStatus {
  staged: FileChange[];
  unstaged: FileChange[];
  conflicted: string[];
  untrackedCount: number;
}

export interface CommitIdentity {
  name: string | null;
  email: string | null;
}

export type PatchAction = "stage" | "unstage" | "discard";

export type RepoChangeKind = "workdir" | "index" | "refs" | "head";

export interface RepoChangedEvent {
  /** Repository path as passed to `watchRepo`. */
  path: string;
  kind: RepoChangeKind;
}

export const REPO_CHANGED_EVENT = "repo://changed";

export function getStatus(path: string): Promise<WorkingStatus> {
  return invoke<WorkingStatus>("get_status", { path });
}

/** Diff of a working tree file: HEAD vs index when `staged`, otherwise index vs working tree. */
export function getWorkingDiff(
  path: string,
  filePath: string,
  staged: boolean,
  ignoreWhitespace = false,
  contextLines?: number,
  encoding?: TextEncodingArg,
): Promise<FileDiff> {
  return invoke<FileDiff>("get_working_diff", {
    path,
    filePath,
    staged,
    contextLines,
    ignoreWhitespace,
    encoding,
  });
}

export function stageFiles(path: string, paths: string[]): Promise<void> {
  return invoke<void>("stage_files", { path, paths });
}

export function unstageFiles(path: string, paths: string[]): Promise<void> {
  return invoke<void>("unstage_files", { path, paths });
}

export function stageAll(path: string): Promise<void> {
  return invoke<void>("stage_all", { path });
}

export function unstageAll(path: string): Promise<void> {
  return invoke<void>("unstage_all", { path });
}

export function discardFiles(path: string, paths: string[]): Promise<void> {
  return invoke<void>("discard_files", { path, paths });
}

export interface PatchSelection {
  filePath: string;
  /** Side of the working diff the hunk comes from. */
  staged: boolean;
  hunkIndex: number;
  /** Header of the hunk as displayed; the backend rejects the call if it changed. */
  hunkHeader?: string;
  /** Indices into the hunk lines; omit for the whole hunk. */
  lineIndices?: number[];
  action: PatchAction;
  /** Text encoding the diff was shown with (hunk headers and UTF-16 files depend on it). */
  encoding?: TextEncodingArg;
}

export function applyPatchSelection(path: string, selection: PatchSelection): Promise<void> {
  return invoke<void>("apply_patch_selection", { path, ...selection });
}

/** Deletes a leftover `.git/index.lock`; only call after the user confirmed it is stale. */
export function removeIndexLock(path: string): Promise<void> {
  return invoke<void>("remove_index_lock", { path });
}

/** Commits the index (or amends HEAD) and returns the new commit sha. */
export function commit(path: string, message: string, amend: boolean): Promise<string> {
  return invoke<string>("commit", { path, message, amend });
}

export function getLastCommitMessage(path: string): Promise<string | null> {
  return invoke<string | null>("get_last_commit_message", { path });
}

export function getCommitTemplateInfo(path: string): Promise<CommitIdentity> {
  return invoke<CommitIdentity>("get_commit_template_info", { path });
}

export function watchRepo(path: string): Promise<void> {
  return invoke<void>("watch_repo", { path });
}

export function unwatchRepo(path: string): Promise<void> {
  return invoke<void>("unwatch_repo", { path });
}

/** Subscribes to file watcher notifications. */
export function onRepoChanged(handler: (event: RepoChangedEvent) => void): Promise<UnlistenFn> {
  return listen<RepoChangedEvent>(REPO_CHANGED_EVENT, (e) => handler(e.payload));
}
