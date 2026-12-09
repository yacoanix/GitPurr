import { describe, expect, it } from "vitest";
import { commitWebLink, preferredRemoteUrl, repoWebLink } from "./remoteurl";

const SHA = "abc123";

describe("commitWebLink", () => {
  it("handles github https and ssh forms", () => {
    const want = { host: "github", url: "https://github.com/o/r/commit/abc123" };
    expect(commitWebLink("https://github.com/o/r.git", SHA)).toEqual(want);
    expect(commitWebLink("https://github.com/o/r", SHA)).toEqual(want);
    expect(commitWebLink("https://user:token@github.com/o/r.git", SHA)).toEqual(want);
    expect(commitWebLink("git@github.com:o/r.git", SHA)).toEqual(want);
    expect(commitWebLink("ssh://git@github.com/o/r.git", SHA)).toEqual(want);
    expect(commitWebLink("ssh://git@github.com:22/o/r", SHA)).toEqual(want);
    expect(commitWebLink("https://www.github.com/o/r/", SHA)).toEqual(want);
  });

  it("handles gitlab including subgroups", () => {
    expect(commitWebLink("git@gitlab.com:group/sub/proj.git", SHA)).toEqual({
      host: "gitlab",
      url: "https://gitlab.com/group/sub/proj/-/commit/abc123",
    });
    expect(commitWebLink("https://gitlab.com/g/p.git", SHA)?.url).toBe(
      "https://gitlab.com/g/p/-/commit/abc123",
    );
  });

  it("handles bitbucket", () => {
    expect(commitWebLink("git@bitbucket.org:team/repo.git", SHA)).toEqual({
      host: "bitbucket",
      url: "https://bitbucket.org/team/repo/commits/abc123",
    });
    expect(commitWebLink("https://me@bitbucket.org/team/repo.git", SHA)?.host).toBe("bitbucket");
  });

  it("returns null for unknown hosts and unusable URLs", () => {
    expect(commitWebLink("https://example.com/o/r.git", SHA)).toBeNull();
    expect(commitWebLink("git@internal:o/r.git", SHA)).toBeNull();
    expect(commitWebLink("/home/me/repo", SHA)).toBeNull();
    expect(commitWebLink("C:\\repos\\x", SHA)).toBeNull();
    expect(commitWebLink("https://github.com/only", SHA)).toBeNull();
    expect(commitWebLink("", SHA)).toBeNull();
  });
});

describe("repoWebLink / preferredRemoteUrl", () => {
  it("builds the repository page", () => {
    expect(repoWebLink("git@github.com:o/r.git")).toEqual({
      host: "github",
      repoUrl: "https://github.com/o/r",
    });
  });

  it("prefers origin", () => {
    const remotes = [
      { name: "up", fetchUrl: "a" },
      { name: "origin", fetchUrl: "b" },
    ];
    expect(preferredRemoteUrl(remotes)).toBe("b");
    expect(preferredRemoteUrl(remotes.slice(0, 1))).toBe("a");
    expect(preferredRemoteUrl([])).toBeNull();
  });
});
