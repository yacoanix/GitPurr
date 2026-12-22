import { describe, expect, it } from "vitest";
import type { DiffLine, Hunk } from "#lib/api/diff.ts";
import {
  createWordRanges,
  markRanges,
  MAX_WORDDIFF_CHARS,
  pairPartners,
  wordDiff,
} from "./worddiff";

const slice = (text: string, ranges: { start: number; end: number }[]) =>
  ranges.map((r) => text.slice(r.start, r.end));

describe("wordDiff", () => {
  it("marks only the changed word", () => {
    const d = wordDiff("const total = price * 2;", "const total = cost * 2;");
    expect(slice("const total = price * 2;", d!.old)).toEqual(["price"]);
    expect(slice("const total = cost * 2;", d!.new)).toEqual(["cost"]);
  });

  it("handles insertions and deletions at the ends", () => {
    const d = wordDiff("foo(a)", "foo(a, b)");
    expect(d!.old).toEqual([]);
    expect(slice("foo(a, b)", d!.new)).toEqual([", b"]);
    const e = wordDiff("one two three", "one three");
    expect(slice("one two three", e!.old)).toEqual(["two "]);
    expect(e!.new).toEqual([]);
  });

  it("marks several separate changes", () => {
    const a = "let x = 1; let y = 2;";
    const b = "let x = 5; let y = 9;";
    const d = wordDiff(a, b)!;
    expect(slice(a, d.old)).toEqual(["1", "2"]);
    expect(slice(b, d.new)).toEqual(["5", "9"]);
  });

  it("merges neighbouring changed words across whitespace", () => {
    const a = "alpha beta gamma delta end";
    const b = "alpha ONE TWO delta end";
    const d = wordDiff(a, b)!;
    expect(slice(a, d.old)).toEqual(["beta gamma"]);
    expect(slice(b, d.new)).toEqual(["ONE TWO"]);
  });

  it("reports whitespace changes", () => {
    const d = wordDiff("a b", "a  b")!;
    expect(slice("a  b", d.new)).toEqual(["  "]);
  });

  it("returns null for identical, unrelated and over-long lines", () => {
    expect(wordDiff("same", "same")).toBeNull();
    expect(wordDiff("completely", "different!")).toBeNull();
    const long = "x ".repeat(MAX_WORDDIFF_CHARS);
    expect(wordDiff(long, `${long}y`)).toBeNull();
  });

  it("stays fast on large token counts", () => {
    const a = Array.from({ length: 400 }, (_, i) => `w${i}`).join(" ");
    const b = Array.from({ length: 400 }, (_, i) => `w${i % 7 === 0 ? i + 1000 : i}`).join(" ");
    const start = Date.now();
    wordDiff(a.slice(0, 900), b.slice(0, 900));
    expect(Date.now() - start).toBeLessThan(500);
  });

  it("handles astral characters without splitting them", () => {
    const d = wordDiff("hi 😀 there", "hi 😎 there")!;
    expect(slice("hi 😀 there", d.old)).toEqual(["😀"]);
  });
});

describe("markRanges", () => {
  it("wraps plain text", () => {
    expect(markRanges("abcdef", [{ start: 2, end: 4 }])).toBe('ab<mark class="wd">cd</mark>ef');
  });

  it("counts entities as one character", () => {
    // Text is "a<b>c": mark "b".
    expect(markRanges("a&lt;b&gt;c", [{ start: 2, end: 3 }])).toBe(
      'a&lt;<mark class="wd">b</mark>&gt;c',
    );
    expect(markRanges("&amp;x", [{ start: 0, end: 1 }])).toBe('<mark class="wd">&amp;</mark>x');
  });

  it("keeps highlighting tags well formed", () => {
    const html = '<span class="hljs-keyword">const</span> x';
    const out = markRanges(html, [{ start: 3, end: 7 }]);
    expect(out).toBe(
      '<span class="hljs-keyword">con<mark class="wd">st</mark></span><mark class="wd"> x</mark>',
    );
  });

  it("returns the input without ranges", () => {
    expect(markRanges("<b>x</b>", [])).toBe("<b>x</b>");
  });
});

const line = (kind: DiffLine["kind"], content: string): DiffLine => ({
  kind,
  oldNo: null,
  newNo: null,
  content,
});
const hunk = (lines: DiffLine[]): Hunk => ({
  header: "@@",
  oldStart: 1,
  oldLines: 1,
  newStart: 1,
  newLines: 1,
  lines,
});

describe("createWordRanges", () => {
  it("pairs deletions with additions and computes lazily", () => {
    const d1 = line("del", "foo bar");
    const a1 = line("add", "foo baz");
    const a2 = line("add", "unpaired");
    const ctx = line("context", "foo bar");
    const hunks = [hunk([ctx, d1, a1, a2])];
    expect(pairPartners(hunks).get(d1)).toBe(a1);
    expect(pairPartners(hunks).has(a2)).toBe(false);
    const ranges = createWordRanges(hunks);
    expect(slice(d1.content, ranges(d1))).toEqual(["bar"]);
    expect(slice(a1.content, ranges(a1))).toEqual(["baz"]);
    expect(ranges(a2)).toEqual([]);
    expect(ranges(ctx)).toEqual([]);
  });
});
