import { describe, expect, it } from "vitest";
import { rangeLabel, shortSha } from "./submodule";

describe("submodule labels", () => {
  it("shortens ids and marks absent sides", () => {
    expect(shortSha("0123456789abcdef")).toBe("0123456");
    expect(shortSha(null)).toBe("∅");
  });

  it("formats the commit range", () => {
    expect(rangeLabel({ oldSha: "aaaaaaaa1", newSha: "bbbbbbbb2" })).toBe("aaaaaaa..bbbbbbb");
    expect(rangeLabel({ oldSha: null, newSha: "bbbbbbbb2" })).toBe("∅..bbbbbbb");
  });
});
