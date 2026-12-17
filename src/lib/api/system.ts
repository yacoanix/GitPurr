import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

export interface GitVersion {
  path: string;
  version: string;
  /** The user-configured executable, when set (it may not be the one in use). */
  customPath: string | null;
  meetsMinimum: boolean;
  minVersion: string;
}

export interface Identity {
  name: string | null;
  email: string | null;
}

export interface GitIdentity {
  global: Identity;
  /** `null` when no repository is open. */
  local: Identity | null;
}

export const gitVersion = () => invoke<GitVersion>("git_version");

export const gitIdentity = (path: string | null) => invoke<GitIdentity>("git_identity", { path });

export const revealInExplorer = (path: string) => invoke<void>("reveal_in_explorer", { path });

export const openInTerminal = (path: string) => invoke<void>("open_in_terminal", { path });

/** Opens an http(s) URL in the default browser. */
export function openExternal(url: string): Promise<void> {
  if (!/^https?:\/\//i.test(url))
    return Promise.reject(new Error("only http(s) links are allowed"));
  return openUrl(url);
}

export interface GitCheck {
  /** A git executable was found. */
  available: boolean;
  version: string | null;
  path: string | null;
  /** False when git is older than the supported minimum. */
  meetsMinimum: boolean;
  minVersion: string;
  /** Global identity; missing values mean commits would fail. */
  identity: Identity;
}

/** Startup check of the git installation; never rejects because git is missing. */
export const gitCheck = () => invoke<GitCheck>("git_check");

/** Saves `user.name` and `user.email` in the global git configuration. */
export const setGitIdentity = (name: string, email: string) =>
  invoke<void>("set_git_identity", { name, email });

/** Saves user.name / user.email in the repository's own git config. */
export const setRepoIdentity = (path: string, name: string, email: string) =>
  invoke<void>("set_repo_identity", { path, name, email });

/** Removes the repository's own identity so the global one applies again. */
export const clearRepoIdentity = (path: string) => invoke<void>("clear_repo_identity", { path });

/** Looks for git again (fresh PATH, known locations) without restarting the app. */
export const gitRecheck = () => invoke<GitCheck>("git_recheck");

/** Sets the git executable to use, or `null` to go back to automatic detection. */
export const setGitPath = (path: string | null) => invoke<GitVersion>("set_git_path", { path });

export type InstallMethod = "winget" | "pkexec" | "manual";

export interface InstallPlan {
  method: InstallMethod;
  /** Command to run by hand (Linux), when known. */
  command: string | null;
}

export const gitInstallPlan = () => invoke<InstallPlan>("git_install_plan");

/** Installs git and resolves with the new check; rejects with the installer error. */
export const gitInstall = () => invoke<GitCheck>("git_install");

/** Subscribes to the installer output lines. */
export const onGitInstallProgress = (cb: (line: string) => void): Promise<UnlistenFn> =>
  listen<string>("git-install://progress", (e) => cb(e.payload));
