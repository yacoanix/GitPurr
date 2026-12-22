import { errorMessage } from "#lib/api/repo.ts";
import {
  commit,
  getCommitTemplateInfo,
  getLastCommitMessage,
  type CommitIdentity,
} from "#lib/api/status.ts";
import { canCommit, composeMessage } from "#lib/components/staging/commit.ts";
import { t } from "#lib/i18n/index.ts";
import { beginBusy } from "#lib/stores/busy.svelte.ts";
import { getGraph, loadGraphFor } from "#lib/stores/graph.svelte.ts";
import { getRepoStatus } from "#lib/stores/status.svelte.ts";
import { getOrCreate } from "#lib/stores/registry.svelte.ts";

const DRAFT_PREFIX = "gitpurr.draft.";

interface Draft {
  summary: string;
  body: string;
}

function readDraft(path: string): Draft {
  try {
    const saved: unknown = JSON.parse(
      globalThis.localStorage?.getItem(DRAFT_PREFIX + path) ?? "null",
    );
    if (saved && typeof saved === "object") {
      const s = saved as Record<string, unknown>;
      return {
        summary: typeof s.summary === "string" ? s.summary : "",
        body: typeof s.body === "string" ? s.body : "",
      };
    }
  } catch {
    // Corrupt draft: start empty.
  }
  return { summary: "", body: "" };
}

function writeDraft(path: string, draft: Draft | null): void {
  try {
    const storage = globalThis.localStorage;
    if (!storage) return;
    if (!draft || (draft.summary === "" && draft.body === "")) {
      storage.removeItem(DRAFT_PREFIX + path);
    } else {
      storage.setItem(DRAFT_PREFIX + path, JSON.stringify(draft));
    }
  } catch {
    // Persistence is best-effort.
  }
}

/** Commit message draft, amend toggle and submission of one repository. */
export class RepoCommit {
  readonly path: string;
  summary = $state("");
  body = $state("");
  amend = $state(false);
  busy = $state(false);
  /** Last commit failure (git stderr, hook output). */
  error = $state<string | null>(null);
  identity = $state.raw<CommitIdentity | null>(null);

  /** Draft kept aside while the amend message is shown. */
  private aside: Draft | null = null;

  constructor(path: string) {
    this.path = path;
    const draft = readDraft(path);
    this.summary = draft.summary;
    this.body = draft.body;
  }

  get hasIdentity(): boolean {
    return !!this.identity?.name && !!this.identity?.email;
  }

  canCommit(stagedCount: number): boolean {
    return canCommit({
      summary: this.summary,
      stagedCount,
      amend: this.amend,
      busy: this.busy,
    });
  }

  setSummary(value: string): void {
    this.summary = value;
    this.persist();
  }

  setBody(value: string): void {
    this.body = value;
    this.persist();
  }

  private persist(): void {
    // The amend message is never stored as the draft.
    if (!this.amend) writeDraft(this.path, { summary: this.summary, body: this.body });
  }

  async loadIdentity(): Promise<void> {
    try {
      this.identity = await getCommitTemplateInfo(this.path);
    } catch {
      this.identity = null;
    }
  }

  /** Turns amend on (prefilling the last message) or off (restoring the draft). */
  async setAmend(on: boolean): Promise<void> {
    if (on === this.amend) return;
    this.error = null;
    if (on) {
      let message: string | null;
      try {
        message = await getLastCommitMessage(this.path);
      } catch (e) {
        this.error = errorMessage(e);
        return;
      }
      if (message === null) return;
      this.aside = { summary: this.summary, body: this.body };
      const [first, ...rest] = message.split("\n");
      this.summary = first;
      this.body = rest.join("\n").trim();
      this.amend = true;
    } else {
      const draft = this.aside ?? { summary: "", body: "" };
      this.aside = null;
      this.amend = false;
      this.summary = draft.summary;
      this.body = draft.body;
    }
  }

  clear(): void {
    this.summary = "";
    this.body = "";
    this.amend = false;
    this.aside = null;
    writeDraft(this.path, null);
  }

  /** Commits, then refreshes status and graph and selects the new HEAD commit. */
  async submit(): Promise<boolean> {
    const status = getRepoStatus(this.path);
    if (!this.canCommit(status.staged.length)) return false;
    this.busy = true;
    this.error = null;
    const endBusy = beginBusy(t("busy.commit"), { repo: this.path });
    try {
      const sha = await commit(this.path, composeMessage(this.summary, this.body), this.amend);
      this.clear();
      await status.refresh();
      await loadGraphFor(this.path);
      await getGraph(this.path).selectSha(sha);
      return true;
    } catch (e) {
      this.error = errorMessage(e);
      return false;
    } finally {
      this.busy = false;
      endBusy();
    }
  }
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const commits = new Map<string, RepoCommit>();

export function getRepoCommit(path: string): RepoCommit {
  return getOrCreate(commits, path, () => new RepoCommit(path));
}

/** Drops state of repositories that are no longer open (drafts stay in storage). */
export function pruneCommits(openPaths: string[]): void {
  for (const path of [...commits.keys()]) {
    if (!openPaths.includes(path)) commits.delete(path);
  }
}

/** Test helper. */
export function resetCommits(): void {
  commits.clear();
}
