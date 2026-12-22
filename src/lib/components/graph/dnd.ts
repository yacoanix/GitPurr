import type { MenuItem } from "#lib/components/common/menu.ts";
import type { DropPlan } from "#lib/stores/ops.svelte.ts";
import { t } from "#lib/i18n/index.ts";

/** A branch being dragged. */
export interface DragSource {
  /** Local branch name, or `origin/x` for a remote branch. */
  name: string;
  remote: boolean;
}

/** Attributes marking a drop target in the DOM. */
export const DROP_ATTR = "data-drop-branch";

/** Key identifying a branch as drop target (also used to highlight it). */
export function dropKey(branch: string): string {
  return `local:${branch}`;
}

/** Whether `source` may be dropped on the local branch `target`. */
export function canDrop(source: DragSource, target: string): boolean {
  return source.remote || source.name !== target;
}

/** Reads the target branch under an element (itself or an ancestor), `null` when none. */
export function targetOf(element: Element | null): string | null {
  const host = element?.closest(`[${DROP_ATTR}]`);
  return host?.getAttribute(DROP_ATTR) ?? null;
}

/** Merge plan: `source` merged into `target`, checking `target` out first when needed. */
export function mergePlan(source: DragSource, target: string, current: string | null): DropPlan {
  return {
    checkout: current === target ? null : target,
    action: "merge",
    ref: source.name,
  };
}

/** Rebase plan: `source` rebased onto `target`; remote branches cannot be rebased. */
export function rebasePlan(
  source: DragSource,
  target: string,
  current: string | null,
): DropPlan | null {
  if (source.remote) return null;
  return {
    checkout: current === source.name ? null : source.name,
    action: "rebase",
    ref: target,
  };
}

export interface DropMenu {
  items: MenuItem[];
  plans: Record<string, DropPlan>;
}

/** Entries of the popup shown when `source` is dropped on `target`. */
export function dropMenu(source: DragSource, target: string, current: string | null): DropMenu {
  const items: MenuItem[] = [];
  const plans: Record<string, DropPlan> = {};
  if (!canDrop(source, target)) return { items, plans };

  const merge = mergePlan(source, target, current);
  plans.merge = merge;
  items.push({
    id: "merge",
    label: merge.checkout
      ? t("dnd.checkoutAndMerge", { target, source: source.name })
      : t("menu.mergeInto", { name: source.name, current: target }),
  });

  const rebase = rebasePlan(source, target, current);
  if (rebase) {
    plans.rebase = rebase;
    items.push({
      id: "rebase",
      label: rebase.checkout
        ? t("dnd.checkoutAndRebase", { source: source.name, target })
        : t("menu.rebaseOnto", { current: source.name, name: target }),
    });
  }
  return { items, plans };
}
