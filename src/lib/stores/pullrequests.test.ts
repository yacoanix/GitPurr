import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("#lib/api/pullrequests.ts", () => ({
  repoHostingInfo: vi.fn(),
  listPullRequests: vi.fn(),
}));

import * as api from "#lib/api/pullrequests.ts";
import type { HostingInfo, PullRequest } from "#lib/api/pullrequests.ts";
import {
  bySourceBranch,
  branchOnRemote,
  canCreateFor,
  createReady,
  isoToUnix,
  isPushed,
  nounKey,
  pickTarget,
  prErrorKey,
  prForRef,
  sectionKey,
  statusForError,
  suggestTitle,
  targetOptions,
} from "./pullrequests";
import {
  getPullRequests,
  prunePullRequests,
  pullRequestsAfterFetch,
  resetPullRequests,
} from "./pullrequests.svelte";

const hosting = (over: Partial<HostingInfo> = {}): HostingInfo => ({
  provider: "github",
  host: "github.com",
  path: "o/r",
  owner: "o",
  name: "r",
  webUrl: "https://github.com/o/r",
  remote: "origin",
  accountId: "github:github.com:me",
  ...over,
});

const pr = (number: number, over: Partial<PullRequest> = {}): PullRequest => ({
  number,
  title: `PR ${number}`,
  body: null,
  state: "open",
  draft: false,
  author: null,
  sourceBranch: `feat-${number}`,
  targetBranch: "main",
  sourceRepo: "o/r",
  sameRepo: true,
  sourceCloneUrl: null,
  createdAt: null,
  updatedAt: null,
  webUrl: `https://github.com/o/r/pull/${number}`,
  ...over,
});

describe("pull request helpers", () => {
  it("names the concept per provider", () => {
    expect(nounKey("github")).toBe("pr.noun.pull");
    expect(nounKey("bitbucket")).toBe("pr.noun.pull");
    expect(nounKey("gitlab")).toBe("pr.noun.merge");
    expect(sectionKey("gitlab")).toBe("pr.section.merge");
    expect(sectionKey("github")).toBe("pr.section.pull");
  });

  it("strips the remote from a branch ref", () => {
    expect(branchOnRemote("origin/feat/x", "origin")).toBe("feat/x");
    expect(branchOnRemote("upstream/main", "origin")).toBeNull();
    expect(branchOnRemote("origin/", "origin")).toBeNull();
    expect(branchOnRemote("originx/main", "origin")).toBeNull();
  });

  it("maps open same-repo pull requests by source branch", () => {
    const map = bySourceBranch([
      pr(1),
      pr(2, { sourceBranch: "forked", sameRepo: false }),
      pr(3, { state: "merged", sourceBranch: "done" }),
      pr(4, { sourceBranch: "feat-1" }),
    ]);
    expect([...map.keys()]).toEqual(["feat-1"]);
    expect(map.get("feat-1")?.number).toBe(1);
  });

  it("finds the pull request of a ref pill", () => {
    const map = bySourceBranch([pr(1), pr(2)]);
    const h = hosting();
    expect(prForRef(map, h, { localName: "feat-1", remoteRef: "origin/feat-1" })?.number).toBe(1);
    expect(prForRef(map, h, { localName: null, remoteRef: "origin/feat-2" })?.number).toBe(2);
    expect(prForRef(map, h, { localName: null, remoteRef: "other/feat-2" })).toBeNull();
    expect(prForRef(map, null, { localName: null, remoteRef: "origin/feat-2" })).toBeNull();
    expect(prForRef(map, h, { localName: null, remoteRef: null })).toBeNull();
  });

  it("only offers creation for branches tracking the hosting remote", () => {
    const h = hosting();
    expect(canCreateFor(h, "origin/feat")).toBe(true);
    expect(canCreateFor(h, "upstream/feat")).toBe(false);
    expect(canCreateFor(h, null)).toBe(false);
    expect(canCreateFor(null, "origin/feat")).toBe(false);
    expect(isPushed(h, { upstream: "origin/feat", ahead: 0 })).toBe(true);
    expect(isPushed(h, { upstream: "origin/feat", ahead: 2 })).toBe(false);
    expect(isPushed(h, { upstream: null, ahead: 0 })).toBe(false);
    expect(isPushed(h, undefined)).toBe(false);
  });

  it("lists targets of the hosting remote without the source", () => {
    const remotes = [
      { remote: "origin", name: "main" },
      { remote: "origin", name: "HEAD" },
      { remote: "origin", name: "feat" },
      { remote: "fork", name: "dev" },
    ];
    expect(targetOptions(remotes, "origin", "feat")).toEqual(["main"]);
  });

  it("picks the provider default, then common names, then the first", () => {
    expect(pickTarget(["main", "trunk"], "trunk")).toBe("trunk");
    expect(pickTarget(["x", "master"], null)).toBe("master");
    expect(pickTarget(["x", "y"], "missing")).toBe("x");
    expect(pickTarget([], "trunk")).toBe("trunk");
    expect(pickTarget([], null)).toBe("");
  });

  it("validates the create form", () => {
    const ok = { source: "a", target: "b", title: "t", busy: false };
    expect(createReady(ok)).toBe(true);
    expect(createReady({ ...ok, title: "  " })).toBe(false);
    expect(createReady({ ...ok, target: "a" })).toBe(false);
    expect(createReady({ ...ok, target: "" })).toBe(false);
    expect(createReady({ ...ok, busy: true })).toBe(false);
  });

  it("suggests a title from the commit or the branch", () => {
    expect(suggestTitle("  Fix login  ", "fix/login")).toBe("Fix login");
    expect(suggestTitle(null, "feature/add-dark_mode")).toBe("Add dark mode");
    expect(suggestTitle("", "x")).toBe("X");
  });

  it("maps errors", () => {
    expect(statusForError("noAccount")).toBe("noAccount");
    expect(statusForError("network")).toBe("error");
    expect(statusForError(null)).toBe("error");
    expect(prErrorKey("notFound")).toBe("pr.error.notFound");
    expect(prErrorKey("other")).toBeNull();
    expect(prErrorKey(null)).toBeNull();
  });

  it("parses provider timestamps", () => {
    expect(isoToUnix("2024-01-01T00:00:00Z")).toBe(1704067200);
    expect(isoToUnix("2024-01-01T00:00:00+00:00")).toBe(1704067200);
    expect(isoToUnix("nope")).toBeNull();
    expect(isoToUnix(null)).toBeNull();
  });
});

describe("RepoPullRequests", () => {
  beforeEach(() => {
    resetPullRequests();
    vi.mocked(api.repoHostingInfo).mockReset();
    vi.mocked(api.listPullRequests).mockReset();
  });

  it("loads the open pull requests of a hosted repository", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(hosting());
    vi.mocked(api.listPullRequests).mockResolvedValue([pr(1), pr(2)]);
    const store = getPullRequests("/repo");
    expect(store.loaded).toBe(false);
    await store.refresh();
    expect(store.status).toBe("ready");
    expect(store.prs.map((p) => p.number)).toEqual([1, 2]);
    expect(store.bySource.get("feat-2")?.number).toBe(2);
    expect(api.listPullRequests).toHaveBeenCalledWith("/repo", "open");
  });

  it("stays quiet for repositories without a hosting remote", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(null);
    const store = getPullRequests("/local");
    await store.refresh();
    expect(store.status).toBe("none");
    expect(store.hosting).toBeNull();
    expect(api.listPullRequests).not.toHaveBeenCalled();
  });

  it("lists public pull requests without an account", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(hosting({ accountId: null }));
    vi.mocked(api.listPullRequests).mockResolvedValue([pr(1)]);
    const store = getPullRequests("/repo");
    await store.refresh();
    expect(store.status).toBe("ready");
    expect(store.prs).toHaveLength(1);
    expect(api.listPullRequests).toHaveBeenCalled();
  });

  it("reports a rate limit as an error with a message key", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(hosting({ accountId: null }));
    vi.mocked(api.listPullRequests).mockRejectedValue({ kind: "rateLimited", message: "slow" });
    const store = getPullRequests("/repo");
    await store.refresh();
    expect(store.status).toBe("error");
    expect(prErrorKey(store.errorKind)).toBe("pr.error.rateLimited");
  });

  it("reports failures and recovers on the next refresh", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(hosting());
    vi.mocked(api.listPullRequests).mockRejectedValueOnce({ kind: "notFound", message: "gone" });
    const store = getPullRequests("/repo");
    await store.refresh();
    expect(store.status).toBe("error");
    expect(store.errorKind).toBe("notFound");
    expect(store.errorMessage).toBe("gone");
    vi.mocked(api.listPullRequests).mockResolvedValue([pr(1)]);
    await store.refresh();
    expect(store.status).toBe("ready");
    expect(store.errorKind).toBeNull();
  });

  it("treats a missing account error from the backend as noAccount", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(hosting());
    vi.mocked(api.listPullRequests).mockRejectedValue({ kind: "noAccount", message: "none" });
    const store = getPullRequests("/repo");
    await store.refresh();
    expect(store.status).toBe("noAccount");
  });

  it("ignores the answer of a superseded refresh", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(hosting());
    let release: (v: PullRequest[]) => void = () => {};
    vi.mocked(api.listPullRequests).mockImplementationOnce(
      () => new Promise<PullRequest[]>((r) => (release = r)),
    );
    const store = getPullRequests("/repo");
    const first = store.refresh();
    await Promise.resolve();
    await Promise.resolve();
    vi.mocked(api.listPullRequests).mockResolvedValue([pr(9)]);
    await store.refresh();
    release([pr(1)]);
    await first;
    expect(store.prs.map((p) => p.number)).toEqual([9]);
  });

  it("loads once with ensureLoaded and refreshes after a fetch only when loaded", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(hosting());
    vi.mocked(api.listPullRequests).mockResolvedValue([]);
    pullRequestsAfterFetch("/repo");
    expect(api.repoHostingInfo).not.toHaveBeenCalled();
    const store = getPullRequests("/repo");
    await store.ensureLoaded();
    await store.ensureLoaded();
    expect(api.repoHostingInfo).toHaveBeenCalledTimes(1);
    pullRequestsAfterFetch("/repo");
    await vi.waitFor(() => expect(api.repoHostingInfo).toHaveBeenCalledTimes(2));
  });

  it("forgets repositories that are closed", async () => {
    vi.mocked(api.repoHostingInfo).mockResolvedValue(null);
    const store = getPullRequests("/gone");
    await store.refresh();
    prunePullRequests([]);
    expect(getPullRequests("/gone")).not.toBe(store);
  });
});
