/** A path that matches the query, with the character indices to highlight. */
export interface FileMatch {
  path: string;
  score: number;
  /** Indices (ascending) of the matched characters in `path`; empty for an empty query. */
  positions: number[];
}

const SEPARATORS = new Set(["/", "\\", ".", "_", "-", " "]);

/** The character at `i` starts a word: after a separator, or a capital after a lowercase. */
function isBoundary(path: string, i: number): boolean {
  if (i === 0) return true;
  const prev = path[i - 1];
  if (SEPARATORS.has(prev)) return true;
  const ch = path[i];
  return prev === prev.toLowerCase() && prev !== prev.toUpperCase() && ch !== ch.toLowerCase();
}

/**
 * Subsequence match of `query` (already lowercased) in `path`, tightened so the matched
 * characters sit as close together as possible. Returns `null` when it does not match.
 */
function subsequence(lower: string, query: string): number[] | null {
  let end = -1;
  let qi = 0;
  for (let i = 0; i < lower.length && qi < query.length; i++) {
    if (lower[i] === query[qi]) {
      qi++;
      end = i;
    }
  }
  if (qi < query.length) return null;
  // Walk back from the end of the first match to the latest start that still matches.
  const positions: number[] = new Array<number>(query.length);
  qi = query.length - 1;
  for (let i = end; i >= 0 && qi >= 0; i--) {
    if (lower[i] === query[qi]) {
      positions[qi] = i;
      qi--;
    }
  }
  return positions;
}

/**
 * Score of `path` for `query`; higher is better, `null` means no match. Rewards a match
 * inside the file name, whole-word and consecutive runs, and short paths.
 */
export function fuzzyMatch(path: string, query: string): FileMatch | null {
  const q = query.replace(/\s+/g, "").toLowerCase();
  if (q === "") return { path, score: 0, positions: [] };
  const lower = path.toLowerCase();
  const positions = subsequence(lower, q);
  if (!positions) return null;

  const nameStart = path.lastIndexOf("/") + 1;
  const name = lower.slice(nameStart);
  let score = 0;
  let run = 0;
  for (let k = 0; k < positions.length; k++) {
    const pos = positions[k];
    run = k > 0 && pos === positions[k - 1] + 1 ? run + 1 : 0;
    score += 4 + run * 6;
    if (isBoundary(path, pos)) score += 10;
    if (pos >= nameStart) score += 5;
    if (k > 0) score -= Math.min(pos - positions[k - 1] - 1, 10);
  }
  if (name === q) score += 400;
  else if (name.startsWith(q)) score += 200;
  else if (name.includes(q)) score += 100;
  else if (lower.includes(q)) score += 40;
  score -= path.length * 0.1;
  return { path, score, positions };
}

/** The best `limit` matches of `query` among `paths`; every path (unranked) for an empty query. */
export function rankFiles(paths: readonly string[], query: string, limit: number): FileMatch[] {
  if (query.trim() === "") {
    return paths.slice(0, limit).map((path) => ({ path, score: 0, positions: [] }));
  }
  const matches: FileMatch[] = [];
  for (const path of paths) {
    const m = fuzzyMatch(path, query);
    if (m) matches.push(m);
  }
  matches.sort((a, b) => b.score - a.score || a.path.length - b.path.length);
  return matches.length > limit ? matches.slice(0, limit) : matches;
}

/** Splits `text` into alternating plain and highlighted runs, given matched `positions`. */
export function highlightRuns(
  text: string,
  positions: readonly number[],
): { text: string; hit: boolean }[] {
  const runs: { text: string; hit: boolean }[] = [];
  const hits = new Set(positions);
  let current = "";
  let currentHit = false;
  for (let i = 0; i < text.length; i++) {
    const hit = hits.has(i);
    if (i > 0 && hit !== currentHit) {
      runs.push({ text: current, hit: currentHit });
      current = "";
    }
    current += text[i];
    currentHit = hit;
  }
  if (current !== "") runs.push({ text: current, hit: currentHit });
  return runs;
}
