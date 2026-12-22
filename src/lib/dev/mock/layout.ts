import type { GraphLine, GraphRow } from "#lib/api/graph.ts";

/**
 * Lane layout, ported from `compute_layout` in `src-tauri/src/git/graph.rs` so the mocked graph
 * is drawn exactly like the real one. Row ids are display indices; `parents[i]` holds the
 * display indices of the parents of row `i` (all greater than `i`).
 */
export interface Layout {
  rows: GraphRow[];
  maxColumns: number;
}

const LANE_COLORS = 8;

type Lane = { expect: number; color: number } | null;

function allocSlot(lanes: Lane[]): number {
  const free = lanes.findIndex((l) => l === null);
  if (free >= 0) return free;
  lanes.push(null);
  return lanes.length - 1;
}

function pickColor(lanes: Lane[], slot: number, state: { next: number }): number {
  const left = slot > 0 ? (lanes[slot - 1]?.color ?? null) : null;
  const right = lanes[slot + 1]?.color ?? null;
  let chosen = state.next % LANE_COLORS;
  for (let k = 0; k < LANE_COLORS; k++) {
    const candidate = (state.next + k) % LANE_COLORS;
    if (candidate !== left && candidate !== right) {
      chosen = candidate;
      break;
    }
  }
  state.next = (chosen + 1) % LANE_COLORS;
  return chosen;
}

export function computeLayout(parents: number[][]): Layout {
  const n = parents.length;
  const rows: GraphRow[] = [];
  let maxColumns = 0;
  const lanes: Lane[] = [];
  let origin: number[] = [];
  let isMerge: boolean[] = [];
  let mergeTargets: number[] = [];
  let prevCol = 0;
  const colors = { next: 0 };

  /** Closes the band below row `rowIndex`; `id` is the next row (`null` after the last row). */
  const closeBand = (rowIndex: number, found: number, id: number | null): void => {
    const target = (expected: number, slot: number): number =>
      id !== null && found >= 0 && expected === id ? found : slot;
    const lines: GraphLine[] = [];
    lanes.forEach((lane, j) => {
      if (lane)
        lines.push({
          from: origin[j],
          to: target(lane.expect, j),
          color: lane.color,
          isMerge: isMerge[j],
        });
    });
    for (const k of mergeTargets) {
      const lane = lanes[k];
      if (lane)
        lines.push({ from: prevCol, to: target(lane.expect, k), color: lane.color, isMerge: true });
    }
    rows[rowIndex].lines = lines;
  };

  for (let i = 0; i < n; i++) {
    const found = lanes.findIndex((l) => l !== null && l.expect === i);
    if (i > 0) closeBand(i - 1, found, i);

    let col = found;
    if (col < 0) {
      const slot = allocSlot(lanes);
      const color = pickColor(lanes, slot, colors);
      lanes[slot] = { expect: i, color };
      col = slot;
    }
    const color = lanes[col]?.color ?? 0;
    for (let k = col + 1; k < lanes.length; k++) {
      if (lanes[k]?.expect === i) lanes[k] = null;
    }

    const ps = parents[i];
    lanes[col] = ps.length > 0 ? { expect: ps[0], color } : null;
    mergeTargets = [];
    const newExtras: number[] = [];
    for (let k = 1; k < ps.length; k++) {
      const p = ps[k];
      if (ps.slice(0, k).includes(p)) continue;
      const slot = lanes.findIndex((l) => l !== null && l.expect === p);
      if (slot >= 0) mergeTargets.push(slot);
      else {
        const s = allocSlot(lanes);
        const c = pickColor(lanes, s, colors);
        lanes[s] = { expect: p, color: c };
        newExtras.push(s);
      }
    }
    maxColumns = Math.max(maxColumns, lanes.length);
    while (lanes.length > 0 && lanes[lanes.length - 1] === null) lanes.pop();
    origin = lanes.map((_, j) => j);
    isMerge = lanes.map(() => false);
    for (const slot of newExtras) {
      origin[slot] = col;
      isMerge[slot] = true;
    }
    prevCol = col;
    rows.push({ column: col, color, lines: [] });
  }
  if (n > 0) closeBand(n - 1, -1, null);
  return { rows, maxColumns };
}
