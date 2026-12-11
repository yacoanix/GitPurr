import { beforeEach, describe, expect, it } from "vitest";
import { encodingArg, encodingKey } from "./encoding";
import {
  encodingFor,
  fileEncodingOverride,
  repoEncoding,
  setFileEncodingOverride,
} from "./encoding.svelte";
import { parsePrefs, prefs } from "./prefs.svelte";
import { setRepoEncoding, setTextEncoding } from "./settings.svelte";

describe("encodingArg", () => {
  it("is automatic by default", () => {
    expect(encodingArg({ global: "auto" })).toBeUndefined();
    expect(encodingArg({ global: "auto", repo: null })).toBeUndefined();
  });

  it("uses the global setting unless the repository has its own", () => {
    expect(encodingArg({ global: "windows-1252" })).toEqual({ mode: "windows-1252" });
    expect(encodingArg({ global: "windows-1252", repo: "koi8-r" })).toEqual({ mode: "koi8-r" });
  });

  it("an automatic repository keeps the explicit global one as fallback", () => {
    expect(encodingArg({ global: "windows-1251", repo: "auto" })).toEqual({
      mode: "auto",
      fallback: "windows-1251",
    });
  });

  it("a per-file override wins and is marked as forced", () => {
    expect(encodingArg({ global: "utf-8", repo: "gbk", override: "shift_jis" })).toEqual({
      mode: "shift_jis",
      forced: true,
      fallback: "gbk",
    });
  });

  it("builds stable keys", () => {
    expect(encodingKey(undefined)).toBe("");
    expect(encodingKey({ mode: "auto", fallback: "gbk" })).not.toBe(encodingKey({ mode: "auto" }));
    expect(encodingKey({ mode: "utf-8", forced: true })).not.toBe(encodingKey({ mode: "utf-8" }));
  });
});

describe("encoding settings store", () => {
  beforeEach(() => {
    prefs.textEncoding = "auto";
    prefs.repoEncodings = {};
    setFileEncodingOverride("/r", "a.txt", null);
  });

  it("starts automatic and inherits for repositories", () => {
    expect(prefs.textEncoding).toBe("auto");
    expect(repoEncoding("/r")).toBeNull();
    expect(encodingFor("/r", "a.txt")).toBeUndefined();
  });

  it("sets the global default and ignores unknown ids", () => {
    setTextEncoding("windows-1252");
    expect(encodingFor("/r", "a.txt")).toEqual({ mode: "windows-1252" });
    setTextEncoding("latin2" as never);
    expect(prefs.textEncoding).toBe("windows-1252");
  });

  it("keeps the repository override apart from other repositories and can clear it", () => {
    setTextEncoding("utf-8");
    setRepoEncoding("/r", "windows-1251");
    expect(encodingFor("/r", "a.txt")).toEqual({ mode: "windows-1251" });
    expect(encodingFor("/other", "a.txt")).toEqual({ mode: "utf-8" });
    setRepoEncoding("/r", null);
    expect(repoEncoding("/r")).toBeNull();
    expect(encodingFor("/r", "a.txt")).toEqual({ mode: "utf-8" });
  });

  it("the file override is per file, session only and does not touch the settings", () => {
    setRepoEncoding("/r", "utf-8");
    setFileEncodingOverride("/r", "a.txt", "windows-1252");
    expect(fileEncodingOverride("/r", "a.txt")).toBe("windows-1252");
    expect(fileEncodingOverride("/r", "b.txt")).toBeNull();
    expect(encodingFor("/r", "a.txt")).toEqual({
      mode: "windows-1252",
      forced: true,
      fallback: "utf-8",
    });
    expect(prefs.repoEncodings["/r"]).toBe("utf-8");
    expect(globalThis.localStorage?.getItem("gitpurr.prefs") ?? "").not.toContain("windows-1252");
    setFileEncodingOverride("/r", "a.txt", null);
    expect(fileEncodingOverride("/r", "a.txt")).toBeNull();
  });
});

describe("encoding preferences parsing", () => {
  it("defaults to automatic without overrides", () => {
    const p = parsePrefs(null);
    expect(p.textEncoding).toBe("auto");
    expect(p.repoEncodings).toEqual({});
  });

  it("keeps valid values and drops invalid ones", () => {
    const p = parsePrefs(
      JSON.stringify({
        textEncoding: "koi8-r",
        repoEncodings: { "/a": "gbk", "/b": "nonsense", "/c": 3 },
      }),
    );
    expect(p.textEncoding).toBe("koi8-r");
    expect(p.repoEncodings).toEqual({ "/a": "gbk" });
    expect(parsePrefs(JSON.stringify({ textEncoding: "x", repoEncodings: [] })).textEncoding).toBe(
      "auto",
    );
  });
});
