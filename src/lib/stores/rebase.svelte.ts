import type { RebaseCommit, RebasePlan, TodoAction, TodoEntry } from "#lib/api/ops.ts";

/** Actions in the order they are offered. */
export const REBASE_ACTIONS: readonly TodoAction[] = [
  "pick",
  "reword",
  "edit",
  "squash",
  "fixup",
  "drop",
];

/** Keyboard shortcut of each action while a row is focused. */
export const ACTION_KEYS: Readonly<Record<string, TodoAction>> = {
  p: "pick",
  r: "reword",
  e: "edit",
  s: "squash",
  f: "fixup",
  d: "drop",
};

export interface RebaseRow {
  commit: RebaseCommit;
  action: TodoAction;
  /** Message typed by the user; `null` until edited (see `effectiveMessage`). */
  message: string | null;
}

/** Why the list cannot be started yet. */
export type RebaseProblem = "firstSquash" | "emptyMessage" | "nothing";

/** Commits before and after applying the actions (squashed, fixed up and dropped vanish). */
export function countAfter(rows: readonly { action: TodoAction }[]): number {
  return rows.filter((r) => r.action !== "drop" && r.action !== "squash" && r.action !== "fixup")
    .length;
}

/** The first row that is not dropped cannot be squashed or fixed up: nothing precedes it. */
export function firstRowInvalid(rows: readonly { action: TodoAction }[]): boolean {
  const first = rows.find((r) => r.action !== "drop");
  return first !== undefined && (first.action === "squash" || first.action === "fixup");
}

/** Index of the first row whose commit is rewritten, `rows.length` when nothing changes. */
export function firstChangedIndex(rows: readonly RebaseRow[], original: readonly string[]): number {
  const i = rows.findIndex((r, idx) => r.commit.sha !== original[idx] || r.action !== "pick");
  return i === -1 ? rows.length : i;
}

/**
 * Message of the commit a row ends up as: git's combined message for a squash group unless
 * the user typed one, the original message otherwise.
 */
export function groupDefaultMessage(rows: readonly RebaseRow[], head: number): string {
  const parts = [rows[head].commit.message];
  for (let i = head + 1; i < rows.length; i++) {
    const action = rows[i].action;
    if (action === "drop") continue;
    if (action !== "squash" && action !== "fixup") break;
    if (action === "squash") parts.push(rows[i].commit.message);
  }
  return parts.join("\n\n");
}

/** Number of squash / fixup rows folded into the commit at `head`. */
export function foldedCount(rows: readonly RebaseRow[], head: number): number {
  let n = 0;
  for (let i = head + 1; i < rows.length; i++) {
    const action = rows[i].action;
    if (action === "drop") continue;
    if (action !== "squash" && action !== "fixup") break;
    n++;
  }
  return n;
}

/** Editable list of the commits being rebased, plus its validation and preview. */
export class RebaseEditor {
  readonly plan: RebasePlan;
  rows = $state<RebaseRow[]>([]);
  /** Focused row. */
  selected = $state(0);
  /** Stash and reapply uncommitted changes around the rebase. */
  autostash = $state(true);
  private readonly original: string[];

  constructor(plan: RebasePlan) {
    this.plan = plan;
    this.original = plan.commits.map((c) => c.sha);
    this.rows = plan.commits.map((commit) => ({ commit, action: "pick", message: null }));
  }

  get count(): number {
    return this.rows.length;
  }

  get after(): number {
    return countAfter(this.rows);
  }

  /** Something differs from the original history. */
  get changed(): boolean {
    return firstChangedIndex(this.rows, this.original) < this.rows.length;
  }

  /** Rows that are rewritten: from the first change onwards. */
  get rewritten(): RebaseRow[] {
    return this.rows.slice(firstChangedIndex(this.rows, this.original));
  }

  /** A rewritten commit is already on the upstream branch: a force push will be needed. */
  get rewritesPushed(): boolean {
    return this.rewritten.some((r) => r.commit.pushed);
  }

  get problem(): RebaseProblem | null {
    if (this.rows.length === 0 || !this.changed) return "nothing";
    if (firstRowInvalid(this.rows)) return "firstSquash";
    const empty = this.rows.some(
      (r, i) =>
        (r.action === "reword" || this.hasCustomMessage(i)) &&
        this.effectiveMessage(i).trim() === "",
    );
    return empty ? "emptyMessage" : null;
  }

  get valid(): boolean {
    return this.problem === null;
  }

  /** A pick that absorbs squashes, or a reword, whose message is shown for editing. */
  editsMessage(index: number): boolean {
    const row = this.rows[index];
    if (!row) return false;
    return (
      row.action === "reword" ||
      ((row.action === "pick" || row.action === "edit") && foldedCount(this.rows, index) > 0)
    );
  }

  private hasCustomMessage(index: number): boolean {
    return this.editsMessage(index) && this.rows[index].message !== null;
  }

  effectiveMessage(index: number): string {
    const row = this.rows[index];
    if (row.message !== null) return row.message;
    return row.action === "reword" ? row.commit.message : groupDefaultMessage(this.rows, index);
  }

  setMessage(index: number, message: string): void {
    if (this.rows[index]) this.rows[index].message = message;
  }

  select(index: number): void {
    if (this.rows.length === 0) return;
    this.selected = Math.max(0, Math.min(this.rows.length - 1, index));
  }

  setAction(index: number, action: TodoAction): void {
    const row = this.rows[index];
    if (!row) return;
    row.action = action;
  }

  /** Applies the action bound to `key` to the selected row; returns whether it was bound. */
  handleActionKey(key: string): boolean {
    const action = ACTION_KEYS[key.toLowerCase()];
    if (!action) return false;
    this.setAction(this.selected, action);
    return true;
  }

  /** Moves a row to a new position (drag & drop); the selection follows it. */
  move(from: number, to: number): void {
    const n = this.rows.length;
    if (from === to || from < 0 || to < 0 || from >= n || to >= n) return;
    const [row] = this.rows.splice(from, 1);
    this.rows.splice(to, 0, row);
    if (this.selected === from) this.selected = to;
    else if (from < this.selected && to >= this.selected) this.selected--;
    else if (from > this.selected && to <= this.selected) this.selected++;
  }

  /** Alt+Up: towards the top of the list (older). */
  moveSelectedUp(): void {
    this.move(this.selected, this.selected - 1);
  }

  /** Alt+Down: towards the bottom of the list (newer). */
  moveSelectedDown(): void {
    this.move(this.selected, this.selected + 1);
  }

  /** Restores the original order and actions. */
  reset(): void {
    this.rows = this.plan.commits.map((commit) => ({ commit, action: "pick", message: null }));
    this.selected = Math.min(this.selected, Math.max(0, this.rows.length - 1));
  }

  /** The todo to send to the backend. */
  toEntries(): TodoEntry[] {
    return this.rows.map((row, i) => ({
      sha: row.commit.sha,
      action: row.action,
      message: this.editsMessage(i) && this.hasCustomMessage(i) ? this.effectiveMessage(i) : null,
    }));
  }
}

interface RebaseUiState {
  /** Repository whose rebase editor is open. */
  path: string | null;
  editor: RebaseEditor | null;
}

/** The rebase editor currently on screen (rendered by `DialogHost`). */
export const rebaseUi: RebaseUiState = $state({ path: null, editor: null });

export function showRebaseEditor(path: string, plan: RebasePlan): void {
  rebaseUi.path = path;
  rebaseUi.editor = new RebaseEditor(plan);
}

export function closeRebaseEditor(): void {
  rebaseUi.path = null;
  rebaseUi.editor = null;
}
