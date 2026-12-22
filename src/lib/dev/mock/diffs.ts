import type { DiffLine, FileChange, FileDiff, FileStatus, Hunk } from "#lib/api/diff.ts";
import { mulberry32, pick } from "./prng";

const NAMES = [
  "layout",
  "select",
  "reveal",
  "refresh",
  "format",
  "resolve",
  "collect",
  "measure",
  "toggle",
  "restore",
];
const STATEMENTS = [
  "const rows = await loadRows(path, offset, limit);",
  "if (!rows.length) return null;",
  "state.version += 1;",
  "const index = lookup.get(sha) ?? -1;",
  "for (const row of rows) cache.set(row.sha, row);",
  "return rows.map((row) => ({ ...row, selected: row.sha === current }));",
  "const width = Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, requested));",
  "emit('changed', { path, kind: 'index' });",
  "await settle(pending);",
  "log.debug('refresh', { path, count: rows.length });",
  "const label = formatRelative(time, now, locale);",
  "if (index < 0 || index >= total) return;",
];

/** Text of a deterministic source file for `path`. */
export function sourceFor(path: string, version = 0): string[] {
  const rand = mulberry32(hash(path));
  const ext = path.split(".").pop() ?? "";
  let lines: string[];
  if (ext === "md") {
    lines = [`# ${path.split("/").pop()}`, ""];
    for (let i = 0; i < 9; i++) {
      lines.push(`## Section ${i + 1}`, "");
      lines.push(
        "GitPurr shows the history of a repository as a lane graph that can be explored with the mouse.",
        "Every commit keeps its place while the list is refreshed in the background.",
        "",
      );
      lines.push(`- point ${i + 1}.1`, `- point ${i + 1}.2`, "");
    }
  } else if (ext === "json") {
    lines = ["{", `  "name": "${path.split("/").pop()}",`, '  "version": "0.16.0",'];
    for (let i = 0; i < 24; i++) lines.push(`  "option${i}": ${i % 2 === 0 ? "true" : i * 3},`);
    lines.push('  "end": null', "}");
  } else if (ext === "rs") {
    lines = ["use std::collections::HashMap;", "", "use crate::error::AppResult;", ""];
    for (let i = 0; i < 7; i++) {
      lines.push(`/// Computes the ${NAMES[i]} step.`);
      lines.push(`pub fn ${NAMES[i]}(path: &str, limit: usize) -> AppResult<Vec<String>> {`);
      lines.push("    let mut out = Vec::with_capacity(limit);");
      for (let j = 0; j < 4 + (i % 3); j++) lines.push(`    out.push(format!("{path}:{}", ${j}));`);
      lines.push("    Ok(out)", "}", "");
    }
  } else if (ext === "css") {
    lines = [];
    for (let i = 0; i < 12; i++) {
      lines.push(`.block-${i} {`, "  display: flex;", `  gap: ${4 + i}px;`);
      lines.push("  color: var(--text);", "}", "");
    }
  } else {
    lines = [
      'import { invoke } from "@tauri-apps/api/core";',
      'import { errorMessage } from "#lib/api/repo.ts";',
      "",
      "const MIN_WIDTH = 80;",
      "const MAX_WIDTH = 640;",
      "",
    ];
    for (let i = 0; i < 8; i++) {
      lines.push(`/** Returns the ${NAMES[i]} of the current repository. */`);
      lines.push(`export async function ${NAMES[i]}(path: string, limit = 200) {`);
      for (let j = 0; j < 3 + (i % 4); j++) lines.push(`  ${pick(rand, STATEMENTS)}`);
      lines.push("}", "");
    }
  }
  return version === 0
    ? lines
    : mutate(lines, hash(`${path}#${version}`), 3 + (version % 3), poolFor(ext));
}

function hash(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  return h >>> 0;
}

/** Applies `edits` spaced-out modifications (replace, insert, delete) to `lines`. */
export function mutate(
  lines: string[],
  seed: number,
  edits: number,
  pool: readonly string[] = STATEMENTS.map((s) => `  ${s}`),
): string[] {
  const rand = mulberry32(seed);
  const out = lines.slice();
  const span = Math.max(8, Math.floor(out.length / edits));
  // Work from the bottom so earlier indices stay valid.
  for (let e = edits - 1; e >= 0; e--) {
    const at = Math.min(out.length - 1, e * span + 2 + Math.floor(rand() * (span - 4)));
    const kind = rand();
    if (kind < 0.4) {
      out[at] = `${out[at].replace(/\d+|\w+;?$/, (m) => `${m}${m.length ? "" : "x"}`)} // updated`;
    } else if (kind < 0.75) {
      const added = Array.from({ length: 1 + Math.floor(rand() * 4) }, () => pick(rand, pool));
      out.splice(at, 0, ...added);
    } else {
      out.splice(at, 1 + Math.floor(rand() * 3));
    }
  }
  return out;
}

type Op = { kind: "eq" | "add" | "del"; oldNo: number; newNo: number; text: string };

function lcsOps(a: string[], b: string[]): Op[] {
  const n = a.length;
  const m = b.length;
  const table = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      table[i][j] =
        a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
  const ops: Op[] = [];
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] === b[j])
      ops.push({ kind: "eq", oldNo: ++i, newNo: ++j, text: a[i - 1] });
    else if (j < m && (i === n || table[i][j + 1] >= table[i + 1][j]))
      ops.push({ kind: "add", oldNo: i, newNo: ++j, text: b[j - 1] });
    else ops.push({ kind: "del", oldNo: ++i, newNo: j, text: a[i - 1] });
  }
  return ops;
}

/** Unified diff hunks between two texts with `context` lines around every change. */
export function diffHunks(a: string[], b: string[], context = 3): Hunk[] {
  const ops = lcsOps(a, b);
  const changed = ops.map((o) => o.kind !== "eq");
  const hunks: Hunk[] = [];
  let i = 0;
  while (i < ops.length) {
    if (!changed[i]) {
      i++;
      continue;
    }
    const start = Math.max(0, i - context);
    let end = i;
    let k = i;
    while (k < ops.length) {
      if (changed[k]) end = k;
      else if (k - end > context * 2) break;
      k++;
    }
    end = Math.min(ops.length - 1, end + context);
    const slice = ops.slice(start, end + 1);
    const lines: DiffLine[] = slice.map((o) => ({
      kind: o.kind === "eq" ? "context" : o.kind,
      oldNo: o.kind === "add" ? null : o.oldNo,
      newNo: o.kind === "del" ? null : o.newNo,
      content: o.text,
    }));
    const oldLines = slice.filter((o) => o.kind !== "add").length;
    const newLines = slice.filter((o) => o.kind !== "del").length;
    const first = slice[0];
    const oldStart =
      oldLines === 0 ? first.oldNo : (slice.find((o) => o.kind !== "add")?.oldNo ?? 1);
    const newStart =
      newLines === 0 ? first.newNo : (slice.find((o) => o.kind !== "del")?.newNo ?? 1);
    hunks.push({
      header: `@@ -${oldStart},${oldLines} +${newStart},${newLines} @@`,
      oldStart,
      oldLines,
      newStart,
      newLines,
      lines,
    });
    i = end + 1;
  }
  return hunks;
}

export function countLines(hunks: Hunk[]): { additions: number; deletions: number } {
  let additions = 0;
  let deletions = 0;
  for (const h of hunks)
    for (const l of h.lines) {
      if (l.kind === "add") additions++;
      else if (l.kind === "del") deletions++;
    }
  return { additions, deletions };
}

export function makeDiff(
  path: string,
  oldPath: string | null,
  status: FileStatus,
  before: string[],
  after: string[],
  context = 3,
): FileDiff {
  return {
    path,
    oldPath,
    status,
    isBinary: false,
    hunks: diffHunks(before, after, context),
    truncated: false,
  };
}

const POOLS: Record<string, readonly string[]> = {
  md: [
    "Every change is shown next to the commit that introduced it.",
    "The graph keeps the selection while the repository refreshes.",
    "- extra point about staging",
    "Use the file history to follow a file across renames.",
  ],
  json: ['  "extra": true,', '  "retries": 3,', '  "timeout": 4500,', '  "mode": "strict",'],
  css: ["  padding: 6px 10px;", "  border-radius: 6px;", "  opacity: 0.85;", "  gap: 12px;"],
  rs: [
    "    let width = width.clamp(MIN_WIDTH, MAX_WIDTH);",
    '    out.push(format!("{path}"));',
    "    if out.is_empty() { return Ok(out); }",
  ],
};

function poolFor(ext: string): readonly string[] | undefined {
  return POOLS[ext];
}

export function changeOf(diff: FileDiff): FileChange {
  const { additions, deletions } = countLines(diff.hunks);
  return {
    path: diff.path,
    oldPath: diff.oldPath,
    status: diff.status,
    additions,
    deletions,
    isBinary: false,
  };
}
