import { describe, expect, it } from "vitest";
import { ignoreOptions } from "./ignore";

describe("ignoreOptions", () => {
  it("finds the extension and the folder of a nested file", () => {
    expect(ignoreOptions("src/out/a.log")).toEqual({ extension: "log", folder: "src/out" });
  });

  it("uses the last extension and skips dotfiles", () => {
    expect(ignoreOptions("a.tar.gz").extension).toBe("gz");
    expect(ignoreOptions(".env").extension).toBeNull();
    expect(ignoreOptions("dir/.env").extension).toBeNull();
    expect(ignoreOptions("Makefile").extension).toBeNull();
    expect(ignoreOptions("trailing.").extension).toBeNull();
  });

  it("has no folder for files at the root", () => {
    expect(ignoreOptions("a.txt").folder).toBeNull();
    expect(ignoreOptions("/a.txt").folder).toBeNull();
  });
});
