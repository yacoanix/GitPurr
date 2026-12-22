import { describe, expect, it } from "vitest";
import type { GitCheck } from "#lib/api/system.ts";
import {
  INSTALL_HINTS,
  detectOs,
  identityChanged,
  identityValid,
  needsIdentity,
  progressText,
  showOutdatedWarning,
} from "./firstrun";

const check = (over: Partial<GitCheck> = {}): GitCheck => ({
  available: true,
  version: "2.45.0",
  path: "/usr/bin/git",
  meetsMinimum: true,
  minVersion: "2.23.0",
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

describe("identityChanged", () => {
  it("compares the trimmed form against the stored identity", () => {
    const cur = { name: "Ann", email: "ann@example.com" };
    expect(identityChanged(" Ann ", "ann@example.com", cur)).toBe(false);
    expect(identityChanged("Bob", "ann@example.com", cur)).toBe(true);
    expect(identityChanged("Ann", "b@example.com", cur)).toBe(true);
    expect(identityChanged("Ann", "ann@example.com", { name: null, email: null })).toBe(true);
    expect(identityChanged("", "", { name: null, email: null })).toBe(false);
  });
});

describe("git setup helpers", () => {
  it("warns about an outdated git only until dismissed", () => {
    expect(showOutdatedWarning(check(), false)).toBe(false);
    expect(showOutdatedWarning(check({ meetsMinimum: false }), false)).toBe(true);
    expect(showOutdatedWarning(check({ meetsMinimum: false }), true)).toBe(false);
    expect(showOutdatedWarning(check({ available: false, meetsMinimum: false }), false)).toBe(
      false,
    );
    expect(showOutdatedWarning(null, false)).toBe(false);
  });

  it("shortens long installer lines", () => {
    expect(progressText("  Downloading  ")).toBe("Downloading");
    expect(progressText("x".repeat(300))).toHaveLength(120);
  });
});
