import { describe, expect, it } from "vitest";
import { clampDetailWidth, parsePrefs } from "./prefs.svelte";

describe("prefs", () => {
  it("clamps the detail width between 280 and half of the window", () => {
    expect(clampDetailWidth(100, 1400)).toBe(280);
    expect(clampDetailWidth(500, 1400)).toBe(500);
    expect(clampDetailWidth(2000, 1400)).toBe(700);
    expect(clampDetailWidth(2000, 400)).toBe(280);
  });

  it("parses valid values and ignores invalid ones", () => {
    expect(parsePrefs('{"detailWidth":420,"fileView":"tree","diffMode":"split"}')).toEqual({
      detailWidth: 420,
      fileView: "tree",
      diffMode: "split",
    });
    expect(parsePrefs('{"detailWidth":"x","fileView":"nope"}')).toEqual({
      detailWidth: 360,
      fileView: "list",
      diffMode: "unified",
    });
    expect(parsePrefs("not json").fileView).toBe("list");
    expect(parsePrefs(null).detailWidth).toBe(360);
  });
});
