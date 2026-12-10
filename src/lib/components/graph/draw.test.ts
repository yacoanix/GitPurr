import { describe, expect, it } from "vitest";
import { LANE_WIDTH, MAX_GRAPH_COLUMNS, ROW_HEIGHT } from "./constants";
import {
  avatarIndex,
  columnX,
  curveControls,
  graphWidth,
  haloRadiusFor,
  hashString,
  initials,
  LANE_EDGE_PAD,
  laneOffset,
  rowCenterY,
  visibleColumns,
} from "./draw";

describe("geometry", () => {
  it("maps columns to the lane center", () => {
    expect(columnX(0)).toBe(LANE_WIDTH / 2);
    expect(columnX(2)).toBe(2 * LANE_WIDTH + LANE_WIDTH / 2);
  });

  it("centers the lanes in the column and keeps an edge gap", () => {
    expect(laneOffset(100, 1)).toBe(Math.floor((100 - LANE_WIDTH) / 2));
    expect(laneOffset(100, 3)).toBe(Math.floor((100 - 3 * LANE_WIDTH) / 2));
    expect(laneOffset(3 * LANE_WIDTH, 3)).toBe(LANE_EDGE_PAD);
    expect(laneOffset(50, MAX_GRAPH_COLUMNS + 5)).toBe(LANE_EDGE_PAD);
  });

  it("computes row centers", () => {
    expect(rowCenterY(0)).toBe(ROW_HEIGHT / 2);
    expect(rowCenterY(3)).toBe(3 * ROW_HEIGHT + ROW_HEIGHT / 2);
  });

  it("caps the graph width", () => {
    expect(visibleColumns(0)).toBe(1);
    expect(graphWidth(3)).toBe(3 * LANE_WIDTH);
    expect(graphWidth(500)).toBe(MAX_GRAPH_COLUMNS * LANE_WIDTH);
  });

  it("returns no curve for vertical segments", () => {
    expect(curveControls(9, 0, 9, 28)).toBeNull();
  });

  it("builds S curves that leave and enter vertically", () => {
    const [c1, c2] = curveControls(9, 10, 27, 38)!;
    expect(c1.x).toBe(9);
    expect(c2.x).toBe(27);
    expect(c1.y).toBeGreaterThan(10);
    expect(c2.y).toBeLessThan(38);
  });
});

describe("initials", () => {
  it("takes up to two initials", () => {
    expect(initials("Ada Lovelace")).toBe("AL");
    expect(initials("grace brewster murray hopper")).toBe("GB");
    expect(initials("linus")).toBe("L");
    expect(initials("  ")).toBe("?");
    expect(initials("")).toBe("?");
  });
});

describe("avatar color", () => {
  it("is stable, case-insensitive and in range", () => {
    expect(hashString("a@x.com")).toBe(hashString("a@x.com"));
    expect(avatarIndex("A@X.com")).toBe(avatarIndex(" a@x.com "));
    for (const e of ["a", "b@c", "zz@zz.zz", ""]) {
      const i = avatarIndex(e);
      expect(i).toBeGreaterThanOrEqual(0);
      expect(i).toBeLessThan(8);
    }
  });

  it("spreads different emails over several colors", () => {
    const set = new Set(Array.from({ length: 50 }, (_, i) => avatarIndex(`user${i}@x.com`)));
    expect(set.size).toBeGreaterThan(3);
  });
});

describe("selection ring", () => {
  it("leaves a gap around the node when the row is tall enough", () => {
    expect(haloRadiusFor(9, 34)).toBe(12);
  });

  it("stays inside the row on compact heights", () => {
    for (const rh of [24, 28, 34]) {
      expect(haloRadiusFor(9, rh) + 1).toBeLessThanOrEqual(rh / 2);
    }
  });
});
