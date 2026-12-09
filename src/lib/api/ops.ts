import { invoke } from "@tauri-apps/api/core";

export type OpStatus = "ok" | "conflicts";

/** Outcome of an operation that can stop on conflicts. */
export interface OpResult {
  status: OpStatus;
}

export type OperationKind = "none" | "merge" | "rebase" | "cherryPick" | "revert";

export interface OperationState {
  kind: OperationKind;
  conflictedFiles: string[];
  /** Current branch (merged into / being rebased), when known. */
  head: string | null;
  /** The other side: merged ref, rebase target or picked/reverted commit. */
  onto: string | null;
}

export type ResetMode = "soft" | "mixed" | "hard";
export type FastForward = "ff" | "no-ff" | "ff-only";
export type ConflictSide = "ours" | "theirs";

export interface ConflictVersions {
  /** `null` when the file did not exist on that side. */
  base: string | null;
  ours: string | null;
  theirs: string | null;
  /** Working file including the conflict markers. */
  merged: string;
  isBinary: boolean;
}

export interface NameCheck {
  valid: boolean;
  exists: boolean;
  error: string | null;
}

export const IDLE_STATE: OperationState = {
  kind: "none",
  conflictedFiles: [],
  head: null,
  onto: null,
};

export const checkoutBranch = (path: string, name: string) =>
  invoke<void>("checkout_branch", { path, name });

export const checkoutRemoteBranch = (path: string, remoteRef: string) =>
  invoke<void>("checkout_remote_branch", { path, remoteRef });

export const checkoutCommit = (path: string, sha: string) =>
  invoke<void>("checkout_commit", { path, sha });

export const createBranch = (path: string, name: string, startPoint: string, checkout: boolean) =>
  invoke<void>("create_branch", { path, name, startPoint, checkout });

export const renameBranch = (path: string, old: string, newName: string) =>
  invoke<void>("rename_branch", { path, old, new: newName });

export const deleteBranch = (path: string, name: string, force: boolean) =>
  invoke<void>("delete_branch", { path, name, force });

export const deleteRemoteBranch = (path: string, remote: string, name: string) =>
  invoke<void>("delete_remote_branch", { path, remote, name });

export const setUpstream = (path: string, branch: string, upstream: string) =>
  invoke<void>("set_upstream", { path, branch, upstream });

export const createTag = (path: string, name: string, sha: string, message?: string) =>
  invoke<void>("create_tag", { path, name, sha, message: message ?? null });

export const deleteTag = (path: string, name: string) => invoke<void>("delete_tag", { path, name });

export const cherryPick = (path: string, sha: string) =>
  invoke<OpResult>("cherry_pick", { path, sha });

export const revert = (path: string, sha: string) => invoke<OpResult>("revert", { path, sha });

export const reset = (path: string, sha: string, mode: ResetMode) =>
  invoke<void>("reset", { path, sha, mode });

export const merge = (path: string, target: string, ff: FastForward = "ff") =>
  invoke<OpResult>("merge", { path, target, ff });

export const rebase = (path: string, onto: string) => invoke<OpResult>("rebase", { path, onto });

export const getOperationState = (path: string) =>
  invoke<OperationState>("get_operation_state", { path });

export const continueOperation = (path: string) => invoke<OpResult>("continue_operation", { path });

export const abortOperation = (path: string) => invoke<void>("abort_operation", { path });

export const skipOperation = (path: string) => invoke<OpResult>("skip_operation", { path });

export const markResolved = (path: string, paths: string[]) =>
  invoke<void>("mark_resolved", { path, paths });

export const resolveWith = (path: string, file: string, side: ConflictSide) =>
  invoke<void>("resolve_with", { path, file, side });

export const getConflictVersions = (path: string, file: string) =>
  invoke<ConflictVersions>("get_conflict_versions", { path, file });

export const validateBranchName = (path: string, name: string) =>
  invoke<NameCheck>("validate_branch_name", { path, name });

export const validateTagName = (path: string, name: string) =>
  invoke<NameCheck>("validate_tag_name", { path, name });
