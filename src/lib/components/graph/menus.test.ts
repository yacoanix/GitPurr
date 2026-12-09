import { beforeEach, describe, expect, it } from "vitest";
import { setLocale } from "$lib/i18n";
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
      "copy-sha",
      "copy-message",
    ]);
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
    expect(ids(stash)).toEqual(["copy-sha", "copy-message"]);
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
      "create-branch",
      "delete-remote",
      "copy-name",
    ]);
    expect(find(remote, "merge")?.label).toBe("Merge origin/dev into main");
  });

  it("builds the tag menu", () => {
    const tag: MenuTarget = { type: "tag", name: "v1" };
    expect(ids(tag)).toEqual(["delete-tag", "copy-name"]);
    expect(find(tag, "delete-tag")?.danger).toBe(true);
  });

  it("uses Spanish labels when the locale changes", () => {
    setLocale("es");
    expect(find({ type: "tag", name: "v1" }, "delete-tag")?.label).toBe("Eliminar etiqueta");
  });
});
