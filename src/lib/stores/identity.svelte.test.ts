import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/identity.ts", () => ({ repoIdentityStatus: vi.fn(), setRepoAccount: vi.fn() }));
vi.mock("#lib/api/system.ts", () => ({ setRepoIdentity: vi.fn() }));
vi.mock("#lib/api/repo.ts", () => ({
  errorMessage: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
const loadIdentity = vi.fn(async () => {});
vi.mock("#lib/stores/commit.svelte.ts", () => ({ getRepoCommit: vi.fn(() => ({ loadIdentity })) }));
vi.mock("#lib/stores/prefs.svelte.ts", () => ({
  prefs: { identityIgnored: [] as string[] },
  savePrefs: vi.fn(),
}));

import * as api from "#lib/api/identity.ts";
import { setRepoIdentity } from "#lib/api/system.ts";
import { prefs, savePrefs } from "#lib/stores/prefs.svelte.ts";
import { getRepoIdentity, resetIdentity } from "./identity.svelte";

const mismatch = {
  accountId: "a",
  accountLabel: "@a · github.com",
  expected: { name: "Ada", email: "ada@work.example" },
  effective: { name: "Ada", email: "ada@example.dev" },
  local: { name: null, email: null },
  matches: false,
  ambiguous: false,
  bound: null,
  candidates: [],
};

beforeEach(() => {
  resetIdentity();
  prefs.identityIgnored = [];
  loadIdentity.mockClear();
  vi.mocked(savePrefs).mockReset();
  vi.mocked(api.repoIdentityStatus).mockReset().mockResolvedValue(mismatch);
  vi.mocked(setRepoIdentity).mockReset().mockResolvedValue(undefined);
  vi.mocked(api.setRepoAccount).mockReset().mockResolvedValue(undefined);
});

describe("RepoIdentity", () => {
  it("flags a mismatch after refresh and clears it when the status is unreadable", async () => {
    const id = getRepoIdentity("/r");
    expect(id.mismatch).toBe(false);
    await id.refresh();
    expect(id.mismatch).toBe(true);
    vi.mocked(api.repoIdentityStatus).mockRejectedValue(new Error("no repo"));
    await id.refresh();
    expect(id.status).toBeNull();
    expect(id.mismatch).toBe(false);
  });

  it("apply writes the account identity to the repository and rechecks", async () => {
    const id = getRepoIdentity("/r");
    await id.refresh();
    vi.mocked(api.repoIdentityStatus).mockResolvedValue({ ...mismatch, matches: true });
    expect(await id.apply()).toBe(true);
    expect(setRepoIdentity).toHaveBeenCalledWith("/r", "Ada", "ada@work.example");
    expect(loadIdentity).toHaveBeenCalled();
    expect(id.mismatch).toBe(false);
  });

  it("apply reports the failure and does nothing without an expectation", async () => {
    const id = getRepoIdentity("/r");
    expect(await id.apply()).toBe(false);
    expect(setRepoIdentity).not.toHaveBeenCalled();
    await id.refresh();
    vi.mocked(setRepoIdentity).mockRejectedValue(new Error("boom"));
    expect(await id.apply()).toBe(false);
    expect(id.error).toBe("boom");
    expect(id.busy).toBe(false);
  });

  it("chooseAccount binds the repository and fixes the identity only when it differs", async () => {
    const id = getRepoIdentity("/r");
    vi.mocked(api.repoIdentityStatus).mockResolvedValue({ ...mismatch, matches: true });
    await id.chooseAccount("a");
    expect(api.setRepoAccount).toHaveBeenCalledWith("/r", "a");
    expect(setRepoIdentity).not.toHaveBeenCalled();
    vi.mocked(api.repoIdentityStatus).mockResolvedValue(mismatch);
    await id.chooseAccount("b");
    expect(setRepoIdentity).toHaveBeenCalledWith("/r", "Ada", "ada@work.example");
  });

  it("chooseAccount stops when binding fails", async () => {
    const id = getRepoIdentity("/r");
    vi.mocked(api.setRepoAccount).mockRejectedValue(new Error("no such account"));
    await id.chooseAccount("a");
    expect(id.error).toBe("no such account");
    expect(setRepoIdentity).not.toHaveBeenCalled();
  });

  it("unignore warns again", () => {
    const id = getRepoIdentity("/r");
    id.ignore();
    expect(id.ignored).toBe(true);
    vi.mocked(savePrefs).mockClear();
    id.unignore();
    expect(savePrefs).toHaveBeenCalledTimes(1);
    expect(id.ignored).toBe(false);
    expect(prefs.identityIgnored).toEqual([]);
  });

  it("ignore remembers the repository once", async () => {
    const id = getRepoIdentity("/r");
    await id.refresh();
    id.ignore();
    id.ignore();
    expect(savePrefs).toHaveBeenCalledTimes(1);
    expect(prefs.identityIgnored).toEqual(["/r"]);
    expect(id.mismatch).toBe(false);
  });
});
