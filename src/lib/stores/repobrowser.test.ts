import { describe, expect, it } from "vitest";
import type { Account, RepoSummary } from "#lib/api/integrations.ts";
import {
  ALL_ACCOUNTS,
  cloneParent,
  createErrorKey,
  filterRepos,
  findLocalClone,
  localCloneIndex,
  mergeBrowsed,
  newRepoReady,
  repoKey,
  rowId,
  sameSelection,
  sortRepos,
  sourceKey,
  sourcesFor,
  suggestRepoName,
  supportsStarred,
  toBrowsed,
  updatedLabel,
} from "./repobrowser";

function repo(over: Partial<RepoSummary> = {}): RepoSummary {
  return {
    name: "hello",
    fullName: "octo/hello",
    owner: "octo",
    description: null,
    private: false,
    cloneHttps: "https://github.com/octo/hello.git",
    cloneSsh: "git@github.com:octo/hello.git",
    defaultBranch: "main",
    updatedAt: "2024-01-02T00:00:00Z",
    webUrl: "https://github.com/octo/hello",
    fork: false,
    archived: false,
    language: null,
    stars: null,
    topics: [],
    ...over,
  };
}

function account(id: string, over: Partial<Account> = {}): Account {
  return {
    id,
    provider: "github",
    host: "github.com",
    username: id,
    displayName: id,
    avatarUrl: null,
    createdAt: 0,
    useForGit: true,
    isDefault: false,
    authKind: "token",
    needsReauth: false,
    ...over,
  };
}

describe("repoKey", () => {
  it("is the same for the https and ssh forms of a repository", () => {
    const https = repoKey("https://github.com/Octo/Hello.git");
    expect(https).toBe("github.com/octo/hello");
    expect(repoKey("git@github.com:octo/hello.git")).toBe(https);
    expect(repoKey("ssh://git@github.com:22/octo/hello")).toBe(https);
    expect(repoKey("https://user:tok@github.com/octo/hello/")).toBe(https);
    expect(repoKey("https://github.com/octo/hello")).toBe(https);
  });

  it("drops ports and keeps subgroups", () => {
    expect(repoKey("https://git.corp:8443/a/b")).toBe("git.corp/a/b");
    expect(repoKey("git@gitlab.com:grp/sub/app.git")).toBe("gitlab.com/grp/sub/app");
  });

  it("rejects what is not an owner/repo URL", () => {
    expect(repoKey("C:\\work\\repo")).toBeNull();
    expect(repoKey("https://github.com/octo")).toBeNull();
    expect(repoKey("/srv/git/x.git")).toBeNull();
    expect(repoKey("")).toBeNull();
  });
});

describe("local clone detection", () => {
  const index = localCloneIndex([
    { path: "/home/me/hello", keys: ["github.com/octo/hello"] },
    { path: "/other/hello-copy", keys: ["github.com/octo/hello", "gitlab.com/g/x"] },
  ]);

  it("finds the clone of a repository, whichever URL form its remote has", () => {
    expect(findLocalClone(index, repo())).toBe("/home/me/hello");
    expect(findLocalClone(index, repo({ webUrl: "https://gitlab.com/g/x" }))).toBe(
      "/other/hello-copy",
    );
  });

  it("returns null when the repository is not cloned", () => {
    expect(
      findLocalClone(
        index,
        repo({ webUrl: "https://github.com/a/b", cloneHttps: "https://github.com/a/b.git" }),
      ),
    ).toBeNull();
  });

  it("falls back to the clone URL when the web URL does not match", () => {
    expect(findLocalClone(index, repo({ webUrl: "not a url" }))).toBe("/home/me/hello");
  });
});

describe("sorting and filtering", () => {
  const a = repo({ fullName: "o/alpha", name: "alpha", updatedAt: "2024-01-01T00:00:00Z" });
  const b = repo({ fullName: "o/Beta", name: "Beta", updatedAt: "2024-03-01T00:00:00Z" });
  const c = repo({ fullName: "o/gamma", name: "gamma", updatedAt: null });

  it("sorts by last update with undated repositories last", () => {
    expect(sortRepos([a, c, b], "updated").map((r) => r.name)).toEqual(["Beta", "alpha", "gamma"]);
  });

  it("sorts by name ignoring case, without touching the input", () => {
    const input = [c, b, a];
    expect(sortRepos(input, "name").map((r) => r.name)).toEqual(["alpha", "Beta", "gamma"]);
    expect(input[0]).toBe(c);
  });

  it("hides forks and archived repositories on demand", () => {
    const list = [repo({ fork: true }), repo({ archived: true, fullName: "o/old" }), repo()];
    expect(filterRepos(list, { hideForks: false, hideArchived: false })).toHaveLength(3);
    expect(filterRepos(list, { hideForks: true, hideArchived: false })).toHaveLength(2);
    expect(filterRepos(list, { hideForks: true, hideArchived: true })).toHaveLength(1);
  });
});

describe("merging accounts", () => {
  const one = account("one");
  const two = account("two", { provider: "gitlab", host: "gitlab.com" });

  it("tags rows with their account", () => {
    const [row] = toBrowsed(two, [repo()]);
    expect(row.accountId).toBe("two");
    expect(row.provider).toBe("gitlab");
    expect(rowId(row)).toBe("two|octo/hello");
  });

  it("merges the lists, sorted, with a shared repository shown once", () => {
    const shared = repo({ updatedAt: "2024-05-01T00:00:00Z" });
    const only = repo({
      fullName: "g/x",
      name: "x",
      webUrl: "https://gitlab.com/g/x",
      updatedAt: "2024-06-01T00:00:00Z",
    });
    const merged = mergeBrowsed(
      [toBrowsed(one, [shared]), toBrowsed(two, [only, shared])],
      "updated",
    );
    expect(merged.map((r) => r.fullName)).toEqual(["g/x", "octo/hello"]);
    expect(merged[1].accountId).toBe("one");
  });
});

describe("selection", () => {
  const accounts = [account("one"), account("two")];

  it("All accounts reads everything of every account", () => {
    const sources = sourcesFor({ accountId: ALL_ACCOUNTS, scope: { kind: "starred" } }, accounts);
    expect(sources).toEqual([
      { accountId: "one", scope: { kind: "all" } },
      { accountId: "two", scope: { kind: "all" } },
    ]);
  });

  it("one account reads its chosen scope; unknown accounts read nothing", () => {
    expect(sourcesFor({ accountId: "two", scope: { kind: "mine" } }, accounts)).toEqual([
      { accountId: "two", scope: { kind: "mine" } },
    ]);
    expect(sourcesFor({ accountId: "gone", scope: { kind: "all" } }, accounts)).toEqual([]);
  });

  it("compares selections by account and scope", () => {
    const ns = { kind: "namespace", slug: "acme" } as const;
    expect(sameSelection({ accountId: "a", scope: ns }, { accountId: "a", scope: ns })).toBe(true);
    expect(
      sameSelection({ accountId: "a", scope: ns }, { accountId: "a", scope: { kind: "mine" } }),
    ).toBe(false);
  });

  it("builds a cache key per account, scope, order and search", () => {
    const source = { accountId: "one", scope: { kind: "namespace", slug: "acme" } } as const;
    expect(sourceKey(source, "name", " Foo ")).toBe("one|ns:acme|name|foo");
    expect(sourceKey(source, "updated", "")).not.toBe(sourceKey(source, "name", ""));
  });

  it("only GitHub and GitLab have starred repositories", () => {
    expect(supportsStarred("github")).toBe(true);
    expect(supportsStarred("gitlab")).toBe(true);
    expect(supportsStarred("bitbucket")).toBe(false);
  });
});

describe("clone folder and new repositories", () => {
  it("uses the setting, then the default folder", () => {
    expect(cloneParent("  /code ", "/home/me/Projects")).toBe("/code");
    expect(cloneParent("", "/home/me/Projects")).toBe("/home/me/Projects");
  });

  it("validates the new repository form", () => {
    const ok = { name: "app", namespaceSlug: null, provider: "github" as const };
    expect(newRepoReady(ok)).toBe(true);
    expect(newRepoReady({ ...ok, name: "  " })).toBe(false);
    expect(newRepoReady({ ...ok, name: "a/b" })).toBe(false);
    expect(newRepoReady({ ...ok, name: ".hidden" })).toBe(false);
    expect(newRepoReady({ ...ok, provider: "bitbucket" })).toBe(false);
    expect(newRepoReady({ ...ok, provider: "bitbucket", namespaceSlug: "ws" })).toBe(true);
  });

  it("suggests a repository name from a folder", () => {
    expect(suggestRepoName("My Project!")).toBe("My-Project");
    expect(suggestRepoName("  .git-tool_v2 ")).toBe("git-tool_v2");
  });

  it("explains missing scopes", () => {
    expect(createErrorKey({ kind: "insufficientScopes", message: "x" })).toBe(
      "remotes.new.error.scopes",
    );
    expect(createErrorKey({ kind: "network", message: "x" })).toBeNull();
    expect(createErrorKey("boom")).toBeNull();
  });
});

describe("updatedLabel", () => {
  const tr = (key: string, params?: Record<string, string | number>) => `${key}:${params?.n ?? ""}`;

  it("is relative for recent updates and empty without a date", () => {
    const now = Date.parse("2024-01-02T12:00:00Z");
    expect(updatedLabel("2024-01-02T09:00:00Z", now, "en", tr)).toBe("date.hours:3");
    expect(updatedLabel(null, now, "en", tr)).toBe("");
    expect(updatedLabel("garbage", now, "en", tr)).toBe("");
  });
});
