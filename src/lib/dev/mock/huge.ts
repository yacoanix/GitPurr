import type { CommitRow, GraphRow } from "#lib/api/graph.ts";
import { computeLayout } from "./layout";
import { fakeSha, mulberry32 } from "./prng";
import { AUTHORS } from "./repo";

export const HUGE_TOTAL = 300_000;
const SEED = 7;
/** Rows per repeating block of history. */
const BLOCK = 40;

/** Parent offsets (relative to the row) of each row of one block: two merged side branches. */
function blockParents(): number[][] {
  const rel: number[][] = Array.from({ length: BLOCK }, () => [1]);
  rel[4] = [1, 4]; // merge of the first side branch (rows 8..11)
  rel[7] = [5]; // main lane skips over the side branch
  rel[11] = [1]; // fork point is row 12
  rel[20] = [1, 2]; // merge of the second side branch (rows 22..24)
  rel[21] = [4];
  rel[24] = [1];
  return rel;
}

/** Steady-state layout of one block, taken from the middle of a longer run. */
const PATTERN: GraphRow[] = (() => {
  const rel = blockParents();
  const blocks = 4;
  const parents = Array.from({ length: BLOCK * blocks }, (_, i) =>
    i === BLOCK * blocks - 1 ? [] : rel[i % BLOCK].map((d) => Math.min(i + d, BLOCK * blocks - 1)),
  );
  const layout = computeLayout(parents);
  return layout.rows.slice(BLOCK, BLOCK * 2);
})();

/** The index is embedded in the sha so the row of a sha can be found without a lookup table. */
export function hugeSha(index: number): string {
  return index.toString(16).padStart(8, "0") + fakeSha(SEED, index).slice(8);
}

export function hugeIndex(sha: string): number | null {
  const n = Number.parseInt(sha.slice(0, 8), 16);
  return Number.isFinite(n) && n >= 0 && n < HUGE_TOTAL && hugeSha(n).startsWith(sha) ? n : null;
}

const WORDS = [
  "graph",
  "scroll",
  "diff",
  "branch",
  "stash",
  "tag",
  "remote",
  "theme",
  "index",
  "cache",
  "layout",
  "tab",
];
const VERBS = ["fix", "add", "refactor", "tune", "split", "rename", "document", "test"];

export function hugeRow(index: number): CommitRow {
  const rand = mulberry32(index + 1);
  const k = index % BLOCK;
  const rel = blockParents()[k];
  const author = AUTHORS[Math.floor(rand() * AUTHORS.length)];
  const sha = hugeSha(index);
  const parents = index === HUGE_TOTAL - 1 ? [] : rel.map((d) => hugeSha(index + d));
  const w = (): string => WORDS[Math.floor(rand() * WORDS.length)];
  const refs: CommitRow["refs"] = [];
  if (index === 0) {
    refs.push({ name: "main", kind: "local", isCurrent: true });
    refs.push({ name: "origin/main", kind: "remote", isCurrent: false });
  }
  if (index > 0 && index % 5000 === 0)
    refs.push({ name: `v${Math.floor(index / 5000)}.0.0`, kind: "tag", isCurrent: false });
  return {
    sha,
    shortSha: sha.slice(0, 7),
    summary: `${VERBS[Math.floor(rand() * VERBS.length)]}(${w()}): ${w()} ${w()} handling #${index}`,
    authorName: author.name,
    authorEmail: author.email,
    authorTime: Math.floor(Date.now() / 1000) - index * 1800,
    committerTime: Math.floor(Date.now() / 1000) - index * 1800,
    parents,
    isMerge: parents.length > 1,
    isStash: false,
    refs,
    graph: PATTERN[k],
  };
}
