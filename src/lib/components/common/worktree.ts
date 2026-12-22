import type { WorktreeBranch } from "#lib/api/worktree.ts";
import type { ValueValidator } from "./validation";

/** Describes the "add worktree" dialog (see `WorktreeDialog.svelte`). */
export interface WorktreeConfig {
  /** Local branches that can still be checked out in a new worktree. */
  branches: string[];
  /** Validates the name of a new branch. */
  validate: ValueValidator;
  /** Folder the repository lives in, used to suggest a location. */
  repoPath: string;
}

export interface WorktreeResult {
  dir: string;
  branch: WorktreeBranch;
}

/** Branches not checked out in any worktree (git refuses to check one out twice). */
export function freeBranches(
  branches: readonly string[],
  worktrees: readonly { branch: string | null }[],
): string[] {
  const taken = new Set(worktrees.map((w) => w.branch));
  return branches.filter((b) => !taken.has(b));
}

/** Folder name for a branch: slashes and other awkward characters become dashes. */
export function folderName(branch: string): string {
  const clean = branch
    .trim()
    .replace(/[^A-Za-z0-9._-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return clean || "worktree";
}

/** `parent/<branch folder>` with forward slashes. */
export function suggestPath(parent: string, branch: string): string {
  const base = parent.replace(/[\\/]+$/, "");
  return `${base}/${folderName(branch)}`;
}

/** Folder next to the repository, e.g. `/work/app` + `feature/x` gives `/work/app-feature-x`. */
export function defaultPath(repoPath: string, branch: string): string {
  const clean = repoPath.replace(/[\\/]+$/, "");
  return `${clean}-${folderName(branch)}`;
}

/** The dialog can be submitted. */
export function worktreeReady(
  mode: "new" | "existing",
  dir: string,
  name: string,
  existing: string,
  nameValid: boolean,
): boolean {
  if (dir.trim() === "") return false;
  return mode === "new" ? name.trim() !== "" && nameValid : existing !== "";
}
