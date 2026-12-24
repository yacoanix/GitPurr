import { beforeEach, describe, expect, it } from "vitest";
import { setLocale } from "#lib/i18n/index.ts";
import {
  cloneErrorMessage,
  cloneProblems,
  deriveFolderName,
  errorKind,
  joinPath,
  loadParent,
  newRepoReady,
  parentOf,
  parseCloneUrl,
  parseDepth,
  saveParent,
  validFolderName,
} from "./clone";

describe("parseCloneUrl", () => {
  it("classifies the accepted forms", () => {
    expect(parseCloneUrl("https://github.com/a/b.git")).toBe("https");
    expect(parseCloneUrl("HTTP://host/x")).toBe("https");
    expect(parseCloneUrl("ssh://git@host/a/b.git")).toBe("ssh");
    expect(parseCloneUrl("git://host/a/b")).toBe("git");
    expect(parseCloneUrl("file:///srv/repo")).toBe("file");
    expect(parseCloneUrl("git@github.com:a/b.git")).toBe("scp");
    expect(parseCloneUrl("/srv/git/repo.git")).toBe("local");
    expect(parseCloneUrl("../repo")).toBe("local");
    expect(parseCloneUrl("C:\\work\\repo")).toBe("local");
    expect(parseCloneUrl("  https://h/r  ")).toBe("https");
  });

  it("rejects everything else", () => {
    for (const bad of [
      "",
      "   ",
      "--upload-pack=x",
      "ftp://host/x",
      "https://",
      "ext::sh -c id",
      "ssh://@host/x",
      "https://h/a\nb",
    ]) {
      expect(parseCloneUrl(bad), bad).toBeNull();
    }
  });
});

describe("deriveFolderName", () => {
  it("takes the last segment without .git", () => {
    expect(deriveFolderName("https://github.com/user/my-repo.git")).toBe("my-repo");
    expect(deriveFolderName("https://github.com/user/my-repo/")).toBe("my-repo");
    expect(deriveFolderName("git@github.com:user/proj.git")).toBe("proj");
    expect(deriveFolderName("git@host:solo.git")).toBe("solo");
    expect(deriveFolderName("C:\\work\\thing.git")).toBe("thing");
    expect(deriveFolderName("/srv/git/app")).toBe("app");
  });

  it("returns an empty name when nothing usable is left", () => {
    expect(deriveFolderName("")).toBe("");
    expect(deriveFolderName("https://")).toBe("");
  });

  it("always yields a valid folder name or an empty one", () => {
    for (const url of ["https://h/a/b.git", "git@h:x/y.git", "/a/b c"]) {
      const name = deriveFolderName(url);
      expect(name === "" || validFolderName(name)).toBe(true);
    }
  });
});

describe("folder names, paths and depth", () => {
  it("validates folder names", () => {
    expect(validFolderName("repo")).toBe(true);
    for (const bad of ["", " ", ".", "..", "a/b", "a\\b", "-x", "a:b", "x."]) {
      expect(validFolderName(bad), bad).toBe(false);
    }
  });

  it("joins and splits paths", () => {
    expect(joinPath("C:\\Work\\", "repo")).toBe("C:\\Work/repo");
    expect(joinPath("/home/u/", " repo ")).toBe("/home/u/repo");
    expect(parentOf("/a/b/c/")).toBe("/a/b");
    expect(parentOf("C:\\a\\b")).toBe("C:\\a");
  });

  it("parses the depth field", () => {
    expect(parseDepth("")).toBeNull();
    expect(parseDepth(" 5 ")).toBe(5);
    expect(parseDepth("0")).toBe("invalid");
    expect(parseDepth("-1")).toBe("invalid");
    expect(parseDepth("2.5")).toBe("invalid");
    expect(parseDepth("abc")).toBe("invalid");
  });
});

describe("cloneProblems", () => {
  const ok = { url: "https://h/r.git", parent: "/p", name: "r", depth: "" };
  it("accepts a complete form", () => {
    expect(cloneProblems(ok)).toEqual([]);
  });
  it("lists every problem", () => {
    expect(cloneProblems({ url: "", parent: "", name: "", depth: "x" })).toEqual([
      "url",
      "parent",
      "name",
      "depth",
    ]);
    expect(cloneProblems({ ...ok, name: "../x" })).toEqual(["name"]);
  });
});

describe("cloneErrorMessage", () => {
  beforeEach(() => setLocale("en"));
  it("maps auth, not found and network failures", () => {
    expect(cloneErrorMessage("auth", "x")).toMatch(/authentication/i);
    expect(cloneErrorMessage("git", "fatal: repository 'x' not found")).toMatch(/not found/i);
    expect(cloneErrorMessage("git", "fatal: Could not resolve host: h")).toMatch(/reach/i);
    expect(cloneErrorMessage("git", "warning: Remote branch zz not found in upstream")).toMatch(
      /branch/i,
    );
  });
  it("explains a locked keychain", () => {
    expect(cloneErrorMessage("secretStorage", "x")).toMatch(/keychain is locked/i);
  });
  it("falls back to the raw message", () => {
    expect(cloneErrorMessage("git", "weird")).toContain("weird");
  });
  it("reads the kind of a backend error", () => {
    expect(errorKind({ kind: "cancelled", message: "m" })).toBe("cancelled");
    expect(errorKind("plain")).toBeNull();
  });
});

describe("remembered folders and new repository form", () => {
  it("stores and loads the last parent", () => {
    const data = new Map<string, string>();
    const storage = {
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
    };
    expect(loadParent("k", storage)).toBe("");
    saveParent("k", "/work", storage);
    expect(loadParent("k", storage)).toBe("/work");
    expect(loadParent("k", undefined)).toBe("");
  });

  it("checks the new repository form", () => {
    expect(newRepoReady("/x", "main")).toBe(true);
    expect(newRepoReady("", "main")).toBe(false);
    expect(newRepoReady("/x", "")).toBe(false);
    expect(newRepoReady("/x", "bad name")).toBe(false);
    expect(newRepoReady("/x", "-b")).toBe(false);
  });
});
