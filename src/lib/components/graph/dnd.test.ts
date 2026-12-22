import { beforeEach, describe, expect, it } from "vitest";
import { setLocale } from "#lib/i18n/index.ts";
import { canDrop, dropKey, dropMenu, mergePlan, rebasePlan, targetOf } from "./dnd";

beforeEach(() => setLocale("en"));

const local = { name: "feature", remote: false };

describe("drop targets", () => {
  it("rejects dropping a branch on itself but allows its remote copy", () => {
    expect(canDrop(local, "feature")).toBe(false);
    expect(canDrop(local, "main")).toBe(true);
    expect(canDrop({ name: "origin/feature", remote: true }, "feature")).toBe(true);
  });

  it("resolves the target branch from the closest marked element", () => {
    const stub = (branch: string | null) =>
      ({
        closest: (selector: string) => {
          expect(selector).toBe("[data-drop-branch]");
          return branch === null ? null : { getAttribute: () => branch };
        },
      }) as unknown as Element;
    expect(targetOf(stub("main"))).toBe("main");
    expect(targetOf(stub(null))).toBeNull();
    expect(targetOf(null)).toBeNull();
  });

  it("builds a stable highlight key", () => {
    expect(dropKey("main")).toBe("local:main");
  });
});

describe("plans", () => {
  it("merging into the current branch needs no checkout", () => {
    expect(mergePlan(local, "main", "main")).toEqual({
      checkout: null,
      action: "merge",
      ref: "feature",
    });
  });

  it("merging into another branch checks the target out first", () => {
    expect(mergePlan(local, "main", "develop")).toEqual({
      checkout: "main",
      action: "merge",
      ref: "feature",
    });
  });

  it("rebasing the dragged branch checks it out unless it is current", () => {
    expect(rebasePlan(local, "main", "feature")?.checkout).toBeNull();
    expect(rebasePlan(local, "main", "main")).toEqual({
      checkout: "feature",
      action: "rebase",
      ref: "main",
    });
  });

  it("cannot rebase a remote branch", () => {
    expect(rebasePlan({ name: "origin/x", remote: true }, "main", "main")).toBeNull();
  });
});

describe("dropMenu", () => {
  it("is empty when dropped on itself", () => {
    expect(dropMenu(local, "feature", "main").items).toEqual([]);
  });

  it("uses plain labels when the needed branch is already checked out", () => {
    const { items } = dropMenu(local, "main", "main");
    expect(items.map((i) => i.label)).toEqual([
      "Merge feature into main",
      "Checkout feature and rebase it onto main",
    ]);
  });

  it("spells out the checkout when another branch is current", () => {
    const { items, plans } = dropMenu(local, "main", "develop");
    expect(items.map((i) => i.label)).toEqual([
      "Checkout main and merge feature into it",
      "Checkout feature and rebase it onto main",
    ]);
    expect(plans.merge.checkout).toBe("main");
    expect(plans.rebase.checkout).toBe("feature");
  });

  it("uses the plain rebase label when the dragged branch is current", () => {
    const { items } = dropMenu(local, "main", "feature");
    expect(items[1].label).toBe("Rebase feature onto main");
  });

  it("offers only merge for remote branches", () => {
    const { items } = dropMenu({ name: "origin/x", remote: true }, "main", "main");
    expect(items.map((i) => i.id)).toEqual(["merge"]);
    expect(items[0].label).toBe("Merge origin/x into main");
  });
});
