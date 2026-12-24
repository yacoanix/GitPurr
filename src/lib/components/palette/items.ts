/** What the command palette offers right now. Pure: built from a snapshot of the app state. */
import type { RecentRepo, RefsInfo } from "#lib/api/repo.ts";
import { fetchMenu, pullMenu, pushMenu, stashMenu } from "#lib/components/layout/toolbar.ts";
import type { MenuItem } from "#lib/components/common/menu.ts";
import { t } from "#lib/i18n/index.ts";
import { shortcutAvailable, type ActionEnv } from "#lib/stores/availability.ts";
import { SETTINGS_SECTIONS, type SettingsSection } from "#lib/stores/settings.svelte.ts";
import { shortcutById, shortcutHint, type ShortcutId } from "#lib/stores/shortcuts.ts";

export type PaletteGroup = "recent" | "actions" | "branches" | "tags" | "repos" | "settings";

export type PaletteTarget =
  | { kind: "shortcut"; id: ShortcutId }
  | { kind: "toolbar"; id: string }
  | { kind: "branch"; name: string; remote: boolean }
  | { kind: "tag"; name: string; sha: string }
  | { kind: "tab"; id: string }
  | { kind: "recentRepo"; path: string }
  | { kind: "settings"; section: SettingsSection };

export interface PaletteItem {
  /** Stable across sessions: used to remember recently used commands. */
  id: string;
  group: Exclude<PaletteGroup, "recent">;
  label: string;
  /** Extra text that also matches, without being highlighted. */
  keywords?: string;
  detail?: string;
  hint?: string;
  target: PaletteTarget;
}

export interface PaletteSnapshot {
  env: ActionEnv;
  tabs: readonly { id: string; name: string }[];
  activeId: string | null;
  refs: RefsInfo | null;
  remoteNames: readonly string[];
  recentRepos: readonly RecentRepo[];
}

/** Shortcut actions offered, most used first. */
const ACTIONS: readonly ShortcutId[] = [
  "fetch",
  "pull",
  "push",
  "newBranch",
  "stash",
  "popStash",
  "undo",
  "redo",
  "goTo",
  "goHead",
  "fileHistory",
  "refresh",
  "openRepo",
  "cloneRepo",
  "newRepo",
  "remoteRepos",
  "settings",
  "shortcuts",
  "newTab",
  "closeTab",
  "nextTab",
  "prevTab",
  "toggleSidebar",
  "toggleDetail",
];

/**
 * Toolbar dropdown entries without a shortcut of their own. Force push is left out on purpose:
 * the palette offers nothing destructive.
 */
const VARIANTS = new Set([
  "fetch-prune",
  "pull-ff-only",
  "pull-merge",
  "pull-rebase",
  "push-upstream",
  "stash-untracked",
  "stash-keep-index",
  "stash-staged",
]);

/** True when running the shortcut from the palette would have a visible effect. */
function offered(id: ShortcutId, env: ActionEnv): boolean {
  if (!shortcutAvailable(id, env)) return false;
  const shown = env.hasTab && !env.away;
  switch (id) {
    case "refresh":
    case "toggleSidebar":
    case "toggleDetail":
      return shown;
    case "newTab":
      return env.tabCount > 0 && !env.welcomeOpen;
    case "closeTab":
      return env.browserOpen || (env.welcomeOpen && env.tabCount > 0) || env.hasTab;
    case "nextTab":
    case "prevTab":
      return env.tabCount > 1 || (env.away && env.tabCount > 0);
    case "remoteRepos":
      return !env.browserOpen;
    default:
      return true;
  }
}

function variantItems({ env, remoteNames }: PaletteSnapshot): PaletteItem[] {
  if (!env.hasTab || env.away) return [];
  // Same availability rules as the toolbar buttons.
  const unavailable = env.busy;
  const locked = env.locked;
  const fetch = fetchMenu([...remoteNames], unavailable);
  const perRemote: MenuItem[] = fetch
    .flatMap((item) => item.children ?? [])
    .map((child) => ({
      ...child,
      label: t("palette.fetchRemote", { name: child.label }),
      disabled: unavailable,
    }));
  const entries = [
    ...fetch,
    ...pullMenu("config", unavailable || locked),
    ...pushMenu(env.hasUpstream, unavailable),
    ...stashMenu(unavailable || locked),
  ].filter((item) => VARIANTS.has(item.id));
  return [...entries, ...perRemote]
    .filter((item) => !item.disabled)
    .map((item) => ({
      id: `toolbar:${item.id}`,
      group: "actions",
      label: item.label,
      target: { kind: "toolbar", id: item.id },
    }));
}

function repoItems(snapshot: PaletteSnapshot): PaletteItem[] {
  const { tabs, activeId, env, recentRepos } = snapshot;
  const open: PaletteItem[] = tabs
    .filter((tab) => env.away || tab.id !== activeId)
    .map((tab) => ({
      id: `repo:${tab.id}`,
      group: "repos",
      label: tab.name,
      keywords: tab.id,
      detail: t("palette.openTab", { path: tab.id }),
      target: { kind: "tab", id: tab.id },
    }));
  const known = new Set(tabs.map((tab) => tab.id));
  const recent: PaletteItem[] = recentRepos
    .filter((repo) => !known.has(repo.path))
    .map((repo) => ({
      id: `repo:${repo.path}`,
      group: "repos",
      label: repo.name,
      keywords: repo.path,
      detail: repo.path,
      target: { kind: "recentRepo", path: repo.path },
    }));
  return [...open, ...recent];
}

function refItems({ env, refs }: PaletteSnapshot): PaletteItem[] {
  if (!env.hasTab || env.away || !refs) return [];
  const out: PaletteItem[] = [];
  // Checking out follows the sidebar: not while an operation runs or waits to be finished.
  if (!env.locked) {
    for (const branch of refs.local) {
      if (branch.isHead) continue;
      out.push({
        id: `branch:local:${branch.name}`,
        group: "branches",
        label: branch.name,
        detail: t("palette.localBranch"),
        target: { kind: "branch", name: branch.name, remote: false },
      });
    }
    for (const branch of refs.remotes) {
      out.push({
        id: `branch:remote:${branch.fullName}`,
        group: "branches",
        label: branch.fullName,
        detail: t("palette.remoteBranch"),
        target: { kind: "branch", name: branch.fullName, remote: true },
      });
    }
  }
  for (const tag of refs.tags) {
    out.push({
      id: `tag:${tag.name}`,
      group: "tags",
      label: tag.name,
      detail: t("palette.revealTag"),
      target: { kind: "tag", name: tag.name, sha: tag.sha },
    });
  }
  return out;
}

export function buildItems(snapshot: PaletteSnapshot): PaletteItem[] {
  const actions: PaletteItem[] = ACTIONS.filter((id) => offered(id, snapshot.env)).map((id) => ({
    id: `shortcut:${id}`,
    group: "actions",
    label: t(shortcutById(id).label),
    hint: shortcutHint(id),
    target: { kind: "shortcut", id },
  }));
  const settings: PaletteItem[] = SETTINGS_SECTIONS.map((section) => {
    const label = t(`settings.section.${section}`);
    return {
      id: `settings:${section}`,
      group: "settings",
      label,
      keywords: `${t("toolbar.settings")}: ${label}`,
      detail: t("toolbar.settings"),
      target: { kind: "settings", section },
    };
  });
  return [
    ...actions,
    ...variantItems(snapshot),
    ...refItems(snapshot),
    ...repoItems(snapshot),
    ...settings,
  ];
}
