import { beforeEach, describe, expect, it } from "vitest";
import { setLocale } from "#lib/i18n/index.ts";
import { buildMenu, type MenuContext, type MenuTarget } from "./menus";

const ctx: MenuContext = { current: "main", locked: false };
const ids = (target: MenuTarget, c: MenuContext = ctx) => buildMenu(target, c).map((i) => i.id);
const find = (target: MenuTarget, id: string, c: MenuContext = ctx) =>
  buildMenu(target, c).find((i) => i.id === id);

const commit: MenuTarget = { type: "commit", sha: "abc1234", summary: "msg", isStash: false };

beforeEach(() => setLocale("en"));

describe("commit menu", () => {
  it("offers the commit operations in order", () => {
    expect(ids(commit)).toEqual([
      "checkout-commit",
      "create-branch",
      "create-tag",
      "cherry-pick",
      "revert",
      "reset",
      "rebase-interactive",
      "rewrite",
      "copy-sha",
      "copy-short-sha",
      "copy-message",
    ]);
  });

  it("nests the quick history actions and marks drop as dangerous", () => {
    const rewrite = find(commit, "rewrite");
    expect(rewrite?.children?.map((c) => c.id)).toEqual([
      "rewrite-reword",
      "rewrite-squash",
      "rewrite-move-up",
      "rewrite-move-down",
      "rewrite-drop",
    ]);
    expect(rewrite?.children?.find((c) => c.id === "rewrite-drop")?.danger).toBe(true);
  });

  it("disables history editing on a detached HEAD and quick actions on merge commits", () => {
    const detached = { ...ctx, current: null };
    expect(find(commit, "rebase-interactive", detached)?.disabled).toBe(true);
    expect(find(commit, "rewrite", detached)?.disabled).toBe(true);
    const merge = { ...commit, isMerge: true } as MenuTarget;
    expect(find(merge, "rebase-interactive")?.disabled).toBe(false);
    expect(find(merge, "rewrite")?.disabled).toBe(true);
    expect(find(commit, "rewrite")?.disabled).toBe(false);
  });

  it("offers opening the commit on a known host only", () => {
    expect(find(commit, "open-web")).toBeUndefined();
    const web = find(commit, "open-web", { ...ctx, webHost: "gitlab" });
    expect(web?.label).toContain("GitLab");
    const stash = { ...commit, isStash: true } as MenuTarget;
    expect(find(stash, "open-web", { ...ctx, webHost: "github" })).toBeUndefined();
  });

  it("shows shortcut hints on push and pull", () => {
    const local: MenuTarget = { type: "local", name: "main", isCurrent: true, remoteRef: null };
    expect(find(local, "push")?.hint).toBe("Ctrl+Shift+P");
    expect(find(local, "pull")?.hint).toBe("Ctrl+Shift+L");
  });

  it("nests the reset modes and marks hard as dangerous", () => {
    const reset = find(commit, "reset");
    expect(reset?.children?.map((c) => c.id)).toEqual(["reset-soft", "reset-mixed", "reset-hard"]);
    expect(reset?.children?.find((c) => c.id === "reset-hard")?.danger).toBe(true);
  });

  it("disables history changing items while locked but keeps copy enabled", () => {
    const items = buildMenu(commit, { ...ctx, locked: true });
    for (const item of items) {
      expect(item.disabled === true).toBe(!item.id.startsWith("copy"));
    }
  });

  it("only copies for stash commits", () => {
    const stash: MenuTarget = { ...commit, isStash: true } as MenuTarget;
    expect(ids(stash)).toEqual(["copy-sha", "copy-short-sha", "copy-message"]);
    expect(buildMenu(stash, ctx).some((i) => i.separator)).toBe(false);
  });
});

describe("local branch menu", () => {
  const other: MenuTarget = { type: "local", name: "feature", isCurrent: false, remoteRef: null };
  const current: MenuTarget = { type: "local", name: "main", isCurrent: true, remoteRef: null };

  it("labels merge and rebase with both branch names", () => {
    expect(find(other, "merge")?.label).toBe("Merge feature into main");
    expect(find(other, "rebase")?.label).toBe("Rebase main onto feature");
    expect(find(other, "merge")?.disabled).toBe(false);
  });

  it("disables checkout, merge, rebase and delete for the current branch", () => {
    for (const id of ["checkout", "merge", "rebase", "delete"]) {
      expect(find(current, id)?.disabled, id).toBe(true);
    }
    expect(find(current, "rename")?.disabled).toBe(false);
  });

  it("disables merge and rebase on a detached HEAD", () => {
    const detached = { current: null, locked: false };
    expect(find(other, "merge", detached)?.disabled).toBe(true);
    expect(find(other, "checkout", detached)?.disabled).toBe(false);
  });

  it("offers deleting the remote branch only when there is one", () => {
    expect(ids(other)).not.toContain("delete-remote");
    const tracked: MenuTarget = { ...other, remoteRef: "origin/feature" } as MenuTarget;
    const item = find(tracked, "delete-remote");
    expect(item?.label).toContain("origin/feature");
    expect(item?.danger).toBe(true);
  });

  it("offers push for every branch and pull only for the current one", () => {
    expect(find(other, "push")?.label).toBe("Push feature");
    expect(find(other, "pull")).toBeUndefined();
    expect(find(current, "pull")?.label).toBe("Pull main");
    expect(find(current, "push")?.disabled).toBe(false);
    expect(find(current, "push", { current: "main", locked: true })?.disabled).toBe(true);
  });

  it("marks local delete as dangerous", () => {
    expect(find(other, "delete")?.danger).toBe(true);
  });
});

describe("remote branch and tag menus", () => {
  const remote: MenuTarget = {
    type: "remote",
    fullName: "origin/dev",
    remote: "origin",
    name: "dev",
  };

  it("creates a tracking branch on checkout and merges the full ref", () => {
    expect(ids(remote)).toEqual([
      "checkout",
      "merge",
      "rebase",
      "pull-merge",
      "fetch-remote",
      "create-branch",
      "delete-remote",
      "toggle-visible",
      "solo",
      "copy-name",
    ]);
    expect(find(remote, "pull-merge")?.label).toBe("Pull origin/dev into main (merge)");
    expect(find(remote, "fetch-remote")?.label).toBe("Fetch origin");
    expect(find(remote, "merge")?.label).toBe("Merge origin/dev into main");
  });

  it("builds the tag menu", () => {
    const tag: MenuTarget = { type: "tag", name: "v1" };
    expect(ids(tag)).toEqual([
      "checkout-tag",
      "push-tag",
      "push-all-tags",
      "delete-tag",
      "delete-remote-tag",
      "copy-name",
    ]);
    expect(find(tag, "delete-tag")?.danger).toBe(true);
    expect(find(tag, "delete-remote-tag")?.danger).toBe(true);
    const locked = { ...ctx, locked: true };
    expect(find(tag, "checkout-tag", locked)?.disabled).toBe(true);
    expect(find(tag, "push-tag", locked)?.disabled).toBe(true);
  });

  it("offers push all tags from the section header", () => {
    expect(ids({ type: "tags" })).toEqual(["push-all-tags"]);
  });

  it("uses Spanish labels when the locale changes", () => {
    setLocale("es");
    expect(find({ type: "tag", name: "v1" }, "delete-tag")?.label).toBe("Eliminar etiqueta");
  });
});

describe("stash and remote repository menus", () => {
  const stash: MenuTarget = { type: "stash", index: 1, message: "WIP on main" };

  it("offers apply, pop, branch, drop and copy for a stash", () => {
    expect(ids(stash)).toEqual(["apply", "pop", "create-branch", "drop", "copy-message"]);
    expect(find(stash, "drop")?.danger).toBe(true);
  });

  it("disables stash actions that touch the worktree while locked", () => {
    const locked = { current: "main", locked: true };
    expect(find(stash, "apply", locked)?.disabled).toBe(true);
    expect(find(stash, "copy-message", locked)?.disabled).toBeUndefined();
  });

  it("builds the remote menu", () => {
    const remote: MenuTarget = { type: "remoteRepo", name: "origin", url: "https://x/y.git" };
    expect(ids(remote)).toEqual(["fetch", "edit-url", "rename", "remove", "copy-url"]);
    expect(find(remote, "remove")?.danger).toBe(true);
  });
});

describe("compare entry", () => {
  it("is offered when another commit was selected before", () => {
    const withBase: MenuTarget = { ...commit, compareBase: "def5678abc" } as MenuTarget;
    expect(ids(withBase)).toContain("compare");
    expect(find(withBase, "compare")?.label).toContain("def5678");
  });

  it("is hidden without a base, for the same commit and on stashes", () => {
    expect(ids(commit)).not.toContain("compare");
    expect(ids({ ...commit, compareBase: "abc1234" } as MenuTarget)).not.toContain("compare");
    expect(ids({ ...commit, compareBase: null } as MenuTarget)).not.toContain("compare");
    expect(ids({ ...commit, isStash: true, compareBase: "def" } as MenuTarget)).not.toContain(
      "compare",
    );
  });
});

describe("file menu", () => {
  const file = (status: "modified" | "added" | "deleted", sha: string | null): MenuTarget => ({
    type: "file",
    filePath: "src/a.ts",
    status,
    sha,
  });

  it("offers history, blame and copy path", () => {
    expect(ids(file("modified", "abc"))).toEqual(["history", "blame", "copy-path"]);
    expect(find(file("modified", "abc"), "blame")?.disabled).toBeFalsy();
  });

  it("cannot blame deleted files or untracked working files", () => {
    expect(find(file("deleted", "abc"), "blame")?.disabled).toBe(true);
    expect(find(file("added", null), "blame")?.disabled).toBe(true);
    expect(find(file("added", "abc"), "blame")?.disabled).toBeFalsy();
    expect(find(file("deleted", "abc"), "history")?.disabled).toBeFalsy();
  });
});

describe("untracked file menu", () => {
  const untracked = (filePath: string): MenuTarget => ({
    type: "file",
    filePath,
    status: "added",
    sha: null,
    untracked: true,
  });

  it("offers the ignore entries with the concrete extension and folder", () => {
    expect(ids(untracked("src/out/a.log"))).toEqual([
      "history",
      "blame",
      "ignore-file",
      "ignore-extension",
      "ignore-folder",
      "copy-path",
    ]);
    expect(find(untracked("src/out/a.log"), "ignore-extension")?.label).toBe("Ignore all *.log");
    expect(find(untracked("src/out/a.log"), "ignore-folder")?.label).toBe("Ignore folder src/out/");
  });

  it("disables the entries that do not apply", () => {
    expect(find(untracked("Makefile"), "ignore-extension")?.disabled).toBe(true);
    expect(find(untracked("Makefile"), "ignore-folder")?.disabled).toBe(true);
    expect(find(untracked("Makefile"), "ignore-file")?.disabled).toBeFalsy();
    expect(find(untracked("a.txt"), "history")?.disabled).toBe(true);
  });

  it("does not offer ignoring for tracked files", () => {
    const tracked: MenuTarget = { type: "file", filePath: "a.txt", status: "modified", sha: null };
    expect(ids(tracked)).toEqual(["history", "blame", "copy-path"]);
  });
});

describe("submodule menu", () => {
  const sub = (state: "upToDate" | "uninitialized"): MenuTarget => ({
    type: "submodule",
    path: "libs/dep",
    state,
    absPath: "/r/libs/dep",
  });

  it("offers init for an uninitialized submodule and update otherwise", () => {
    expect(ids(sub("uninitialized"))).toEqual(["init-update", "open", "copy-path"]);
    expect(find(sub("uninitialized"), "open")?.disabled).toBe(true);
    expect(ids(sub("upToDate"))).toEqual(["update", "open", "copy-path"]);
    expect(find(sub("upToDate"), "open")?.disabled).toBeFalsy();
  });

  it("disables the update while an operation runs", () => {
    expect(find(sub("upToDate"), "update", { ...ctx, locked: true })?.disabled).toBe(true);
  });
});

describe("worktree menus", () => {
  const wt = (over: Partial<Extract<MenuTarget, { type: "worktree" }>> = {}): MenuTarget => ({
    type: "worktree",
    path: "/w",
    isMain: false,
    isCurrent: false,
    locked: false,
    prunable: false,
    ...over,
  });

  it("offers open, remove, prune and copy for a linked worktree", () => {
    expect(ids(wt())).toEqual(["open", "remove", "prune", "copy-path"]);
    expect(find(wt(), "remove")?.danger).toBe(true);
    expect(find(wt(), "prune")?.disabled).toBe(true);
    expect(find(wt({ prunable: true }), "prune")?.disabled).toBeFalsy();
    expect(find(wt({ prunable: true }), "open")?.disabled).toBe(true);
  });

  it("cannot remove the main or the current worktree", () => {
    expect(ids(wt({ isMain: true }))).not.toContain("remove");
    expect(find(wt({ isCurrent: true }), "remove")?.disabled).toBe(true);
    expect(find(wt({ isCurrent: true }), "open")?.disabled).toBe(true);
  });

  it("builds the section header menu", () => {
    expect(ids({ type: "worktrees" })).toEqual(["add", "prune"]);
  });
});

describe("pull request entries of the local branch menu", () => {
  const tracked: MenuTarget = {
    type: "local",
    name: "feature",
    isCurrent: false,
    remoteRef: "origin/feature",
  };
  const withPrs = (existing: number | null): MenuContext => ({
    ...ctx,
    pullRequests: { remote: "origin", noun: "pull request", existing: () => existing },
  });

  it("offers creating one for a branch that tracks the hosting remote", () => {
    expect(find(tracked, "create-pr", withPrs(null))?.label).toBe("Create pull request...");
    expect(find(tracked, "open-pr", withPrs(null))).toBeUndefined();
  });

  it("offers opening the existing one instead", () => {
    expect(find(tracked, "open-pr", withPrs(12))?.label).toBe("Open pull request #12");
    expect(find(tracked, "create-pr", withPrs(12))).toBeUndefined();
  });

  it("stays out of the way without hosting or without an upstream on it", () => {
    expect(ids(tracked)).not.toContain("create-pr");
    const other: MenuTarget = { ...tracked, remoteRef: "upstream/feature" } as MenuTarget;
    expect(ids(other, withPrs(null))).not.toContain("create-pr");
    const none: MenuTarget = { ...tracked, remoteRef: null } as MenuTarget;
    expect(ids(none, withPrs(null))).not.toContain("create-pr");
    expect(ids(tracked, { ...ctx, pullRequests: null })).not.toContain("create-pr");
  });
});
