import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ProgressPhase } from "#lib/api/remote.ts";

export interface CloneOptions {
  url: string;
  /** Existing folder the repository folder is created in. */
  parent: string;
  /** Name of the folder to create inside `parent`. */
  name: string;
  branch: string | null;
  /** Shallow clone depth. */
  depth: number | null;
  recurseSubmodules: boolean;
}

export interface CloneProgressEvent {
  id: string;
  phase: ProgressPhase;
  percent: number;
}

export interface InitOptions {
  dir: string;
  branch: string;
  /** Id of a built-in `.gitignore` template. */
  gitignore: string | null;
  readme: boolean;
  initialCommit: boolean;
}

export interface InitTemplate {
  id: string;
  name: string;
}

export const CLONE_PROGRESS_EVENT = "clone://progress";

/** Clones a repository; resolves with the path of the new working directory. */
export const cloneRepository = (id: string, options: CloneOptions) =>
  invoke<string>("clone_repository", { id, options });

/** Stops a running clone and removes its partial folder. */
export const cancelClone = (id: string) => invoke<boolean>("cancel_clone", { id });

export const initRepository = (options: InitOptions) =>
  invoke<string>("init_repository", { options });

export const listInitTemplates = () => invoke<InitTemplate[]>("list_init_templates");

/** `init.defaultBranch` from the git configuration, or `main`. */
export const defaultBranchName = () => invoke<string>("default_branch_name");

export function onCloneProgress(handler: (event: CloneProgressEvent) => void): Promise<UnlistenFn> {
  return listen<CloneProgressEvent>(CLONE_PROGRESS_EVENT, (e) => handler(e.payload));
}
