import type { MenuItem } from "#lib/components/common/menu.ts";
import type { RefsInfo } from "#lib/api/repo.ts";
import { t } from "#lib/i18n/index.ts";
import { shortcutHint } from "#lib/stores/shortcuts.ts";
import type { PullPref } from "#lib/stores/prefs.svelte.ts";

export interface HeadBadges {
  /** Commits the current branch is ahead of its upstream. */
  ahead: number;
  behind: number;
  hasUpstream: boolean;
  stashCount: number;
}

/** Ahead / behind of the checked-out branch and the number of stashes, for the toolbar. */
export function headBadges(refs: RefsInfo | null): HeadBadges {
  const head = refs?.local.find((b) => b.isHead);
  return {
    ahead: head?.ahead ?? 0,
    behind: head?.behind ?? 0,
    hasUpstream: head?.upstream != null,
    stashCount: refs?.stashes.length ?? 0,
  };
}

/** Compact text of a badge counter; empty when there is nothing to show. */
export function badgeText(n: number, arrow: "↑" | "↓"): string {
  if (n <= 0) return "";
  return `${arrow}${n > 99 ? "99+" : n}`;
}

/** "5 min ago" style tooltip for the Fetch button. */
export function lastFetchedLabel(at: number | undefined, now: number): string {
  if (at === undefined) return t("toolbar.fetch.never");
  const minutes = Math.floor((now - at) / 60_000);
  if (minutes < 1) return t("toolbar.fetch.justNow");
  if (minutes < 60) return t("toolbar.fetch.minutesAgo", { n: minutes });
  return t("toolbar.fetch.hoursAgo", { n: Math.floor(minutes / 60) });
}

export function fetchMenu(remotes: string[], disabled: boolean): MenuItem[] {
  const items: MenuItem[] = [
    { id: "fetch-all", label: t("toolbar.fetch.all"), hint: shortcutHint("fetch"), disabled },
    { id: "fetch-prune", label: t("toolbar.fetch.prune"), disabled },
  ];
  if (remotes.length > 0) {
    items.push({
      id: "fetch-choose",
      label: t("toolbar.fetch.choose"),
      disabled,
      separator: true,
      children: remotes.map((name) => ({ id: `fetch-remote:${name}`, label: name })),
    });
  }
  return items;
}

export function pullMenu(pref: PullPref, disabled: boolean): MenuItem[] {
  const mark = (mode: PullPref, label: string) => (pref === mode ? `${label} ✓` : label);
  return [
    { id: "pull-ff-only", label: mark("ff-only", t("toolbar.pull.ffOnly")), disabled },
    { id: "pull-merge", label: mark("merge", t("toolbar.pull.merge")), disabled },
    { id: "pull-rebase", label: mark("rebase", t("toolbar.pull.rebase")), disabled },
  ];
}

export function pushMenu(hasUpstream: boolean, disabled: boolean): MenuItem[] {
  return [
    { id: "push", label: t("toolbar.push.normal"), hint: shortcutHint("push"), disabled },
    {
      id: "push-upstream",
      label: t("toolbar.push.upstream"),
      disabled: disabled || hasUpstream,
    },
    {
      id: "push-force",
      label: t("toolbar.push.force"),
      disabled: disabled || !hasUpstream,
      danger: true,
      separator: true,
    },
  ];
}

export function stashMenu(disabled: boolean): MenuItem[] {
  return [
    { id: "stash", label: t("toolbar.stash.normal"), hint: shortcutHint("stash"), disabled },
    { id: "stash-untracked", label: t("toolbar.stash.untracked"), disabled },
    { id: "stash-keep-index", label: t("toolbar.stash.keepIndex"), disabled },
    { id: "stash-staged", label: t("toolbar.stash.staged"), disabled },
  ];
}
