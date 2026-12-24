/** Pure fuzzy matching: case- and accent-insensitive subsequence with tiered ranking. */

export interface FuzzyMatch {
  score: number;
  /** UTF-16 offsets of the matched characters in the original text, ascending. */
  indices: number[];
}

/** Score of one tier; bonuses and penalties never cross it. */
export const TIER = 1000;
const EXACT = 4;
const PREFIX = 3;
const WORD_START = 2;
const INNER = 1;
const SCATTERED = 0;

interface Folded {
  /** Lowercased text without diacritics. */
  text: string;
  /** For each unit of `text`, the offset of its source character. */
  map: number[];
  /** For each unit of `text`, whether a word begins there. */
  starts: boolean[];
}

const SEPARATOR = /[\s/\\_\-.:,()#@[\]]/;

function foldChar(ch: string): string {
  return ch.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

export function fold(source: string): Folded {
  let text = "";
  const map: number[] = [];
  const starts: boolean[] = [];
  let offset = 0;
  let previous = "";
  for (const ch of source) {
    const folded = foldChar(ch);
    const camel = previous !== previous.toUpperCase() && ch !== ch.toLowerCase();
    const start = previous === "" || SEPARATOR.test(previous) || camel;
    for (let i = 0; i < folded.length; i++) {
      text += folded[i];
      map.push(offset);
      starts.push(i === 0 && start && !SEPARATOR.test(ch));
    }
    offset += ch.length;
    if (folded) previous = ch;
  }
  return { text, map, starts };
}

/** Offsets of a subsequence match, preferring runs and word starts; `null` when none. */
function scatter(target: Folded, query: string): number[] | null {
  // Latest position each query character may take for the rest to still fit.
  const latest = new Array<number>(query.length);
  let from = target.text.length - 1;
  for (let q = query.length - 1; q >= 0; q--) {
    const at = target.text.lastIndexOf(query[q], from);
    if (at < 0 || from < 0) return null;
    latest[q] = at;
    from = at - 1;
  }
  const out: number[] = [];
  let next = 0;
  for (let q = 0; q < query.length; q++) {
    let at = target.text.indexOf(query[q], next);
    if (at !== next || q === 0) {
      for (let s = at; s >= 0 && s <= latest[q]; s = target.text.indexOf(query[q], s + 1)) {
        if (target.starts[s]) {
          at = s;
          break;
        }
      }
    }
    out.push(at);
    next = at + 1;
  }
  return out;
}

/** Matches `query` against `source`; `null` when it is not a subsequence. */
export function fuzzyMatch(query: string, source: string): FuzzyMatch | null {
  const needle = fold(query.trim()).text;
  if (!needle) return { score: 0, indices: [] };
  const target = fold(source);
  const first = target.text.indexOf(needle);
  let tier: number;
  let positions: number[] | null;
  let bonus = 0;
  if (first >= 0) {
    let at = first;
    while (at >= 0 && !target.starts[at]) at = target.text.indexOf(needle, at + 1);
    if (first === 0) {
      tier = needle.length === target.text.length ? EXACT : PREFIX;
      at = 0;
    } else if (at >= 0) {
      tier = WORD_START;
    } else {
      tier = INNER;
      at = first;
    }
    positions = Array.from({ length: needle.length }, (_, i) => at + i);
  } else {
    positions = scatter(target, needle);
    if (!positions) return null;
    tier = SCATTERED;
    for (let i = 0; i < positions.length; i++) {
      if (target.starts[positions[i]]) bonus += 20;
      if (i > 0 && positions[i] === positions[i - 1] + 1) bonus += 10;
    }
  }
  const score = tier * TIER + 100 + Math.min(bonus, 400) - Math.min(target.text.length, 100);
  const indices = [...new Set(positions.map((p) => target.map[p]))];
  return { score, indices };
}

export interface Segment {
  text: string;
  match: boolean;
}

/** Splits `text` into matched and unmatched runs for highlighting. */
export function segments(text: string, indices: readonly number[]): Segment[] {
  const marked = new Set(indices);
  const out: Segment[] = [];
  let offset = 0;
  for (const ch of text) {
    const match = marked.has(offset);
    const last = out[out.length - 1];
    if (last && last.match === match) last.text += ch;
    else out.push({ text: ch, match });
    offset += ch.length;
  }
  return out;
}
