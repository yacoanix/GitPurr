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

export type CleanupStatus = "merged" | "gone";

export interface CleanupCandidate {
  name: string;
  sha: string;
  /** Unix seconds. */
  lastCommitTime: number;
  summary: string;
  status: CleanupStatus;
  /** Commits of the branch that the base does not contain. */
  unmerged: number;
}

export interface CleanupList {
  base: string;
  /** Branches that can be chosen as base. */
  bases: string[];
  candidates: CleanupCandidate[];
}

export interface BranchToDelete {
  name: string;
  /** Tip the user saw; a branch that moved since is left alone. */
  sha: string;
  /** Delete even when the base does not contain the tip. */
  force: boolean;
}

export type DeleteFailure =
  | { kind: "missing" | "moved" | "checkedOut" | "protected" | "notMerged" }
  | { kind: "git"; message: string };

export interface DeleteResult {
  name: string;
  sha: string;
  /** `null` when the branch was deleted. */
  failure: DeleteFailure | null;
}

export const listCleanupCandidates = (path: string, base: string | null) =>
  invoke<CleanupList>("list_cleanup_candidates", { path, base });

export const deleteBranches = (path: string, base: string | null, branches: BranchToDelete[]) =>
  invoke<DeleteResult[]>("delete_branches", { path, base, branches });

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

/** Writes the hand-resolved content of a conflicted file (not staged). */
export const saveConflictResolution = (path: string, file: string, content: string) =>
  invoke<void>("save_conflict_resolution", { path, file, content });

export const validateBranchName = (path: string, name: string) =>
  invoke<NameCheck>("validate_branch_name", { path, name });

export const validateTagName = (path: string, name: string) =>
  invoke<NameCheck>("validate_tag_name", { path, name });

// ---------------------------------------------------------- history editing

export type TodoAction = "pick" | "reword" | "edit" | "squash" | "fixup" | "drop";

/** One line of the rebase todo, oldest commit first. */
export interface TodoEntry {
  sha: string;
  action: TodoAction;
  /** New message of the resulting commit (reword, or the first commit of a squash group). */
  message: string | null;
}

export interface RebaseCommit {
  sha: string;
  shortSha: string;
  summary: string;
  message: string;
  author: string;
  time: number;
  /** Already in the upstream branch: rewriting it needs a force push. */
  pushed: boolean;
}

export interface RebasePlan {
  base: string | null;
  branch: string;
  upstream: string | null;
  /** Oldest first, like the rebase todo. */
  commits: RebaseCommit[];
  hasMerges: boolean;
  dirty: boolean;
}

export type QuickAction = "reword" | "squash-into-parent" | "drop" | "move-up" | "move-down";

export interface RewriteScope {
  isHead: boolean;
  onBranch: boolean;
  isMerge: boolean;
  hasParent: boolean;
  pushed: boolean;
  parentPushed: boolean;
  dirty: boolean;
  message: string;
}

export type JournalKind =
  "commit" | "amend" | "reset" | "merge" | "pull" | "rebase" | "cherryPick" | "revert" | "rewrite";

export interface JournalEntryInfo {
  kind: JournalKind;
  branch: string | null;
  /** Position the step moves HEAD to. */
  target: string;
  /** Runs `reset --keep`: uncommitted changes need confirmation. */
  keep: boolean;
}

export interface UndoInfo {
  undo: JournalEntryInfo | null;
  redo: JournalEntryInfo | null;
  dirty: boolean;
}

export const IDLE_UNDO: UndoInfo = { undo: null, redo: null, dirty: false };

export const getRebasePlan = (path: string, base: string | null) =>
  invoke<RebasePlan>("get_rebase_plan", { path, base });

export const rebaseInteractive = (
  path: string,
  base: string | null,
  entries: TodoEntry[],
  autostash: boolean,
) => invoke<OpResult>("rebase_interactive", { path, base, entries, autostash });

export const quickRewrite = (
  path: string,
  sha: string,
  action: QuickAction,
  message: string | null,
  autostash: boolean,
) => invoke<OpResult>("quick_rewrite", { path, sha, action, message, autostash });

export const getRewriteScope = (path: string, sha: string) =>
  invoke<RewriteScope>("get_rewrite_scope", { path, sha });

export const getUndoInfo = (path: string) => invoke<UndoInfo>("get_undo_info", { path });

export const undoLast = (path: string, force: boolean) =>
  invoke<{ kind: JournalKind }>("undo_last", { path, force });

export const redoLast = (path: string, force: boolean) =>
  invoke<{ kind: JournalKind }>("redo_last", { path, force });

// ------------------------------------------------------------ tags, ignore

export interface TagDetails {
  name: string;
  annotated: boolean;
  /** Commit the tag finally points at. */
  targetSha: string;
  taggerName: string | null;
  taggerEmail: string | null;
  /** Unix seconds. */
  taggerTime: number | null;
  message: string;
}

export const getTagDetails = (path: string, name: string) =>
  invoke<TagDetails>("get_tag_details", { path, name });

export type IgnoreKind = "file" | "extension" | "folder";

/** Appends a pattern for `file` to `.gitignore`; resolves with the pattern written. */
export const addToGitignore = (path: string, kind: IgnoreKind, file: string) =>
  invoke<string>("add_to_gitignore", { path, kind, file });
