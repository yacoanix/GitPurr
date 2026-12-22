import { describe, expect, it } from "vitest";
import type { RebaseCommit, RebasePlan } from "#lib/api/ops.ts";
import {
  RebaseEditor,
  closeRebaseEditor,
  countAfter,
  firstRowInvalid,
  groupDefaultMessage,
  rebaseUi,
  showRebaseEditor,
} from "./rebase.svelte";

function commit(name: string, pushed = false): RebaseCommit {
  return {
    sha: `${name}`.padEnd(40, "0"),
    shortSha: name,
    summary: `summary ${name}`,
    message: `summary ${name}\n\nbody ${name}`,
    author: "Ann",
    time: 0,
    pushed,
  };
}

function plan(names: string[], pushed: string[] = []): RebasePlan {
  return {
    base: "b".repeat(40),
    branch: "main",
    upstream: pushed.length > 0 ? "origin/main" : null,
    commits: names.map((n) => commit(n, pushed.includes(n))),
    hasMerges: false,
    dirty: false,
  };
}

const order = (e: RebaseEditor) => e.rows.map((r) => r.commit.shortSha);
const actions = (e: RebaseEditor) => e.rows.map((r) => r.action);

describe("RebaseEditor basics", () => {
  it("starts with every commit picked, in git order", () => {
    const e = new RebaseEditor(plan(["a", "b", "c"]));
    expect(order(e)).toEqual(["a", "b", "c"]);
    expect(actions(e)).toEqual(["pick", "pick", "pick"]);
    expect(e.changed).toBe(false);
    expect(e.problem).toBe("nothing");
    expect(e.valid).toBe(false);
  });

  it("changes the action of a row", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.setAction(1, "reword");
    expect(e.rows[1].action).toBe("reword");
    expect(e.changed).toBe(true);
    expect(e.valid).toBe(true);
  });

  it("binds p r e s f d to actions of the selected row", () => {
    const e = new RebaseEditor(plan(["a", "b", "c", "d", "e", "f"]));
    const keys = ["p", "r", "e", "s", "f", "d"];
    keys.forEach((key, i) => {
      e.select(i);
      expect(e.handleActionKey(key)).toBe(true);
    });
    expect(actions(e)).toEqual(["pick", "reword", "edit", "squash", "fixup", "drop"]);
    expect(e.handleActionKey("x")).toBe(false);
    e.select(0);
    e.handleActionKey("D");
    expect(e.rows[0].action).toBe("drop");
  });

  it("clamps the selection", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.select(9);
    expect(e.selected).toBe(1);
    e.select(-3);
    expect(e.selected).toBe(0);
  });
});

describe("reordering", () => {
  it("moves a row by drag and keeps the selection on it", () => {
    const e = new RebaseEditor(plan(["a", "b", "c", "d"]));
    e.select(0);
    e.move(0, 2);
    expect(order(e)).toEqual(["b", "c", "a", "d"]);
    expect(e.selected).toBe(2);
    expect(e.changed).toBe(true);
  });

  it("adjusts the selection when another row jumps over it", () => {
    const e = new RebaseEditor(plan(["a", "b", "c", "d"]));
    e.select(1);
    e.move(3, 0);
    expect(order(e)).toEqual(["d", "a", "b", "c"]);
    expect(e.selected).toBe(2);
    e.move(0, 3);
    expect(e.selected).toBe(1);
  });

  it("moves with Alt+Up / Alt+Down and stops at the edges", () => {
    const e = new RebaseEditor(plan(["a", "b", "c"]));
    e.select(1);
    e.moveSelectedUp();
    expect(order(e)).toEqual(["b", "a", "c"]);
    expect(e.selected).toBe(0);
    e.moveSelectedUp();
    expect(order(e)).toEqual(["b", "a", "c"]);
    e.moveSelectedDown();
    e.moveSelectedDown();
    e.moveSelectedDown();
    expect(order(e)).toEqual(["a", "c", "b"]);
    expect(e.selected).toBe(2);
  });

  it("ignores invalid moves and reorders back to unchanged", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.move(0, 5);
    e.move(1, 1);
    expect(e.changed).toBe(false);
    e.move(0, 1);
    expect(e.changed).toBe(true);
    e.move(1, 0);
    expect(e.changed).toBe(false);
  });

  it("reset restores order and actions", () => {
    const e = new RebaseEditor(plan(["a", "b", "c"]));
    e.move(0, 2);
    e.setAction(0, "drop");
    e.reset();
    expect(order(e)).toEqual(["a", "b", "c"]);
    expect(actions(e)).toEqual(["pick", "pick", "pick"]);
  });
});

describe("validation", () => {
  it("rejects squash and fixup on the first row", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.setAction(0, "squash");
    expect(e.problem).toBe("firstSquash");
    e.setAction(0, "fixup");
    expect(e.valid).toBe(false);
    e.setAction(0, "pick");
    e.setAction(1, "squash");
    expect(e.valid).toBe(true);
  });

  it("skips dropped rows when looking for the first one", () => {
    const e = new RebaseEditor(plan(["a", "b", "c"]));
    e.setAction(0, "drop");
    e.setAction(1, "squash");
    expect(firstRowInvalid(e.rows)).toBe(true);
    expect(e.problem).toBe("firstSquash");
  });

  it("moving a squashed row to the top is invalid", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.setAction(1, "fixup");
    e.move(1, 0);
    expect(e.problem).toBe("firstSquash");
  });

  it("rejects an emptied reword message", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.setAction(0, "reword");
    expect(e.valid).toBe(true);
    e.setMessage(0, "   ");
    expect(e.problem).toBe("emptyMessage");
    e.setMessage(0, "fixed");
    expect(e.valid).toBe(true);
  });

  it("allows dropping every commit", () => {
    const e = new RebaseEditor(plan(["a"]));
    e.setAction(0, "drop");
    expect(e.valid).toBe(true);
    expect(e.after).toBe(0);
  });
});

describe("preview", () => {
  it("counts the commits that remain", () => {
    const e = new RebaseEditor(plan(["a", "b", "c", "d", "e"]));
    e.setAction(1, "squash");
    e.setAction(2, "fixup");
    e.setAction(4, "drop");
    expect(e.count).toBe(5);
    expect(e.after).toBe(2);
    expect(countAfter([{ action: "pick" }, { action: "edit" }, { action: "reword" }])).toBe(3);
  });
});

describe("messages", () => {
  it("prefills a reword with the original message", () => {
    const e = new RebaseEditor(plan(["a"]));
    e.setAction(0, "reword");
    expect(e.effectiveMessage(0)).toBe("summary a\n\nbody a");
    expect(e.toEntries()[0].message).toBeNull();
    e.setMessage(0, "new");
    expect(e.toEntries()[0]).toMatchObject({ action: "reword", message: "new" });
  });

  it("combines squash messages by default and drops fixup messages", () => {
    const e = new RebaseEditor(plan(["a", "b", "c", "d"]));
    e.setAction(1, "squash");
    e.setAction(2, "fixup");
    expect(groupDefaultMessage(e.rows, 0)).toBe("summary a\n\nbody a\n\nsummary b\n\nbody b");
    expect(e.editsMessage(0)).toBe(true);
    expect(e.editsMessage(3)).toBe(false);
    // Untouched: git's default combined message is used.
    expect(e.toEntries()[0].message).toBeNull();
    e.setMessage(0, "all in one");
    const entries = e.toEntries();
    expect(entries[0].message).toBe("all in one");
    expect(entries.slice(1).every((x) => x.message === null)).toBe(true);
  });

  it("does not send messages of rows that no longer edit one", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.setAction(0, "reword");
    e.setMessage(0, "x");
    e.setAction(0, "pick");
    expect(e.toEntries()[0].message).toBeNull();
  });

  it("serializes shas in the edited order", () => {
    const e = new RebaseEditor(plan(["a", "b", "c"]));
    e.move(2, 0);
    e.setAction(1, "drop");
    expect(e.toEntries().map((x) => [x.sha.slice(0, 1), x.action])).toEqual([
      ["c", "pick"],
      ["a", "drop"],
      ["b", "pick"],
    ]);
  });
});

describe("pushed commits", () => {
  it("flags a rewrite only when a pushed commit is affected", () => {
    const e = new RebaseEditor(plan(["a", "b", "c"], ["a", "b"]));
    expect(e.rewritesPushed).toBe(false);
    e.setAction(2, "reword");
    expect(e.rewritesPushed).toBe(false);
    e.setAction(1, "drop");
    expect(e.rewritesPushed).toBe(true);
  });

  it("counts every commit after the first change as rewritten", () => {
    const e = new RebaseEditor(plan(["a", "b", "c"], ["c"]));
    e.setAction(0, "reword");
    expect(e.rewritten).toHaveLength(3);
    expect(e.rewritesPushed).toBe(true);
  });

  it("is unaffected when no upstream exists", () => {
    const e = new RebaseEditor(plan(["a", "b"]));
    e.move(0, 1);
    expect(e.rewritesPushed).toBe(false);
  });
});

describe("rebaseUi", () => {
  it("opens and closes the editor", () => {
    showRebaseEditor("/repo", plan(["a"]));
    expect(rebaseUi.path).toBe("/repo");
    expect(rebaseUi.editor?.count).toBe(1);
    closeRebaseEditor();
    expect(rebaseUi.editor).toBeNull();
  });
});
