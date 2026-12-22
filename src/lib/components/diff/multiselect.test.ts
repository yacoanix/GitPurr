import { describe, expect, it } from "vitest";
import type { FileChange } from "#lib/api/diff.ts";
import { actionTargets, applyClick, orderedPaths } from "./multiselect";

const f = (path: string): FileChange => ({
  path,
  oldPath: null,
  status: "modified",
  additions: 0,
  deletions: 0,
  isBinary: false,
});
const files = ["z.txt", "src/b.ts", "src/a.ts", "a.txt"].map(f);
const none = { checked: new Set<string>(), anchor: null };
const plain = { ctrl: false, shift: false };

describe("orderedPaths", () => {
  it("keeps list order and follows the tree order", () => {
    expect(orderedPaths(files, "list")).toEqual(["z.txt", "src/b.ts", "src/a.ts", "a.txt"]);
    expect(orderedPaths(files, "tree")).toEqual(["src/a.ts", "src/b.ts", "a.txt", "z.txt"]);
  });
});

describe("applyClick", () => {
  const order = orderedPaths(files, "list");

  it("plain click selects one file", () => {
    const s = applyClick(order, none, "src/b.ts", plain);
    expect([...s.checked]).toEqual(["src/b.ts"]);
    expect(s.anchor).toBe("src/b.ts");
  });

  it("ctrl toggles", () => {
    let s = applyClick(order, none, "z.txt", plain);
    s = applyClick(order, s, "a.txt", { ctrl: true, shift: false });
    expect([...s.checked].sort()).toEqual(["a.txt", "z.txt"]);
    s = applyClick(order, s, "z.txt", { ctrl: true, shift: false });
    expect([...s.checked]).toEqual(["a.txt"]);
  });

  it("shift selects a range from the anchor in both directions", () => {
    let s = applyClick(order, none, "z.txt", plain);
    s = applyClick(order, s, "src/a.ts", { ctrl: false, shift: true });
    expect([...s.checked]).toEqual(["z.txt", "src/b.ts", "src/a.ts"]);
    s = applyClick(order, s, "z.txt", { ctrl: false, shift: true });
    expect([...s.checked]).toEqual(["z.txt"]);
    const back = applyClick(order, { checked: new Set(["a.txt"]), anchor: "a.txt" }, "src/b.ts", {
      ctrl: false,
      shift: true,
    });
    expect([...back.checked]).toEqual(["src/b.ts", "src/a.ts", "a.txt"]);
  });

  it("ctrl+shift adds the range to the selection", () => {
    let s = applyClick(order, none, "z.txt", plain);
    s = applyClick(order, s, "a.txt", { ctrl: true, shift: false });
    s = applyClick(order, s, "src/a.ts", { ctrl: true, shift: true });
    expect([...s.checked].sort()).toEqual(["a.txt", "src/a.ts", "z.txt"]);
  });
});

describe("actionTargets", () => {
  it("acts on the selection only when it contains the clicked file", () => {
    const checked = new Set(["z.txt", "a.txt"]);
    expect(actionTargets(files, checked, "a.txt").map((x) => x.path)).toEqual(["z.txt", "a.txt"]);
    expect(actionTargets(files, checked, "src/b.ts").map((x) => x.path)).toEqual(["src/b.ts"]);
    expect(actionTargets(files, new Set(["z.txt"]), "z.txt").map((x) => x.path)).toEqual(["z.txt"]);
  });
});
