import { describe, expect, it } from "vitest";
import type { FileChange } from "#lib/api/diff.ts";
import { buildTree, capList, flattenTree, neighborIndex, splitPath } from "./tree";

describe("neighborIndex", () => {
  it("moves within the list and stops at the edges", () => {
    expect(neighborIndex(1, 1, 3)).toBe(2);
    expect(neighborIndex(1, -1, 3)).toBe(0);
    expect(neighborIndex(2, 1, 3)).toBe(-1);
    expect(neighborIndex(0, -1, 3)).toBe(-1);
  });

  it("starts at an end when nothing is focused", () => {
    expect(neighborIndex(-1, 1, 3)).toBe(0);
    expect(neighborIndex(-1, -1, 3)).toBe(2);
    expect(neighborIndex(-1, 1, 0)).toBe(-1);
  });
});

const f = (path: string): FileChange => ({
  path,
  oldPath: null,
  status: "modified",
  additions: 1,
  deletions: 0,
  isBinary: false,
});

describe("splitPath", () => {
  it("separates directory and name", () => {
    expect(splitPath("a/b/c.ts")).toEqual({ dir: "a/b/", name: "c.ts" });
    expect(splitPath("c.ts")).toEqual({ dir: "", name: "c.ts" });
  });
});

describe("buildTree", () => {
  it("nests files, sorts directories first and compresses chains", () => {
    const tree = buildTree([
      f("README.md"),
      f("src/lib/a.ts"),
      f("src/lib/b.ts"),
      f("src/main/deep/only/x.ts"),
      f("docs/guide.md"),
    ]);
    expect(tree.map((n) => n.name)).toEqual(["docs", "src", "README.md"]);
    const src = tree[1];
    if (src.type !== "dir") throw new Error("expected dir");
    expect(src.children.map((n) => n.name)).toEqual(["lib", "main/deep/only"]);
    expect(src.children[1].path).toBe("src/main/deep/only");
  });

  it("flattens respecting collapsed directories", () => {
    const tree = buildTree([f("a/x.ts"), f("a/y.ts"), f("b.ts")]);
    expect(flattenTree(tree, new Set()).map((r) => [r.node.name, r.depth])).toEqual([
      ["a", 0],
      ["x.ts", 1],
      ["y.ts", 1],
      ["b.ts", 0],
    ]);
    expect(flattenTree(tree, new Set(["a"])).map((r) => r.node.name)).toEqual(["a", "b.ts"]);
  });

  it("handles thousands of siblings", () => {
    const files = Array.from({ length: 20000 }, (_, i) => f(`dir/sub${i % 50}/file${i}.ts`));
    const tree = buildTree(files);
    expect(tree).toHaveLength(1);
    const root = tree[0];
    if (root.type !== "dir") throw new Error("expected dir");
    expect(root.children).toHaveLength(50);
  });
});

describe("capList", () => {
  const items = Array.from({ length: 10 }, (_, i) => i);

  it("keeps everything at or below the limit", () => {
    expect(capList(items, 10, false)).toEqual({ visible: items, hidden: 0 });
  });

  it("truncates above the limit and reports the hidden count", () => {
    expect(capList(items, 4, false)).toEqual({ visible: [0, 1, 2, 3], hidden: 6 });
  });

  it("shows everything on request", () => {
    expect(capList(items, 4, true)).toEqual({ visible: items, hidden: 0 });
  });
});
