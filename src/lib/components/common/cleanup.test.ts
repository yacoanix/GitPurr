import { describe, expect, it } from "vitest";
import type { CleanupCandidate, CleanupStatus } from "#lib/api/ops.ts";
import {
  defaultSelection,
  deletionRequest,
  recoveryText,
  selectAllState,
  splitResults,
  toggleAll,
  toggleOne,
  unmergedSelected,
} from "./cleanup";

const branch = (name: string, status: CleanupStatus): CleanupCandidate => ({
  name,
  sha: `sha-${name}`,
  lastCommitTime: 0,
  summary: "",
  status,
  unmerged: status === "merged" ? 0 : 2,
});

const list = [branch("a", "merged"), branch("b", "gone"), branch("c", "merged")];

describe("cleanup selection", () => {
  it("preselects merged branches only", () => {
    expect([...defaultSelection(list)]).toEqual(["a", "c"]);
  });

  it("reports and toggles the select-all state", () => {
    const initial = defaultSelection(list);
    expect(selectAllState(list, initial)).toBe("some");
    const all = toggleAll(list, initial);
    expect(selectAllState(list, all)).toBe("all");
    expect(selectAllState(list, toggleAll(list, all))).toBe("none");
  });

  it("toggles one branch without mutating the previous selection", () => {
    const initial = new Set(["a"]);
    expect([...toggleOne(initial, "b")]).toEqual(["a", "b"]);
    expect([...toggleOne(initial, "a")]).toEqual([]);
    expect([...initial]).toEqual(["a"]);
  });

  it("forces only the unmerged branches the user ticked", () => {
    const selected = new Set(["a", "b"]);
    expect(deletionRequest(list, selected)).toEqual([
      { name: "a", sha: "sha-a", force: false },
      { name: "b", sha: "sha-b", force: true },
    ]);
    expect(unmergedSelected(list, selected).map((c) => c.name)).toEqual(["b"]);
    expect(unmergedSelected(list, new Set(["a"]))).toEqual([]);
  });

  it("splits results and lists what can be recovered", () => {
    const { deleted, failed } = splitResults([
      { name: "a", sha: "111", failure: null },
      { name: "b", sha: "222", failure: { kind: "moved" } },
    ]);
    expect(failed.map((r) => r.name)).toEqual(["b"]);
    expect(recoveryText(deleted)).toBe("a 111");
  });
});
