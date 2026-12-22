import { describe, expect, it } from "vitest";
import type { RepoIdentityStatus } from "#lib/api/identity.ts";
import { formatIdentity, identityAmbiguous, identityMismatch } from "./identity";

const status = (over: Partial<RepoIdentityStatus> = {}): RepoIdentityStatus => ({
  accountId: "github:github.com:ada-work",
  accountLabel: "@ada-work · github.com",
  expected: { name: "Ada", email: "ada@work.example" },
  effective: { name: "Ada", email: "ada@example.dev" },
  local: { name: null, email: null },
  matches: false,
  ambiguous: false,
  bound: "github:github.com:ada-work",
  candidates: [],
  ...over,
});

describe("identityMismatch", () => {
  it("warns when the e-mail differs and the repository was not ignored", () => {
    expect(identityMismatch(status(), "/r", [])).toBe(true);
  });

  it("stays quiet when it matches, has no expectation, or is ignored", () => {
    expect(identityMismatch(status({ matches: true }), "/r", [])).toBe(false);
    expect(identityMismatch(status({ expected: null }), "/r", [])).toBe(false);
    expect(identityMismatch(status(), "/r", ["/other", "/r"])).toBe(false);
    expect(identityMismatch(null, "/r", [])).toBe(false);
  });
});

describe("identityAmbiguous", () => {
  const two = [
    { accountId: "a", username: "a", label: "@a", identity: null },
    { accountId: "b", username: "b", label: "@b", identity: null },
  ];
  const amb = status({ ambiguous: true, matches: true, expected: null, candidates: two });

  it("asks only while several accounts are candidates and the repository is not ignored", () => {
    expect(identityAmbiguous(amb, "/r", [])).toBe(true);
    expect(identityAmbiguous(amb, "/r", ["/r"])).toBe(false);
    expect(identityAmbiguous(status({ ...amb, candidates: two.slice(0, 1) }), "/r", [])).toBe(
      false,
    );
    expect(identityAmbiguous(status(), "/r", [])).toBe(false);
    expect(identityAmbiguous(null, "/r", [])).toBe(false);
  });
});

describe("formatIdentity", () => {
  it("joins name and e-mail, leaving out what is missing", () => {
    expect(formatIdentity("Ada", "a@b.c")).toBe("Ada <a@b.c>");
    expect(formatIdentity(null, "a@b.c")).toBe("a@b.c");
    expect(formatIdentity("Ada", null)).toBe("Ada");
    expect(formatIdentity(null, null)).toBe("");
  });
});
