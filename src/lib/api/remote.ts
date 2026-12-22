import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { OpResult } from "#lib/api/ops.ts";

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
  | "enumerating"
  | "counting"
  | "compressing"
  | "receiving"
  | "writing"
  | "resolving"
  | "checking"
  | "updating";

export interface ProgressEvent {
  path: string;
  op: NetworkOp;
  phase: ProgressPhase;
  percent: number;
}

export const PROGRESS_EVENT = "op://progress";

/** Fresh id to register a fetch, pull or push under, so that it can be cancelled. */
export const newJobId = (): string => crypto.randomUUID();

/** Stops the running fetch, pull or push registered under `id`; its call fails with `cancelled`. */
export const cancelOperation = (id: string) => invoke<boolean>("cancel_operation", { id });

export const fetchRemote = (
  path: string,
  remote: string | null,
  prune: boolean,
  jobId: string | null = null,
) => invoke<void>("fetch", { path, remote, prune, jobId });

/** `autostash` stashes local changes before the pull and re-applies them afterwards. */
export const pull = (
  path: string,
  mode: PullMode | null,
  autostash: boolean,
  jobId: string | null = null,
) => invoke<OpResult>("pull", { path, mode, autostash, jobId });

export interface PushOptions {
  branch?: string | null;
  remote?: string | null;
  setUpstream?: boolean;
  force?: ForceMode;
}

export const push = (path: string, options: PushOptions = {}, jobId: string | null = null) =>
  invoke<void>("push", {
    path,
    branch: options.branch ?? null,
    remote: options.remote ?? null,
    setUpstream: options.setUpstream ?? false,
    force: options.force ?? "none",
    jobId,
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

/** Pushes one tag (to `origin` or the only remote when `remote` is `null`). */
export const pushTag = (path: string, name: string, remote: string | null = null) =>
  invoke<void>("push_tag", { path, name, remote });

export const pushAllTags = (path: string, remote: string | null = null) =>
  invoke<void>("push_all_tags", { path, remote });

/** Deletes the tag on the remote; the local tag stays. */
export const deleteRemoteTag = (path: string, name: string, remote: string | null = null) =>
  invoke<void>("delete_remote_tag", { path, name, remote });

/** Subscribes to progress of fetch / pull / push. */
export function onProgress(handler: (event: ProgressEvent) => void): Promise<UnlistenFn> {
  return listen<ProgressEvent>(PROGRESS_EVENT, (e) => handler(e.payload));
}
