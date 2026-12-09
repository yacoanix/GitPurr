import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface RepoInfo {
  /** Working directory root, forward slashes, no trailing slash. */
  path: string;
  name: string;
  /** Current branch, `null` when HEAD is detached. */
  head: string | null;
  headSha: string | null;
  isDetached: boolean;
}

export interface LocalBranch {
  name: string;
  sha: string;
  isHead: boolean;
  upstream: string | null;
  ahead: number;
  behind: number;
}

export interface RemoteBranch {
  remote: string;
  name: string;
  fullName: string;
  sha: string;
}

export interface Tag {
  name: string;
  sha: string;
}

export interface Stash {
  index: number;
  message: string;
  sha: string;
}

export interface RefsInfo {
  local: LocalBranch[];
  remotes: RemoteBranch[];
  tags: Tag[];
  stashes: Stash[];
}

export interface RecentRepo {
  path: string;
  name: string;
  /** Unix timestamp in seconds. */
  lastOpened: number;
}

export function openRepository(path: string): Promise<RepoInfo> {
  return invoke<RepoInfo>("open_repository", { path });
}

/** Repository paths passed on the command line; returned once, then drained. */
export function getLaunchPaths(): Promise<string[]> {
  return invoke<string[]>("get_launch_paths");
}

export function getRecentRepos(): Promise<RecentRepo[]> {
  return invoke<RecentRepo[]>("get_recent_repos");
}

export function removeRecentRepo(path: string): Promise<void> {
  return invoke<void>("remove_recent_repo", { path });
}

export function listRefs(path: string): Promise<RefsInfo> {
  return invoke<RefsInfo>("list_refs", { path });
}

/** Extracts a readable message from a rejected `invoke` (`AppError` or anything else). */
export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error && typeof error === "object" && "message" in error) {
    return String((error as { message: unknown }).message);
  }
  return String(error);
}

/** Subscribes to paths forwarded by a second app launch. */
export function onOpenPaths(handler: (paths: string[]) => void): Promise<UnlistenFn> {
  return listen<string[]>("app://open-paths", (event) => handler(event.payload));
}
