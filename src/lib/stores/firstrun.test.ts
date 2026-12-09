import { describe, expect, it } from "vitest";
import type { GitCheck } from "$lib/api/system";
import { INSTALL_HINTS, detectOs, identityValid, needsIdentity } from "./firstrun";

const check = (over: Partial<GitCheck> = {}): GitCheck => ({
  available: true,
  version: "2.45.0",
  identity: { name: "Ann", email: "a@b.c" },
  ...over,
});

describe("first-run checks", () => {
  it("detects the operating system", () => {
    expect(detectOs({ platform: "Win32" })).toBe("windows");
    expect(detectOs({ platform: "MacIntel" })).toBe("mac");
    expect(detectOs({ platform: "Linux x86_64" })).toBe("linux");
    expect(detectOs(undefined)).toBe("linux");
  });

  it("has an install hint for every system", () => {
    for (const os of ["windows", "mac", "linux"] as const) {
      expect(INSTALL_HINTS[os].text).not.toBe("");
    }
  });

  it("asks for an identity only when git exists and the identity is incomplete", () => {
    expect(needsIdentity(check())).toBe(false);
    expect(needsIdentity(check({ identity: { name: null, email: "a@b.c" } }))).toBe(true);
    expect(needsIdentity(check({ identity: { name: "Ann", email: null } }))).toBe(true);
    expect(needsIdentity(check({ available: false, identity: { name: null, email: null } }))).toBe(
      false,
    );
  });

  it("validates the identity form", () => {
    expect(identityValid("Ann", "ann@example.com")).toBe(true);
    expect(identityValid("", "ann@example.com")).toBe(false);
    expect(identityValid("Ann", "nope")).toBe(false);
    expect(identityValid("Ann", "a b@c")).toBe(false);
  });
});
