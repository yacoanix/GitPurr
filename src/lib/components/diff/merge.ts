import { markerOf } from "./conflict";

export type Eol = "\n" | "\r\n";
export type MergeSide = "ours" | "theirs";

/** One conflict region of a file with conflict markers (merge and diff3 styles). */
export interface ConflictRegion {
  /** Position among the conflicts of the file, from 0. */
  index: number;
  ours: string[];
  /** Common ancestor lines (diff3 / zdiff3 style markers only). */
  base: string[] | null;
  theirs: string[];
  /** The marker lines as written, so an unresolved region can be emitted unchanged. */
  startMarker: string;
  baseMarker: string | null;
  separator: string;
  endMarker: string;
}

export type MergeSegment =
  { kind: "text"; lines: string[] } | { kind: "conflict"; region: ConflictRegion };

export interface ParsedMerge {
  segments: MergeSegment[];
  conflicts: ConflictRegion[];
  eol: Eol;
  /** The file ended with a line break. */
  finalNewline: boolean;
}

/** One chosen line: which side and its index inside that side's lines. */
export interface Pick {
  side: MergeSide;
  index: number;
}

/** Chosen lines of a conflict in output order; `null` while it is unresolved. */
export type Resolution = Pick[] | null;

/** Line break used by `text`: CRLF when the first line break is one. */
export function detectEol(text: string): Eol {
  const i = text.indexOf("\n");
  return i > 0 && text[i - 1] === "\r" ? "\r\n" : "\n";
}

function splitLines(text: string): { lines: string[]; finalNewline: boolean } {
  if (text === "") return { lines: [], finalNewline: false };
  const lines = text.split("\n").map((l) => (l.endsWith("\r") ? l.slice(0, -1) : l));
  const finalNewline = lines[lines.length - 1] === "";
  if (finalNewline) lines.pop();
  return { lines, finalNewline };
}

function joinLines(lines: string[], eol: string, finalNewline: boolean): string {
  if (lines.length === 0) return "";
  return lines.join(eol) + (finalNewline ? eol : "");
}

/** Reads one region starting at the `<<<<<<<` line `start`; `null` when it is malformed. */
function readRegion(
  lines: string[],
  start: number,
  index: number,
): { region: ConflictRegion; next: number } | null {
  const ours: string[] = [];
  const base: string[] = [];
  const theirs: string[] = [];
  let baseMarker: string | null = null;
  let separator: string | null = null;
  let i = start + 1;
  for (; i < lines.length; i++) {
    const line = lines[i];
    const kind = markerOf(line);
    if (kind === "ours") return null;
    if (separator === null) {
      if (kind === "base" && baseMarker === null) baseMarker = line;
      else if (kind === "separator") separator = line;
      else if (kind === "theirs") return null;
      else (baseMarker === null ? ours : base).push(line);
    } else if (kind === "theirs") {
      return {
        region: {
          index,
          ours,
          base: baseMarker === null ? null : base,
          theirs,
          startMarker: lines[start],
          baseMarker,
          separator,
          endMarker: line,
        },
        next: i + 1,
      };
    } else if (kind === null || kind === "base" || kind === "separator") {
      theirs.push(line);
    }
  }
  return null;
}

/** Splits a file with conflict markers into plain text and conflict regions. */
export function parseConflicts(text: string): ParsedMerge {
  const { lines, finalNewline } = splitLines(text);
  const segments: MergeSegment[] = [];
  const conflicts: ConflictRegion[] = [];
  let run: string[] = [];
  const flush = (): void => {
    if (run.length > 0) segments.push({ kind: "text", lines: run });
    run = [];
  };
  let i = 0;
  while (i < lines.length) {
    const read = markerOf(lines[i]) === "ours" ? readRegion(lines, i, conflicts.length) : null;
    if (read) {
      flush();
      conflicts.push(read.region);
      segments.push({ kind: "conflict", region: read.region });
      i = read.next;
    } else {
      run.push(lines[i]);
      i++;
    }
  }
  flush();
  return { segments, conflicts, eol: detectEol(text), finalNewline };
}

function sideLines(region: ConflictRegion, side: MergeSide): string[] {
  return side === "ours" ? region.ours : region.theirs;
}

function pickIndex(picks: Pick[], pick: Pick): number {
  return picks.findIndex((p) => p.side === pick.side && p.index === pick.index);
}

/** Toggles one line; a resolution that ends up with no pick goes back to unresolved. */
export function togglePick(current: Resolution, pick: Pick): Resolution {
  const picks = current ?? [];
  const at = pickIndex(picks, pick);
  if (at < 0) return [...picks, pick];
  const next = picks.filter((_, i) => i !== at);
  return next.length > 0 ? next : null;
}

/** How much of one side of a region is taken. */
export function sideState(
  region: ConflictRegion,
  current: Resolution,
  side: MergeSide,
): "none" | "some" | "all" {
  const lines = sideLines(region, side);
  const taken = (current ?? []).filter((p) => p.side === side).length;
  if (lines.length === 0) return current !== null && current.length === 0 ? "all" : "none";
  if (taken === 0) return "none";
  return taken >= lines.length ? "all" : "some";
}

/**
 * Toggles a whole side. Taking it appends its missing lines (so the click order decides
 * the order of "both"); an empty side toggles an explicit empty resolution.
 */
export function toggleSide(
  region: ConflictRegion,
  current: Resolution,
  side: MergeSide,
): Resolution {
  const lines = sideLines(region, side);
  if (lines.length === 0) return current === null ? [] : current.length === 0 ? null : current;
  const picks = current ?? [];
  if (sideState(region, current, side) === "all") {
    const next = picks.filter((p) => p.side !== side);
    return next.length > 0 ? next : null;
  }
  const next = [...picks];
  lines.forEach((_, index) => {
    if (pickIndex(next, { side, index }) < 0) next.push({ side, index });
  });
  return next;
}

/** Resolution that takes every line of `side`. */
export function takeSide(region: ConflictRegion, side: MergeSide): Resolution {
  return sideLines(region, side).map((_, index) => ({ side, index }));
}

/** The lines a resolution produces. */
export function resolvedLines(region: ConflictRegion, picks: Pick[]): string[] {
  return picks.map((p) => sideLines(region, p.side)[p.index]).filter((l) => l !== undefined);
}

/** Lines of an unresolved region exactly as they were in the file. */
function markerLines(region: ConflictRegion): string[] {
  return [
    region.startMarker,
    ...region.ours,
    ...(region.baseMarker !== null ? [region.baseMarker, ...(region.base ?? [])] : []),
    region.separator,
    ...region.theirs,
    region.endMarker,
  ];
}

/**
 * Builds the output: plain text as is, resolved regions from their picks and unresolved
 * regions with their markers. `eol` defaults to the file's own line break.
 */
export function buildOutput(
  parsed: ParsedMerge,
  resolutions: Resolution[],
  eol: string = parsed.eol,
): string {
  const out: string[] = [];
  for (const seg of parsed.segments) {
    if (seg.kind === "text") {
      for (const line of seg.lines) out.push(line);
      continue;
    }
    const resolution = resolutions[seg.region.index] ?? null;
    const lines =
      resolution === null ? markerLines(seg.region) : resolvedLines(seg.region, resolution);
    for (const line of lines) out.push(line);
  }
  return joinLines(out, eol, parsed.finalNewline);
}

/** Resolutions taking `side` in every conflict. */
export function takeAll(parsed: ParsedMerge, side: MergeSide): Resolution[] {
  return parsed.conflicts.map((region) => takeSide(region, side));
}

/** Number of conflict regions still present in `text`. */
export function countConflicts(text: string): number {
  return parseConflicts(text).conflicts.length;
}

/** Converts editor text (LF) back to the file's line break. */
export function toFileText(text: string, eol: Eol): string {
  const lf = text.replace(/\r\n/g, "\n");
  return eol === "\n" ? lf : lf.replace(/\n/g, eol);
}

/** One block of the ours / theirs panes: shown context or a conflict. */
export type PaneBlock =
  | { kind: "context"; lines: string[] }
  | { kind: "gap"; hidden: number }
  | { kind: "conflict"; region: ConflictRegion };

/**
 * Blocks for the ours / theirs panes: conflicts plus `context` unchanged lines around
 * each, with long unchanged runs folded into a gap.
 */
export function paneBlocks(parsed: ParsedMerge, context = 3): PaneBlock[] {
  const blocks: PaneBlock[] = [];
  parsed.segments.forEach((seg, at) => {
    if (seg.kind === "conflict") {
      blocks.push({ kind: "conflict", region: seg.region });
      return;
    }
    const total = seg.lines.length;
    const first = at === 0;
    const last = at === parsed.segments.length - 1;
    const head = first ? 0 : context;
    const tail = last ? 0 : context;
    if (total <= head + tail + 1) {
      blocks.push({ kind: "context", lines: seg.lines });
    } else {
      if (head > 0) {
        blocks.push({ kind: "context", lines: seg.lines.slice(0, head) });
      }
      blocks.push({ kind: "gap", hidden: total - head - tail });
      if (tail > 0) {
        blocks.push({
          kind: "context",
          lines: seg.lines.slice(total - tail),
        });
      }
    }
  });
  return blocks;
}
