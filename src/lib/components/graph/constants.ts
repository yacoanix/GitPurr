/** Default height of one commit row in px; the live value is `rowMetrics.height`. */
export const ROW_HEIGHT = 28;
/** Horizontal distance between two graph columns in px. */
export const LANE_WIDTH = 18;
/** Maximum number of lanes drawn; wider graphs are clipped. */
export const MAX_GRAPH_COLUMNS = 14;
/** Extra rows rendered above and below the viewport. */
export const OVERSCAN = 10;
/** Radius of the avatar node. */
export const NODE_RADIUS = 10;
/** Radius of the merge commit dot. */
export const MERGE_RADIUS = 5;
/** Number of lane / avatar colors defined by the themes. */
export const PALETTE_SIZE = 8;

/** Selectable row heights in px. */
export const ROW_HEIGHT_OPTIONS = { compact: 24, normal: 28, comfortable: 34 } as const;
export type RowHeight = (typeof ROW_HEIGHT_OPTIONS)[keyof typeof ROW_HEIGHT_OPTIONS];

/** Maps any value to a supported row height (default 28). */
export function normalizeRowHeight(value: unknown): RowHeight {
  const options = Object.values(ROW_HEIGHT_OPTIONS) as number[];
  return (options.includes(value as number) ? value : ROW_HEIGHT) as RowHeight;
}

/** Radius of a commit dot when avatars are turned off. */
export const DOT_RADIUS = 5;
