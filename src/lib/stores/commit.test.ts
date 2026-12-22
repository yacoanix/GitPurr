import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/status.ts", () => ({
  commit: vi.fn(),
  getLastCommitMessage: vi.fn(),
  getCommitTemplateInfo: vi.fn(),
}));
vi.mock("#lib/api/repo.ts", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
const selectSha = vi.fn(async () => true);
vi.mock("#lib/stores/graph.svelte.ts", () => ({
  getGraph: vi.fn(() => ({ selectSha })),
  loadGraphFor: vi.fn(async () => {}),
}));
const refresh = vi.fn(async () => {});
const statusState = { staged: [{ path: "a.txt" }] as object[], refresh };
vi.mock("#lib/stores/status.svelte.ts", () => ({ getRepoStatus: vi.fn(() => statusState) }));

import * as api from "#lib/api/status.ts";
import { loadGraphFor } from "#lib/stores/graph.svelte.ts";
import { getRepoCommit, resetCommits } from "./commit.svelte";

const storage = new Map<string, string>();

beforeEach(() => {
  storage.clear();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => storage.get(k) ?? null,
    setItem: (k: string, v: string) => void storage.set(k, v),
    removeItem: (k: string) => void storage.delete(k),
  });
  resetCommits();
  statusState.staged = [{ path: "a.txt" }];
  vi.mocked(api.commit).mockReset().mockResolvedValue("newsha");
  vi.mocked(api.getLastCommitMessage).mockReset().mockResolvedValue("old subject\n\nold body");
  vi.mocked(api.getCommitTemplateInfo)
    .mockReset()
    .mockResolvedValue({ name: "Ann", email: "ann@x.io" });
  refresh.mockClear();
  selectSha.mockClear();
  vi.mocked(loadGraphFor).mockClear();
});

describe("draft persistence", () => {
  it("stores the draft per repository and restores it", () => {
    const c = getRepoCommit("/r");
    c.setSummary("wip");
    c.setBody("details");
    resetCommits();
    const again = getRepoCommit("/r");
    expect(again.summary).toBe("wip");
    expect(again.body).toBe("details");
    expect(getRepoCommit("/other").summary).toBe("");
  });

  it("removes the stored draft when emptied", () => {
    const c = getRepoCommit("/r");
    c.setSummary("x");
    expect(storage.size).toBe(1);
    c.setSummary("");
    expect(storage.size).toBe(0);
  });

  it("survives corrupt storage", () => {
    storage.set("gitpurr.draft./r", "{not json");
    expect(getRepoCommit("/r").summary).toBe("");
  });
});

describe("amend", () => {
  it("prefills the last message and restores the draft when toggled off", async () => {
    const c = getRepoCommit("/r");
    c.setSummary("my draft");
    await c.setAmend(true);
    expect(c.amend).toBe(true);
    expect(c.summary).toBe("old subject");
    expect(c.body).toBe("old body");
    // The amend message is not persisted as the draft.
    c.setSummary("old subject edited");
    expect(JSON.parse(storage.get("gitpurr.draft./r") ?? "{}").summary).toBe("my draft");
    await c.setAmend(false);
    expect(c.summary).toBe("my draft");
    expect(c.amend).toBe(false);
  });

  it("stays off when there is no commit to amend", async () => {
    vi.mocked(api.getLastCommitMessage).mockResolvedValue(null);
    const c = getRepoCommit("/r");
    await c.setAmend(true);
    expect(c.amend).toBe(false);
  });
});

describe("validation", () => {
  it("needs a summary and staged files", () => {
    const c = getRepoCommit("/r");
    expect(c.canCommit(1)).toBe(false);
    c.setSummary("fix");
    expect(c.canCommit(0)).toBe(false);
    expect(c.canCommit(1)).toBe(true);
  });

  it("detects a missing identity", async () => {
    vi.mocked(api.getCommitTemplateInfo).mockResolvedValue({ name: null, email: "a@b.c" });
    const c = getRepoCommit("/r");
    await c.loadIdentity();
    expect(c.hasIdentity).toBe(false);
  });
});

describe("submit", () => {
  it("commits, clears the draft and selects the new commit", async () => {
    const c = getRepoCommit("/r");
    c.setSummary("feat: x");
    c.setBody("because");
    expect(await c.submit()).toBe(true);
    expect(api.commit).toHaveBeenCalledWith("/r", "feat: x\n\nbecause", false);
    expect(c.summary).toBe("");
    expect(storage.size).toBe(0);
    expect(refresh).toHaveBeenCalled();
    expect(loadGraphFor).toHaveBeenCalledWith("/r");
    expect(selectSha).toHaveBeenCalledWith("newsha");
  });

  it("keeps the draft and exposes git's output on failure", async () => {
    vi.mocked(api.commit).mockRejectedValue(new Error("pre-commit hook failed\nlint error"));
    const c = getRepoCommit("/r");
    c.setSummary("feat: x");
    expect(await c.submit()).toBe(false);
    expect(c.error).toContain("lint error");
    expect(c.summary).toBe("feat: x");
    expect(c.busy).toBe(false);
  });

  it("does nothing when validation fails", async () => {
    const c = getRepoCommit("/r");
    expect(await c.submit()).toBe(false);
    expect(api.commit).not.toHaveBeenCalled();
  });

  it("amends with the amend flag", async () => {
    const c = getRepoCommit("/r");
    statusState.staged = [];
    await c.setAmend(true);
    expect(await c.submit()).toBe(true);
    expect(api.commit).toHaveBeenCalledWith("/r", "old subject\n\nold body", true);
    expect(c.amend).toBe(false);
  });
});
