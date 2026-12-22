import type { DiffLine, Hunk } from "#lib/api/diff.ts";

export type UnifiedRow = { kind: "hunk"; header: string } | { kind: "line"; line: DiffLine };

export type SplitRow =
  | { kind: "hunk"; header: string }
  | { kind: "meta"; line: DiffLine }
  | { kind: "pair"; left: DiffLine | null; right: DiffLine | null };

/** Flattens hunks into display rows: a separator per hunk followed by its lines. */
export function unifiedRows(hunks: Hunk[]): UnifiedRow[] {
  const rows: UnifiedRow[] = [];
  for (const hunk of hunks) {
    rows.push({ kind: "hunk", header: hunk.header });
    for (const line of hunk.lines) rows.push({ kind: "line", line });
  }
  return rows;
}

/**
 * Aligns the lines of one hunk for the side by side view: context lines appear on
 * both sides, a run of deletions is paired index by index with the following run
 * of additions, and leftovers get an empty cell on the other side.
 */
export function pairLines(lines: DiffLine[]): SplitRow[] {
  const rows: SplitRow[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line.kind === "context") {
      rows.push({ kind: "pair", left: line, right: line });
      i++;
    } else if (line.kind === "meta") {
      rows.push({ kind: "meta", line });
      i++;
    } else {
      const dels: DiffLine[] = [];
      const adds: DiffLine[] = [];
      while (i < lines.length && lines[i].kind === "del") dels.push(lines[i++]);
      while (i < lines.length && lines[i].kind === "add") adds.push(lines[i++]);
      const n = Math.max(dels.length, adds.length);
      for (let k = 0; k < n; k++) {
        rows.push({ kind: "pair", left: dels[k] ?? null, right: adds[k] ?? null });
      }
    }
  }
  return rows;
}

/** Which version of the file the file view shows; `both` keeps removed lines inline. */
export type FileSide = "after" | "before" | "both";

/**
 * Lines of the file view: the hunks of a full-context diff flattened without separators.
 * `after` hides removed lines, `before` hides added ones.
 */
export function fileRows(hunks: Hunk[], side: FileSide): DiffLine[] {
  const rows: DiffLine[] = [];
  for (const hunk of hunks) {
    for (const line of hunk.lines) {
      if (line.kind === "meta") continue;
      if (side === "after" && line.kind === "del") continue;
      if (side === "before" && line.kind === "add") continue;
      rows.push(line);
    }
  }
  return rows;
}

export function splitRows(hunks: Hunk[]): SplitRow[] {
  const rows: SplitRow[] = [];
  for (const hunk of hunks) {
    rows.push({ kind: "hunk", header: hunk.header });
    // Loop instead of spreading: a hunk can hold tens of thousands of rows.
    for (const row of pairLines(hunk.lines)) rows.push(row);
  }
  return rows;
}
