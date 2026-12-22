import type { MenuItem } from "#lib/components/common/menu.ts";
import { t } from "#lib/i18n/index.ts";

/** Returns a copy of `items` with the element at `from` moved to index `to`. */
export function moveItem<T>(items: readonly T[], from: number, to: number): T[] {
  const copy = [...items];
  if (from < 0 || from >= copy.length) return copy;
  const target = Math.min(Math.max(0, to), copy.length - 1);
  const [item] = copy.splice(from, 1);
  copy.splice(target, 0, item);
  return copy;
}

/** Reorders `ids` so that `id` ends up at `to`; unchanged when `id` is unknown. */
export function reorderIds(ids: readonly string[], id: string, to: number): string[] {
  return moveItem(ids, ids.indexOf(id), to);
}

/**
 * Index a dragged tab lands on, given the horizontal centers of the OTHER tabs (in order)
 * and the pointer position: the number of tabs whose center is left of the pointer.
 */
export function dropIndex(otherCenters: readonly number[], x: number): number {
  return otherCenters.filter((center) => x > center).length;
}

/** Next (or previous) tab id, wrapping around. */
export function cycleTab(
  ids: readonly string[],
  activeId: string | null,
  dir: 1 | -1,
): string | null {
  if (ids.length === 0) return null;
  const current = activeId === null ? -1 : ids.indexOf(activeId);
  if (current === -1) return ids[dir === 1 ? 0 : ids.length - 1];
  return ids[(current + dir + ids.length) % ids.length];
}

/** Tab for `Ctrl+digit`: the n-th tab, and 9 always the last one. */
export function tabForDigit(ids: readonly string[], digit: number): string | null {
  if (ids.length === 0 || digit < 1) return null;
  if (digit >= 9) return ids[ids.length - 1];
  return ids[digit - 1] ?? null;
}

/** Ids closed by "Close others". */
export function othersOf(ids: readonly string[], id: string): string[] {
  return ids.filter((other) => other !== id);
}

/** Ids closed by "Close to the right". */
export function rightOf(ids: readonly string[], id: string): string[] {
  const index = ids.indexOf(id);
  return index === -1 ? [] : ids.slice(index + 1);
}

export function tabMenu(ids: readonly string[], id: string): MenuItem[] {
  return [
    { id: "close", label: t("tabs.menu.close") },
    {
      id: "close-others",
      label: t("tabs.menu.closeOthers"),
      disabled: othersOf(ids, id).length === 0,
    },
    {
      id: "close-right",
      label: t("tabs.menu.closeRight"),
      disabled: rightOf(ids, id).length === 0,
    },
    { id: "copy-path", label: t("menu.copyPath"), separator: true },
    { id: "reveal", label: t("menu.revealInExplorer") },
    { id: "terminal", label: t("menu.openInTerminal") },
  ];
}

/** Entries of the repository header context menu in the sidebar. */
export function repoMenu(): MenuItem[] {
  return [
    { id: "reveal", label: t("menu.revealInExplorer") },
    { id: "terminal", label: t("menu.openInTerminal") },
    { id: "copy-path", label: t("menu.copyPath"), separator: true },
  ];
}
