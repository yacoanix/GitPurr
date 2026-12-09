import { invoke } from "@tauri-apps/api/core";

export interface WorktreeInfo {
  /** Absolute path (forward slashes). */
  path: string;
  /** Checked-out branch, `null` when detached. */
  branch: string | null;
  headSha: string | null;
  isMain: boolean;
  /** The worktree the tab is showing. */
  isCurrent: boolean;
  locked: boolean;
  lockReason: string | null;
  /** Its directory is gone: pruning removes the entry. */
  prunable: boolean;
}

export type WorktreeBranch =
  { kind: "new"; name: string; start: string | null } | { kind: "existing"; name: string };

export const listWorktrees = (path: string) => invoke<WorktreeInfo[]>("list_worktrees", { path });

export const addWorktree = (path: string, dir: string, branch: WorktreeBranch) =>
  invoke<void>("add_worktree", { path, dir, branch });

export const removeWorktree = (path: string, worktree: string, force: boolean) =>
  invoke<void>("remove_worktree", { path, worktree, force });

export const pruneWorktrees = (path: string) => invoke<void>("prune_worktrees", { path });
