import type { BlameHunk, BlameResult } from "#lib/api/history.ts";

/** One displayed line of the blame view. */
export interface BlameRow {
  /** 1-based line number. */
  no: number;
  text: string;
  hunk: BlameHunk;
  /** Position of the hunk in file order; odd and even hunks are shaded alternately. */
  hunkIndex: number;
  /** First line of its hunk: the only one showing the commit details. */
  first: boolean;
}

/** Expands blame hunks into one row per line of the file. */
export function buildBlameRows(blame: BlameResult): BlameRow[] {
  const rows: BlameRow[] = [];
  blame.hunks.forEach((hunk, hunkIndex) => {
    for (let k = 0; k < hunk.lineCount; k++) {
      const no = hunk.startLine + k;
      rows.push({ no, text: blame.lines[no - 1] ?? "", hunk, hunkIndex, first: k === 0 });
    }
  });
  return rows;
}
