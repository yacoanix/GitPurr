import { describe, expect, it } from "vitest";
import type { Account } from "#lib/api/integrations.ts";
import {
  accountOptionLabel,
  accountsOf,
  connectReady,
  formatCountdown,
  hostEditable,
  integrationErrorKey,
  signInHostOffered,
  secondsLeft,
  mergeRepos,
  REVOKE_URLS,
  needsUsername,
  repoCloneUrl,
} from "./integrations";

function account(over: Partial<Account>): Account {
  return {
    id: "x",
    provider: "github",
    host: "github.com",
    username: "u",
    displayName: "U",
    avatarUrl: null,
    createdAt: 0,
    useForGit: true,
    isDefault: false,
    authKind: "token",
    needsReauth: false,
    ...over,
  };
}

describe("oauth helpers", () => {
  it("formats the countdown", () => {
    expect(formatCountdown(900)).toBe("15:00");
    expect(formatCountdown(61)).toBe("1:01");
    expect(formatCountdown(-5)).toBe("0:00");
    expect(secondsLeft(10_000, 8_500)).toBe(2);
    expect(secondsLeft(10_000, 20_000)).toBe(0);
  });

  it("only the public hosts support signing in", () => {
    expect(signInHostOffered("github", "")).toBe(true);
    expect(signInHostOffered("github", " GitHub.com ")).toBe(true);
    expect(signInHostOffered("github", "ghe.corp")).toBe(false);
    expect(signInHostOffered("gitlab", "gitlab.com")).toBe(true);
    expect(signInHostOffered("gitlab", "git.corp")).toBe(false);
    expect(signInHostOffered("gitlab", "github.com")).toBe(false);
    expect(signInHostOffered("bitbucket", "bitbucket.org")).toBe(true);
    expect(signInHostOffered("bitbucket", "")).toBe(true);
    expect(signInHostOffered("bitbucket", "bb.corp")).toBe(false);
  });

  it("knows where to revoke each provider", () => {
    expect(REVOKE_URLS.gitlab).toBe("https://gitlab.com/-/user_settings/applications");
    expect(REVOKE_URLS.github).toBe("https://github.com/settings/applications");
    expect(integrationErrorKey("oauthReauth")).toBe("integrations.oauth.error.reauth");
    expect(REVOKE_URLS.bitbucket).toBe(
      "https://bitbucket.org/account/settings/app-authorizations/",
    );
    expect(integrationErrorKey("oauthPortInUse")).toBe("integrations.oauth.error.portInUse");
  });

  it("maps oauth errors to messages", () => {
    expect(integrationErrorKey("oauthDenied")).toBe("integrations.oauth.error.denied");
    expect(integrationErrorKey("oauthExpired")).toBe("integrations.oauth.error.expired");
    expect(integrationErrorKey("oauthUnavailable")).toBe("integrations.oauth.error.unavailable");
  });
});

describe("provider rules", () => {
  it("only bitbucket needs a username and has a fixed host", () => {
    expect(needsUsername("bitbucket")).toBe(true);
    expect(needsUsername("github")).toBe(false);
    expect(hostEditable("bitbucket")).toBe(false);
    expect(hostEditable("gitlab")).toBe(true);
  });

  it("validates the connect form", () => {
    const base = { provider: "github" as const, host: "github.com", username: "", token: "t" };
    expect(connectReady(base)).toBe(true);
    expect(connectReady({ ...base, token: "  " })).toBe(false);
    expect(connectReady({ ...base, host: "bad host" })).toBe(false);
    expect(connectReady({ ...base, provider: "bitbucket", host: "bitbucket.org" })).toBe(false);
    expect(
      connectReady({ ...base, provider: "bitbucket", host: "bitbucket.org", username: "a@b.c" }),
    ).toBe(true);
  });
});

describe("accountsOf", () => {
  it("filters by provider and puts the default first within a host", () => {
    const list = [
      account({ id: "1", username: "zed" }),
      account({ id: "2", username: "amy", isDefault: true }),
      account({ id: "3", provider: "gitlab", host: "gitlab.com" }),
    ];
    expect(accountsOf(list, "github").map((a) => a.id)).toEqual(["2", "1"]);
    expect(accountsOf(list, "bitbucket")).toEqual([]);
  });
});

describe("repoCloneUrl", () => {
  const repo = { cloneHttps: "https://h/a.git", cloneSsh: "git@h:a.git" };
  it("picks the protocol and falls back to https", () => {
    expect(repoCloneUrl(repo, "https")).toBe("https://h/a.git");
    expect(repoCloneUrl(repo, "ssh")).toBe("git@h:a.git");
    expect(repoCloneUrl({ ...repo, cloneSsh: null }, "ssh")).toBe("https://h/a.git");
  });
});

describe("helpers", () => {
  it("maps error kinds to message keys", () => {
    expect(integrationErrorKey("invalidToken")).toBe("integrations.error.invalidToken");
    expect(integrationErrorKey("hostUnreachable")).toBe("integrations.error.host");
    expect(integrationErrorKey("git")).toBeNull();
    expect(integrationErrorKey(null)).toBeNull();
  });

  it("labels accounts", () => {
    expect(accountOptionLabel(account({ displayName: "Ann", username: "ann" }))).toBe(
      "Ann (@ann) · github.com",
    );
  });

  it("merges repository pages without duplicates", () => {
    const merged = mergeRepos(
      [{ fullName: "a/b" }, { fullName: "a/c" }],
      [{ fullName: "a/c" }, { fullName: "a/d" }],
    );
    expect(merged.map((r) => r.fullName)).toEqual(["a/b", "a/c", "a/d"]);
  });
});
