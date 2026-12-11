import { describe, expect, it } from "vitest";
import { changedSize } from "./measure";

describe("changedSize", () => {
  it("returns null when nothing changed", () => {
    expect(changedSize({ width: 10, height: 20 }, { width: 10, height: 20 })).toBeNull();
  });

  it("returns the new size when width or height differ", () => {
    expect(changedSize({ width: 10, height: 20 }, { width: 10, height: 30 })).toEqual({
      width: 10,
      height: 30,
    });
    expect(changedSize({ width: 10, height: 20 }, { width: 12, height: 20 })).toEqual({
      width: 12,
      height: 20,
    });
  });
});
