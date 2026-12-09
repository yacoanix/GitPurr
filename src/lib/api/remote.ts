import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { OpResult } from "$lib/api/ops";

export type PullMode = "ff-only" | "merge" | "rebase";
export type ForceMode = "none" | "withLease";

export interface RemoteInfo {
  name: string;
  fetchUrl: string;
  pushUrl: string;
}

export type NetworkOp = "fetch" | "pull" | "push";

/** Phase keys emitted by the backend while a network command runs. */
export type ProgressPhase =
  "enumerating" | "counting" | "compressing" | "receiving" | "writing" | "resolving" | "checking";

export interface ProgressEvent {
  path: string;
  op: NetworkOp;
  phase: ProgressPhase;
  percent: number;
}

export const PROGRESS_EVENT = "op://progress";

export const fetchRemote = (path: string, remote: string | null, prune: boolean) =>
  invoke<void>("fetch", { path, remote, prune });

export const pull = (path: string, mode: PullMode | null) =>
  invoke<OpResult>("pull", { path, mode });

export interface PushOptions {
  branch?: string | null;
  remote?: string | null;
  setUpstream?: boolean;
  force?: ForceMode;
}

export const push = (path: string, options: PushOptions = {}) =>
  invoke<void>("push", {
    path,
    branch: options.branch ?? null,
    remote: options.remote ?? null,
    setUpstream: options.setUpstream ?? false,
    force: options.force ?? "none",
  });

export const listRemotes = (path: string) => invoke<RemoteInfo[]>("list_remotes", { path });

export const addRemote = (path: string, name: string, url: string) =>
  invoke<void>("add_remote", { path, name, url });

export const removeRemote = (path: string, name: string) =>
  invoke<void>("remove_remote", { path, name });

export const renameRemote = (path: string, old: string, newName: string) =>
  invoke<void>("rename_remote", { path, old, new: newName });

export const setRemoteUrl = (path: string, name: string, url: string) =>
  invoke<void>("set_remote_url", { path, name, url });

/** Subscribes to progress of fetch / pull / push. */
export function onProgress(handler: (event: ProgressEvent) => void): Promise<UnlistenFn> {
  return listen<ProgressEvent>(PROGRESS_EVENT, (e) => handler(e.payload));
}
