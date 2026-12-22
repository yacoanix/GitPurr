import type { FileChange } from "#lib/api/diff.ts";
import { buildTree, flattenTree } from "./tree";

export interface PickState {
  checked: ReadonlySet<string>;
  /** Last clicked path, start of a shift range. */
  anchor: string | null;
}

export interface ClickModifiers {
  ctrl: boolean;
  shift: boolean;
}

/** Visible order of files for the flat list or the tree view. */
export function orderedPaths(files: FileChange[], view: "list" | "tree"): string[] {
  if (view === "list") return files.map((f) => f.path);
  return flattenTree(buildTree(files), new Set())
    .filter((row) => row.node.type === "file")
    .map((row) => row.node.path);
}

/** Selection after clicking `path`: plain click selects it alone, ctrl toggles, shift ranges. */
export function applyClick(
  order: string[],
  state: PickState,
  path: string,
  { ctrl, shift }: ClickModifiers,
): PickState {
  if (shift && state.anchor !== null) {
    const a = order.indexOf(state.anchor);
    const b = order.indexOf(path);
    if (a >= 0 && b >= 0) {
      const [from, to] = a <= b ? [a, b] : [b, a];
      const range = order.slice(from, to + 1);
      const checked = new Set(ctrl ? [...state.checked, ...range] : range);
      return { checked, anchor: state.anchor };
    }
  }
  if (ctrl) {
    const checked = new Set(state.checked);
    if (!checked.delete(path)) checked.add(path);
    return { checked, anchor: path };
  }
  return { checked: new Set([path]), anchor: path };
}

/** Files an action on `clicked` applies to: the whole selection when it contains it. */
export function actionTargets(
  files: FileChange[],
  checked: ReadonlySet<string>,
  clicked: string,
): FileChange[] {
  if (checked.has(clicked) && checked.size > 1) return files.filter((f) => checked.has(f.path));
  return files.filter((f) => f.path === clicked);
}
