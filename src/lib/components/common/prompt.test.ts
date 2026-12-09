import { describe, expect, it } from "vitest";
import { setToggle, type PromptToggle } from "./prompt";

const toggles: PromptToggle[] = [
  { id: "untracked", label: "u", excludes: ["staged"] },
  { id: "keep", label: "k", excludes: ["staged"] },
  { id: "staged", label: "s", excludes: ["untracked", "keep"] },
];

describe("setToggle", () => {
  it("checks a toggle without touching unrelated ones", () => {
    expect(
      setToggle(toggles, { untracked: false, keep: true, staged: false }, "untracked", true),
    ).toEqual({ untracked: true, keep: true, staged: false });
  });

  it("unchecks the exclusive toggles", () => {
    expect(
      setToggle(toggles, { untracked: true, keep: true, staged: false }, "staged", true),
    ).toEqual({ untracked: false, keep: false, staged: true });
    expect(
      setToggle(toggles, { untracked: false, keep: false, staged: true }, "keep", true),
    ).toEqual({ untracked: false, keep: true, staged: false });
  });

  it("unchecking never changes the others", () => {
    expect(
      setToggle(toggles, { untracked: true, keep: true, staged: false }, "keep", false),
    ).toEqual({ untracked: true, keep: false, staged: false });
  });
});
