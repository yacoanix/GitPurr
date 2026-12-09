import { describe, expect, it } from "vitest";
import { defaultPath, folderName, freeBranches, suggestPath, worktreeReady } from "./worktree";

describe("worktree dialog helpers", () => {
  it("turns branch names into folder names", () => {
    expect(folderName("feature/my branch")).toBe("feature-my-branch");
    expect(folderName("  ")).toBe("worktree");
    expect(folderName("v1.2_x")).toBe("v1.2_x");
  });

  it("suggests a folder inside a picked parent and next to the repository", () => {
    expect(suggestPath("C:\\work\\", "fix/a")).toBe("C:\\work/fix-a");
    expect(suggestPath("/work", "fix/a")).toBe("/work/fix-a");
    expect(defaultPath("/work/app/", "fix/a")).toBe("/work/app-fix-a");
  });

  it("only offers branches that are not checked out elsewhere", () => {
    expect(
      freeBranches(["main", "dev", "x"], [{ branch: "main" }, { branch: null }, { branch: "x" }]),
    ).toEqual(["dev"]);
  });

  it("needs a folder plus a valid new name or an existing branch", () => {
    expect(worktreeReady("new", "/w", "feat", "", true)).toBe(true);
    expect(worktreeReady("new", "/w", "feat", "", false)).toBe(false);
    expect(worktreeReady("new", "/w", " ", "", true)).toBe(false);
    expect(worktreeReady("new", " ", "feat", "", true)).toBe(false);
    expect(worktreeReady("existing", "/w", "", "dev", false)).toBe(true);
    expect(worktreeReady("existing", "/w", "", "", false)).toBe(false);
  });
});
