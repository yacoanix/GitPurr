import type { CommitRow } from "#lib/api/graph.ts";
import {
  LANE_WIDTH,
  MAX_GRAPH_COLUMNS,
  DOT_RADIUS,
  MERGE_RADIUS,
  NODE_RADIUS,
  PALETTE_SIZE,
  ROW_HEIGHT,
} from "./constants";

/** Colors resolved from the active theme's CSS variables. */
export interface Palette {
  lanes: string[];
  avatars: string[];
  bg: string;
  accent: string;
}

export interface Point {
  x: number;
  y: number;
}

/** Reads the theme colors once; call again when the theme changes. */
export function readPalette(el: Element): Palette {
  const style = getComputedStyle(el);
  const read = (name: string, fallback: string) => style.getPropertyValue(name).trim() || fallback;
  const series = (prefix: string) =>
    Array.from({ length: PALETTE_SIZE }, (_, i) => read(`--${prefix}-${i}`, "#888888"));
  return {
    lanes: series("lane"),
    avatars: series("avatar"),
    bg: read("--bg", "#000000"),
    accent: read("--accent", "#00d8ff"),
  };
}

/** Number of lane columns drawn for a graph with `maxColumns` columns. */
export function visibleColumns(maxColumns: number): number {
  return Math.max(1, Math.min(maxColumns, MAX_GRAPH_COLUMNS));
}

/** Width in px of the graph column. */
export function graphWidth(maxColumns: number): number {
  return visibleColumns(maxColumns) * LANE_WIDTH;
}

/** Minimum gap in px between the column edge and the first lane, so the selection ring fits. */
export const LANE_EDGE_PAD = 6;

/**
 * Horizontal shift of the lanes inside a graph column `width` px wide: the lanes are centered,
 * and when they do not fit they start `LANE_EDGE_PAD` px from the left edge.
 */
export function laneOffset(width: number, maxColumns: number): number {
  const free = width - graphWidth(maxColumns);
  return Math.max(LANE_EDGE_PAD, Math.floor(free / 2));
}

/** X of the center of a lane inside the graph column. */
export function columnX(column: number): number {
  return column * LANE_WIDTH + LANE_WIDTH / 2;
}

/** Y of the center of row `index` relative to the top of the list. */
export function rowCenterY(index: number, rowHeight: number = ROW_HEIGHT): number {
  return index * rowHeight + rowHeight / 2;
}

/**
 * Bezier control points of a segment that changes column: an S curve that stays
 * vertical at both ends. Returns `null` for straight segments.
 */
export function curveControls(
  x0: number,
  y0: number,
  x1: number,
  y1: number,
): [Point, Point] | null {
  if (x0 === x1) return null;
  const dy = y1 - y0;
  return [
    { x: x0, y: y0 + dy * 0.6 },
    { x: x1, y: y0 + dy * 0.4 },
  ];
}

/** Up to two uppercase initials of a name (first letters of the first two words). */
export function initials(name: string): string {
  const words = name
    .trim()
    .split(/[\s._-]+/)
    .filter(Boolean);
  if (words.length === 0) return "?";
  const letters = words.slice(0, 2).map((w) => Array.from(w)[0]);
  return letters.join("").toUpperCase();
}

/** FNV-1a hash of a string (unsigned 32 bit). */
export function hashString(value: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < value.length; i++) {
    h ^= value.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

/** Stable avatar color index for an author email. */
export function avatarIndex(email: string, size = PALETTE_SIZE): number {
  return hashString(email.trim().toLowerCase()) % size;
}

/** The synthetic WIP row drawn above the commit rows. */
export interface WipParams {
  selected: boolean;
  /** Row index of the HEAD commit the WIP node hangs from, if known. */
  headIndex: number | null;
}

export interface DrawParams {
  rowAt: (index: number) => CommitRow | undefined;
  total: number;
  scrollTop: number;
  /** Viewport size in CSS px. */
  width: number;
  height: number;
  dpr: number;
  palette: Palette;
  selectedIndex: number | null;
  /** Row height in px; defaults to `ROW_HEIGHT`. */
  rowHeight?: number;
  /** Draw author initials inside the nodes; plain colored dots otherwise (default true). */
  avatars?: boolean;
  /** Number of lane columns of the graph, used to center the lanes; defaults to 1. */
  columns?: number;
  /** When set, a WIP row is drawn at the top and commit rows shift down by one row. */
  wip?: WipParams | null;
}

/** Draws the visible part of the graph. Pure with respect to its inputs. */
export function drawGraph(ctx: CanvasRenderingContext2D, p: DrawParams): void {
  const { palette, scrollTop } = p;
  const off = p.wip ? 1 : 0;
  const rh = p.rowHeight ?? ROW_HEIGHT;
  const avatars = p.avatars ?? true;
  ctx.setTransform(p.dpr, 0, 0, p.dpr, 0, 0);
  ctx.clearRect(0, 0, p.width, p.height);
  if (p.total === 0 && !p.wip) return;

  // Visible commit rows (the WIP row occupies display row 0).
  const first = Math.max(0, Math.floor(scrollTop / rh) - off);
  const last = Math.min(p.total - 1, Math.ceil((scrollTop + p.height) / rh) - off);

  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, p.width, p.height);
  ctx.clip();
  // Center the lanes in the column, never closer to the edge than the selection ring needs.
  ctx.translate(laneOffset(p.width, p.columns ?? 1), 0);
  ctx.lineWidth = 2;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  // Lines: the band below row i comes from rows[i].lines; start one above for the band over `first`.
  for (let i = Math.max(0, first - 1); i <= last; i++) {
    const row = p.rowAt(i);
    if (!row) continue;
    const y0 = rowCenterY(i + off, rh) - scrollTop;
    const y1 = y0 + rh;
    for (const line of row.graph.lines) {
      const x0 = columnX(line.from);
      const x1 = columnX(line.to);
      ctx.strokeStyle = palette.lanes[line.color % palette.lanes.length];
      ctx.globalAlpha = line.isMerge ? 0.7 : 1;
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      const ctrl = curveControls(x0, y0, x1, y1);
      if (ctrl) ctx.bezierCurveTo(ctrl[0].x, ctrl[0].y, ctrl[1].x, ctrl[1].y, x1, y1);
      else ctx.lineTo(x1, y1);
      ctx.stroke();
    }
  }
  ctx.globalAlpha = 1;

  if (p.wip) drawWip(ctx, p, p.wip);

  for (let i = first; i <= last; i++) {
    const row = p.rowAt(i);
    if (!row) continue;
    drawNode(
      ctx,
      row,
      columnX(row.graph.column),
      rowCenterY(i + off, rh) - scrollTop,
      palette,
      avatars,
    );
  }

  // The selection ring goes last so no edge or neighbouring node paints over it.
  if (p.selectedIndex !== null && p.selectedIndex >= first && p.selectedIndex <= last) {
    const row = p.rowAt(p.selectedIndex);
    const radius = row ? haloRadius(row, avatars, rh) : null;
    if (row && radius !== null) {
      drawHalo(
        ctx,
        columnX(row.graph.column),
        rowCenterY(p.selectedIndex + off, rh) - scrollTop,
        radius,
        palette,
      );
    }
  }
  ctx.restore();
}

/** Dashed hollow node at the top, joined by a dashed line to the HEAD commit's lane. */
function drawWip(ctx: CanvasRenderingContext2D, p: DrawParams, wip: WipParams): void {
  const rh = p.rowHeight ?? ROW_HEIGHT;
  const head = wip.headIndex === null ? undefined : p.rowAt(wip.headIndex);
  const x = columnX(head?.graph.column ?? 0);
  const y = rowCenterY(0, rh) - p.scrollTop;
  ctx.save();
  ctx.strokeStyle = p.palette.accent;
  ctx.lineWidth = 2;
  ctx.setLineDash([3, 3]);
  if (wip.headIndex !== null) {
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.lineTo(x, rowCenterY(wip.headIndex + 1, rh) - p.scrollTop);
    ctx.stroke();
  }
  ctx.beginPath();
  ctx.arc(x, y, NODE_RADIUS - 2, 0, Math.PI * 2);
  ctx.fillStyle = p.palette.bg;
  ctx.fill();
  ctx.stroke();
  ctx.restore();
  if (wip.selected) drawHalo(ctx, x, y, haloRadiusFor(NODE_RADIUS - 2, rh), p.palette);
}

function drawNode(
  ctx: CanvasRenderingContext2D,
  row: CommitRow,
  x: number,
  y: number,
  palette: Palette,
  avatars: boolean,
): void {
  const lane = palette.lanes[row.graph.color % palette.lanes.length];
  ctx.lineWidth = 2;
  if (row.isStash) {
    const half = 7;
    ctx.beginPath();
    ctx.roundRect(x - half, y - half, half * 2, half * 2, 3);
    ctx.fillStyle = palette.bg;
    ctx.fill();
    ctx.setLineDash([3, 2]);
    ctx.strokeStyle = lane;
    ctx.stroke();
    ctx.setLineDash([]);
    return;
  }
  if (row.isMerge) {
    ctx.beginPath();
    ctx.arc(x, y, MERGE_RADIUS, 0, Math.PI * 2);
    ctx.fillStyle = palette.bg;
    ctx.fill();
    ctx.strokeStyle = lane;
    ctx.stroke();
    return;
  }
  const color = palette.avatars[avatarIndex(row.authorEmail, palette.avatars.length)];
  if (!avatars) {
    ctx.beginPath();
    ctx.arc(x, y, DOT_RADIUS, 0, Math.PI * 2);
    ctx.fillStyle = color;
    ctx.fill();
    ctx.strokeStyle = lane;
    ctx.stroke();
    return;
  }
  ctx.beginPath();
  ctx.arc(x, y, NODE_RADIUS - 1, 0, Math.PI * 2);
  ctx.fillStyle = color;
  ctx.fill();
  ctx.strokeStyle = lane;
  ctx.stroke();
  ctx.fillStyle = "#ffffff";
  ctx.font = "bold 9px Inter, system-ui, sans-serif";
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(initials(row.authorName), x, y + 0.5);
}

/** Gap in px between a node and its selection ring. */
const HALO_GAP = 3;
const HALO_WIDTH = 2;

/** Ring radius for a node of `nodeRadius`, kept inside the row so it is never clipped. */
export function haloRadiusFor(nodeRadius: number, rowHeight: number): number {
  return Math.min(nodeRadius + HALO_GAP, rowHeight / 2 - HALO_WIDTH / 2 - 0.5);
}

/** Selection ring radius of a commit node, or `null` when the node has no ring (stashes). */
export function haloRadius(row: CommitRow, avatars: boolean, rowHeight: number): number | null {
  if (row.isStash) return null;
  const node = row.isMerge ? MERGE_RADIUS : avatars ? NODE_RADIUS - 1 : DOT_RADIUS;
  return haloRadiusFor(node, rowHeight);
}

function drawHalo(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  radius: number,
  palette: Palette,
): void {
  ctx.save();
  // Background ring first so the gap stays clean over lines and the highlighted row.
  ctx.beginPath();
  ctx.arc(x, y, radius - HALO_WIDTH, 0, Math.PI * 2);
  ctx.lineWidth = HALO_GAP;
  ctx.strokeStyle = palette.bg;
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(x, y, radius, 0, Math.PI * 2);
  ctx.lineWidth = HALO_WIDTH;
  ctx.strokeStyle = palette.accent;
  ctx.stroke();
  ctx.restore();
}
