import { invoke } from "@tauri-apps/api/core";
import type { OpResult } from "$lib/api/ops";

export const stashSave = (
  path: string,
  message: string | null,
  includeUntracked: boolean,
  keepIndex: boolean,
) => invoke<void>("stash_save", { path, message, includeUntracked, keepIndex });

export const stashApply = (path: string, index: number) =>
  invoke<OpResult>("stash_apply", { path, index });

export const stashPop = (path: string, index: number) =>
  invoke<OpResult>("stash_pop", { path, index });

export const stashDrop = (path: string, index: number) =>
  invoke<void>("stash_drop", { path, index });

export const stashBranch = (path: string, index: number, branchName: string) =>
  invoke<void>("stash_branch", { path, index, branchName });
