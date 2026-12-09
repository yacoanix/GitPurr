import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

export interface GitVersion {
  path: string;
  version: string;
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
  /** Global identity; missing values mean commits would fail. */
  identity: Identity;
}

/** Startup check of the git installation; never rejects because git is missing. */
export const gitCheck = () => invoke<GitCheck>("git_check");

/** Saves `user.name` and `user.email` in the global git configuration. */
export const setGitIdentity = (name: string, email: string) =>
  invoke<void>("set_git_identity", { name, email });
