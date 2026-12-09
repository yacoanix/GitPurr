import {
  listPullRequests,
  repoHostingInfo,
  type HostingInfo,
  type PullRequest,
} from "$lib/api/pullrequests";
import { bySourceBranch, statusForError, type PrListStatus } from "./pullrequests";

/** Kind and message of a failed call, as thrown by the backend. */
function errorParts(e: unknown): { kind: string | null; message: string } {
  if (e && typeof e === "object" && "message" in e) {
    const { kind, message } = e as { kind?: unknown; message: unknown };
    return { kind: typeof kind === "string" ? kind : null, message: String(message) };
  }
  return { kind: null, message: String(e) };
}

/** Open pull requests of the hosting repository of one repository (sidebar section, ref pills). */
export class RepoPullRequests {
  readonly path: string;
  status = $state<PrListStatus>("idle");
  hosting = $state.raw<HostingInfo | null>(null);
  prs = $state.raw<PullRequest[]>([]);
  errorKind = $state<string | null>(null);
  errorMessage = $state("");
  /** Open pull requests by the branch they come from. */
  bySource = $derived(bySourceBranch(this.prs));
  private generation = 0;

  constructor(path: string) {
    this.path = path;
  }

  /** The list was read at least once (successfully or not). */
  get loaded(): boolean {
    return this.status !== "idle" && this.status !== "loading";
  }

  /** Loads on first use only. */
  async ensureLoaded(): Promise<void> {
    if (this.status === "idle") await this.refresh();
  }

  /** Reads the hosting repository and its open pull requests. Never throws. */
  async refresh(): Promise<void> {
    const generation = ++this.generation;
    this.status = "loading";
    try {
      const hosting = await repoHostingInfo(this.path);
      if (generation !== this.generation) return;
      this.hosting = hosting;
      if (!hosting) {
        this.prs = [];
        this.status = "none";
        return;
      }
      if (!hosting.accountId) {
        this.prs = [];
        this.errorKind = "noAccount";
        this.status = "noAccount";
        return;
      }
      const prs = await listPullRequests(this.path, "open");
      if (generation !== this.generation) return;
      this.prs = prs;
      this.errorKind = null;
      this.errorMessage = "";
      this.status = "ready";
    } catch (e) {
      if (generation !== this.generation) return;
      const { kind, message } = errorParts(e);
      this.errorKind = kind;
      this.errorMessage = message;
      this.status = statusForError(kind);
      if (this.status === "error") this.prs = [];
    }
  }

  /** Refresh after a fetch, only for repositories whose list was already read. */
  refreshAfterFetch(): void {
    if (this.loaded) void this.refresh();
  }

  /** Drops the result of a call still in flight. */
  dispose(): void {
    this.generation++;
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const stores = new Map<string, RepoPullRequests>();

export function getPullRequests(path: string): RepoPullRequests {
  let value = stores.get(path);
  if (!value) {
    value = new RepoPullRequests(path);
    stores.set(path, value);
  }
  return value;
}

/** After a fetch of `path`: the list changes with new branches and merged pull requests. */
export function pullRequestsAfterFetch(path: string): void {
  stores.get(path)?.refreshAfterFetch();
}

/** Drops state of repositories that are no longer open. */
export function prunePullRequests(openPaths: string[]): void {
  for (const path of [...stores.keys()]) {
    if (!openPaths.includes(path)) {
      stores.get(path)?.dispose();
      stores.delete(path);
    }
  }
}

/** Test helper. */
export function resetPullRequests(): void {
  for (const s of stores.values()) s.dispose();
  stores.clear();
}
