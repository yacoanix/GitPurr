import type { DiffLine, Hunk } from "#lib/api/diff.ts";
import { pairLines } from "./rows";

/** Half open range of UTF-16 offsets inside a line. */
export interface Range {
  start: number;
  end: number;
}

/** Lines longer than this are not compared word by word. */
export const MAX_WORDDIFF_CHARS = 1000;
/** Limit of the LCS table (tokens of the old line times tokens of the new one). */
const MAX_CELLS = 40_000;
/** Pairs where more than this share of a line changed are left to the line colors. */
const MAX_CHANGED_RATIO = 0.85;

const TOKEN = /\s+|[\p{L}\p{N}_]+|[^\s\p{L}\p{N}_]/gu;

interface Token {
  text: string;
  start: number;
}

function tokenize(text: string): Token[] {
  const tokens: Token[] = [];
  for (const m of text.matchAll(TOKEN)) tokens.push({ text: m[0], start: m.index });
  return tokens;
}

/** Merges touching ranges and ranges separated only by whitespace. */
function merge(ranges: Range[], text: string): Range[] {
  const out: Range[] = [];
  for (const r of ranges) {
    const last = out[out.length - 1];
    if (last && text.slice(last.end, r.start).trim() === "") last.end = r.end;
    else out.push({ ...r });
  }
  return out;
}

function covered(ranges: Range[]): number {
  return ranges.reduce((n, r) => n + (r.end - r.start), 0);
}

/**
 * Changed spans of two versions of a line: tokens (words, whitespace runs, single
 * symbols) are aligned with a longest common subsequence after trimming the common
 * prefix and suffix. Returns `null` when the lines are too long, identical, or so
 * different that marking words would only add noise.
 */
export function wordDiff(oldText: string, newText: string): { old: Range[]; new: Range[] } | null {
  if (oldText === newText) return null;
  if (oldText.length > MAX_WORDDIFF_CHARS || newText.length > MAX_WORDDIFF_CHARS) return null;
  const a = tokenize(oldText);
  const b = tokenize(newText);

  let head = 0;
  while (head < a.length && head < b.length && a[head].text === b[head].text) head++;
  let tail = 0;
  while (
    tail < a.length - head &&
    tail < b.length - head &&
    a[a.length - 1 - tail].text === b[b.length - 1 - tail].text
  ) {
    tail++;
  }
  const am = a.slice(head, a.length - tail);
  const bm = b.slice(head, b.length - tail);

  const keepA = new Set<number>();
  const keepB = new Set<number>();
  if (am.length > 0 && bm.length > 0 && am.length * bm.length <= MAX_CELLS) {
    const w = bm.length + 1;
    const table = new Uint16Array((am.length + 1) * w);
    for (let i = am.length - 1; i >= 0; i--) {
      for (let j = bm.length - 1; j >= 0; j--) {
        table[i * w + j] =
          am[i].text === bm[j].text
            ? table[(i + 1) * w + j + 1] + 1
            : Math.max(table[(i + 1) * w + j], table[i * w + j + 1]);
      }
    }
    let i = 0;
    let j = 0;
    while (i < am.length && j < bm.length) {
      if (am[i].text === bm[j].text) {
        keepA.add(i++);
        keepB.add(j++);
      } else if (table[(i + 1) * w + j] >= table[i * w + j + 1]) i++;
      else j++;
    }
  }

  const changed = (tokens: Token[], keep: Set<number>): Range[] =>
    tokens.flatMap((t, i) =>
      keep.has(i) ? [] : [{ start: t.start, end: t.start + t.text.length }],
    );
  const oldRanges = merge(changed(am, keepA), oldText);
  const newRanges = merge(changed(bm, keepB), newText);
  if (oldRanges.length === 0 && newRanges.length === 0) return null;

  const ratio = (ranges: Range[], text: string) =>
    text.trim().length === 0 ? 0 : covered(ranges) / text.length;
  if (
    ratio(oldRanges, oldText) > MAX_CHANGED_RATIO &&
    ratio(newRanges, newText) > MAX_CHANGED_RATIO
  ) {
    return null;
  }
  return { old: oldRanges, new: newRanges };
}

const ENTITY = /&(?:amp|lt|gt|quot|#x27|#39);/y;
const OPEN = '<mark class="wd">';
const CLOSE = "</mark>";

/**
 * Wraps the text offsets in `ranges` of highlighted HTML (tags and entities count as
 * zero and one characters) in `<mark class="wd">`, closing and reopening the mark
 * around syntax highlighting tags so the markup stays well formed.
 */
export function markRanges(html: string, ranges: Range[]): string {
  if (ranges.length === 0) return html;
  let out = "";
  let text = 0;
  let ri = 0;
  let open = false;
  let i = 0;
  const sync = () => {
    while (ri < ranges.length && text >= ranges[ri].end) ri++;
    const want = ri < ranges.length && text >= ranges[ri].start;
    if (want && !open) out += OPEN;
    else if (!want && open) out += CLOSE;
    open = want;
  };
  while (i < html.length) {
    if (html[i] === "<") {
      const end = html.indexOf(">", i);
      const tag = html.slice(i, end < 0 ? html.length : end + 1);
      sync();
      out += open ? CLOSE + tag + OPEN : tag;
      i += tag.length;
      continue;
    }
    sync();
    let unit = html[i];
    if (unit === "&") {
      ENTITY.lastIndex = i;
      const m = ENTITY.exec(html);
      if (m) unit = m[0];
    }
    out += unit;
    i += unit.length;
    text++;
  }
  if (open) out += CLOSE;
  return out.split(`${OPEN}${CLOSE}`).join("");
}

/** Lines of a hunk that replace each other: a deletion and the addition in the same slot. */
export function pairPartners(hunks: Hunk[]): Map<DiffLine, DiffLine> {
  const partners = new Map<DiffLine, DiffLine>();
  for (const hunk of hunks) {
    for (const row of pairLines(hunk.lines)) {
      if (row.kind === "pair" && row.left?.kind === "del" && row.right?.kind === "add") {
        partners.set(row.left, row.right);
        partners.set(row.right, row.left);
      }
    }
  }
  return partners;
}

/** Lazily computed changed ranges of every paired line of a diff. */
export function createWordRanges(hunks: Hunk[]): (line: DiffLine) => Range[] {
  const partners = pairPartners(hunks);
  const cache = new Map<DiffLine, Range[]>();
  return (line) => {
    const cached = cache.get(line);
    if (cached) return cached;
    const other = partners.get(line);
    let ranges: Range[] = [];
    if (other) {
      const del = line.kind === "del" ? line : other;
      const add = line.kind === "del" ? other : line;
      const diff = wordDiff(del.content, add.content);
      if (diff) {
        cache.set(del, diff.old);
        cache.set(add, diff.new);
        ranges = line === del ? diff.old : diff.new;
      }
    }
    cache.set(line, ranges);
    return ranges;
  };
}
