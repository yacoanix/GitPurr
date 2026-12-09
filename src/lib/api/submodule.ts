import { invoke } from "@tauri-apps/api/core";

export type SubmoduleState = "upToDate" | "modified" | "uninitialized" | "outOfSync";

export interface SubmoduleInfo {
  name: string;
  /** Path relative to the repository root. */
  path: string;
  /** Absolute working directory (forward slashes). */
  absPath: string;
  url: string | null;
  /** Commit the superproject records. */
  recordedSha: string | null;
  /** Commit currently checked out in the submodule. */
  checkedOutSha: string | null;
  state: SubmoduleState;
}

export const listSubmodules = (path: string) =>
  invoke<SubmoduleInfo[]>("list_submodules", { path });

export const initUpdateSubmodule = (path: string, submodule: string) =>
  invoke<void>("init_update_submodule", { path, submodule });

export const updateSubmodule = (path: string, submodule: string) =>
  invoke<void>("update_submodule", { path, submodule });

/** Working directory of an initialized submodule, to open it as a repository. */
export const getSubmoduleWorkdir = (path: string, submodule: string) =>
  invoke<string>("get_submodule_workdir", { path, submodule });
