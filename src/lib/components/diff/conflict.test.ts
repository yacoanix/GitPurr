import { describe, expect, it } from "vitest";
import { conflictLines, markerOf } from "./conflict";

describe("markerOf", () => {
  it("recognises conflict markers", () => {
    expect(markerOf("<<<<<<< HEAD")).toBe("ours");
    expect(markerOf("||||||| base")).toBe("base");
    expect(markerOf("=======")).toBe("separator");
    expect(markerOf(">>>>>>> feature")).toBe("theirs");
  });

  it("ignores ordinary text", () => {
    expect(markerOf("const a = 1;")).toBeNull();
    expect(markerOf("======== heading")).toBeNull();
    expect(markerOf("<<<<<< six")).toBeNull();
  });
});

describe("conflictLines", () => {
  it("numbers and escapes lines", () => {
    const { lines, hidden } = conflictLines("a < b\n<<<<<<< HEAD\nx\n", null);
    expect(lines.map((l) => l.no)).toEqual([1, 2, 3]);
    expect(lines[0].html).toBe("a &lt; b");
    expect(lines[1].marker).toBe("ours");
    expect(hidden).toBe(0);
  });

  it("returns nothing for empty text and cuts long files", () => {
    expect(conflictLines("", null).lines).toEqual([]);
    const { lines, hidden } = conflictLines("1\n2\n3\n4", null, 2);
    expect(lines).toHaveLength(2);
    expect(hidden).toBe(2);
  });
});
