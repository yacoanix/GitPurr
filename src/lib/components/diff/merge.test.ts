import { describe, expect, it } from "vitest";
import {
  buildOutput,
  countConflicts,
  detectEol,
  paneBlocks,
  parseConflicts,
  sideState,
  takeAll,
  toFileText,
  toggleSide,
  togglePick,
  type Resolution,
} from "./merge";

const SIMPLE = ["a", "<<<<<<< HEAD", "o1", "o2", "=======", "t1", ">>>>>>> feature", "z", ""].join(
  "\n",
);

describe("parseConflicts", () => {
  it("splits text and a merge-style region", () => {
    const p = parseConflicts(SIMPLE);
    expect(p.conflicts).toHaveLength(1);
    const c = p.conflicts[0];
    expect(c.ours).toEqual(["o1", "o2"]);
    expect(c.theirs).toEqual(["t1"]);
    expect(c.base).toBeNull();
    expect(c.startMarker).toBe("<<<<<<< HEAD");
    expect(p.segments.map((s) => s.kind)).toEqual(["text", "conflict", "text"]);
    expect(p.finalNewline).toBe(true);
    expect(p.eol).toBe("\n");
  });

  it("reads the base section of diff3 markers", () => {
    const text =
      "<<<<<<< HEAD\nx\n||||||| merged common ancestors\nb1\nb2\n=======\ny\n>>>>>>> topic\n";
    const c = parseConflicts(text).conflicts[0];
    expect(c.ours).toEqual(["x"]);
    expect(c.base).toEqual(["b1", "b2"]);
    expect(c.theirs).toEqual(["y"]);
    expect(c.baseMarker).toBe("||||||| merged common ancestors");
  });

  it("handles multiple regions with their own indexes", () => {
    const text = "<<<<<<< a\n1\n=======\n2\n>>>>>>> b\nmid\n<<<<<<< a\n3\n=======\n4\n>>>>>>> b\n";
    const p = parseConflicts(text);
    expect(p.conflicts.map((c) => c.index)).toEqual([0, 1]);
    expect(p.conflicts[1].ours).toEqual(["3"]);
  });

  it("supports empty sides", () => {
    const c = parseConflicts("<<<<<<< a\n=======\nnew\n>>>>>>> b\n").conflicts[0];
    expect(c.ours).toEqual([]);
    expect(c.theirs).toEqual(["new"]);
  });

  it("treats unterminated markers as plain text", () => {
    const text = "<<<<<<< a\nx\n=======\ny\n";
    const p = parseConflicts(text);
    expect(p.conflicts).toHaveLength(0);
    expect(buildOutput(p, [])).toBe(text);
  });

  it("does not nest regions", () => {
    const text = "<<<<<<< a\n<<<<<<< b\nx\n=======\ny\n>>>>>>> c\n";
    const p = parseConflicts(text);
    expect(p.conflicts).toHaveLength(1);
    expect(p.conflicts[0].ours).toEqual(["x"]);
    expect(buildOutput(p, [])).toBe(text);
  });

  it("detects CRLF and strips carriage returns from lines", () => {
    const text = "a\r\n<<<<<<< HEAD\r\nx\r\n=======\r\ny\r\n>>>>>>> b\r\n";
    const p = parseConflicts(text);
    expect(p.eol).toBe("\r\n");
    expect(p.conflicts[0].ours).toEqual(["x"]);
    expect(buildOutput(p, [])).toBe(text);
    expect(buildOutput(p, [takeAll(p, "theirs")[0]])).toBe("a\r\ny\r\n");
  });

  it("handles a file without trailing newline", () => {
    const text = "a\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> b";
    const p = parseConflicts(text);
    expect(p.finalNewline).toBe(false);
    expect(buildOutput(p, [])).toBe(text);
    expect(buildOutput(p, takeAll(p, "ours"))).toBe("a\nx");
  });

  it("handles empty text", () => {
    const p = parseConflicts("");
    expect(p.segments).toEqual([]);
    expect(buildOutput(p, [])).toBe("");
  });
});

describe("detectEol", () => {
  it("defaults to LF", () => {
    expect(detectEol("abc")).toBe("\n");
    expect(detectEol("a\nb\r\n")).toBe("\n");
    expect(detectEol("a\r\nb\n")).toBe("\r\n");
  });
});

describe("buildOutput", () => {
  const p = parseConflicts(SIMPLE);

  it("round-trips an unresolved file", () => {
    expect(buildOutput(p, [])).toBe(SIMPLE);
    expect(buildOutput(p, [null])).toBe(SIMPLE);
  });

  it("takes all of one side", () => {
    expect(buildOutput(p, takeAll(p, "ours"))).toBe("a\no1\no2\nz\n");
    expect(buildOutput(p, takeAll(p, "theirs"))).toBe("a\nt1\nz\n");
  });

  it("orders both sides by click", () => {
    let r: Resolution = toggleSide(p.conflicts[0], null, "theirs");
    r = toggleSide(p.conflicts[0], r, "ours");
    expect(buildOutput(p, [r])).toBe("a\nt1\no1\no2\nz\n");
  });

  it("takes individual lines", () => {
    let r: Resolution = togglePick(null, { side: "ours", index: 1 });
    r = togglePick(r, { side: "theirs", index: 0 });
    r = togglePick(r, { side: "ours", index: 0 });
    expect(buildOutput(p, [r])).toBe("a\no2\nt1\no1\nz\n");
  });

  it("keeps other conflicts unresolved", () => {
    const two = parseConflicts(
      "<<<<<<< a\n1\n=======\n2\n>>>>>>> b\nm\n<<<<<<< a\n3\n=======\n4\n>>>>>>> b\n",
    );
    const out = buildOutput(two, [takeAll(two, "ours")[0], null]);
    expect(out).toBe("1\nm\n<<<<<<< a\n3\n=======\n4\n>>>>>>> b\n");
    expect(countConflicts(out)).toBe(1);
  });

  it("keeps the diff3 base when unresolved and drops it when resolved", () => {
    const text = "<<<<<<< a\nx\n||||||| base\nb\n=======\ny\n>>>>>>> t\n";
    const d = parseConflicts(text);
    expect(buildOutput(d, [])).toBe(text);
    expect(buildOutput(d, takeAll(d, "theirs"))).toBe("y\n");
  });

  it("allows resolving to nothing by taking an empty side", () => {
    const e = parseConflicts("<<<<<<< a\n=======\nnew\n>>>>>>> b\nrest\n");
    expect(buildOutput(e, takeAll(e, "ours"))).toBe("rest\n");
  });
});

describe("resolution helpers", () => {
  const region = parseConflicts(SIMPLE).conflicts[0];

  it("reports side state", () => {
    expect(sideState(region, null, "ours")).toBe("none");
    const one = togglePick(null, { side: "ours", index: 0 });
    expect(sideState(region, one, "ours")).toBe("some");
    expect(sideState(region, toggleSide(region, one, "ours"), "ours")).toBe("all");
  });

  it("untaking the last line makes the conflict unresolved again", () => {
    const one = togglePick(null, { side: "ours", index: 0 });
    expect(togglePick(one, { side: "ours", index: 0 })).toBeNull();
    expect(toggleSide(region, toggleSide(region, null, "ours"), "ours")).toBeNull();
  });

  it("toggles an empty side between unresolved and empty", () => {
    const e = parseConflicts("<<<<<<< a\n=======\nn\n>>>>>>> b\n").conflicts[0];
    const taken = toggleSide(e, null, "ours");
    expect(taken).toEqual([]);
    expect(sideState(e, taken, "ours")).toBe("all");
    expect(toggleSide(e, taken, "ours")).toBeNull();
  });
});

describe("toFileText", () => {
  it("converts LF editor text to the file line break", () => {
    expect(toFileText("a\nb\n", "\r\n")).toBe("a\r\nb\r\n");
    expect(toFileText("a\r\nb\n", "\n")).toBe("a\nb\n");
    expect(toFileText("a\r\nb\n", "\r\n")).toBe("a\r\nb\r\n");
  });
});

describe("paneBlocks", () => {
  it("folds long unchanged runs", () => {
    const lines = Array.from({ length: 20 }, (_, i) => `l${i}`);
    const text = `${lines.join("\n")}\n<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n${lines.join("\n")}\n`;
    const blocks = paneBlocks(parseConflicts(text), 2);
    expect(blocks.map((b) => b.kind)).toEqual(["gap", "context", "conflict", "context", "gap"]);
    const first = blocks[0];
    expect(first.kind === "gap" && first.hidden).toBe(18);
    const ctx = blocks[1];
    expect(ctx.kind === "context" && ctx.lines).toEqual(["l18", "l19"]);
  });

  it("keeps short runs whole", () => {
    const blocks = paneBlocks(parseConflicts("a\n<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n"));
    expect(blocks.map((b) => b.kind)).toEqual(["context", "conflict"]);
  });
});
