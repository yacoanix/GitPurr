import { highlightLine, MAX_HIGHLIGHT_LINES } from "./highlight";

/** Lines rendered per pane; the rest is cut to keep the view responsive. */
export const MAX_CONFLICT_LINES = 5000;

export type MarkerKind = "ours" | "base" | "separator" | "theirs";

export interface ConflictLine {
  no: number;
  /** Highlighted HTML (already escaped). */
  html: string;
  /** Set on conflict marker lines (`<<<<<<<`, `=======`, `>>>>>>>`). */
  marker: MarkerKind | null;
}

/** Kind of conflict marker a line is, or `null` for regular text. */
export function markerOf(line: string): MarkerKind | null {
  if (/^<{7}( |$)/.test(line)) return "ours";
  if (/^\|{7}( |$)/.test(line)) return "base";
  if (/^={7}$/.test(line)) return "separator";
  if (/^>{7}( |$)/.test(line)) return "theirs";
  return null;
}

/** Splits `text` into numbered, highlighted lines. Returns the lines and the number cut off. */
export function conflictLines(
  text: string,
  language: string | null,
  limit = MAX_CONFLICT_LINES,
): { lines: ConflictLine[]; hidden: number } {
  const all = text.length === 0 ? [] : text.replace(/\r?\n$/, "").split(/\r?\n/);
  const shown = all.slice(0, limit);
  const highlight = all.length <= MAX_HIGHLIGHT_LINES ? language : null;
  return {
    lines: shown.map((content, i) => {
      const marker = markerOf(content);
      return {
        no: i + 1,
        html: highlightLine(content, marker ? null : highlight),
        marker,
      };
    }),
    hidden: all.length - shown.length,
  };
}
