<script lang="ts">
  import { t } from "$lib/i18n";
  import logo from "$lib/assets/logo.svg";
  import type { MenuItem } from "$lib/components/common/menu";
  import { activeTab } from "$lib/stores/repos.svelte";
  import { createBranchFromHead, runToolbarAction } from "$lib/stores/menuactions";
  import { openMenu } from "$lib/stores/menu.svelte";
  import { lastFetched } from "$lib/stores/network.svelte";
  import { getRepoOps } from "$lib/stores/ops.svelte";
  import { prefs } from "$lib/stores/prefs.svelte";
  import { progressFor } from "$lib/stores/progress.svelte";
  import { openSettings } from "$lib/stores/settings.svelte";
  import ProgressBar from "./ProgressBar.svelte";
  import SplitButton from "./SplitButton.svelte";
  import {
    badgeText,
    fetchMenu,
    headBadges,
    lastFetchedLabel,
    pullMenu,
    pushMenu,
    stashMenu,
  } from "./toolbar";

  const tab = $derived(activeTab());
  const ops = $derived(tab ? getRepoOps(tab.id) : null);
  const busy = $derived(ops?.busy ?? false);
  const locked = $derived(!tab || (ops?.locked ?? true));
  /** Network and stash actions only need the repository to be idle, not free of conflicts. */
  const unavailable = $derived(!tab || busy);
  const badges = $derived(headBadges(tab?.refs ?? null));
  const progress = $derived(tab ? progressFor(tab.id) : null);
  const remoteNames = $derived((tab?.remotes ?? []).map((r) => r.name));

  let now = $state(Date.now());
  const fetchTitle = $derived(
    `${t("toolbar.fetch.title")} · ${lastFetchedLabel(tab ? lastFetched[tab.id] : undefined, now)}`,
  );

  function run(id: string): void {
    if (tab) void runToolbarAction(tab.id, id);
  }

  function dropdown(anchor: DOMRect, items: MenuItem[]): void {
    openMenu(anchor.left, anchor.bottom + 2, items, run);
  }
</script>

{#snippet fetchIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M8 2v8m0 0L5 7m3 3 3-3M3 13h10"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
{/snippet}
{#snippet pullIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M8 2v9m0 0L4.5 7.5M8 11l3.5-3.5M3 14h10"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
{/snippet}
{#snippet pushIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M8 11V2m0 0L4.5 5.5M8 2l3.5 3.5M3 14h10"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
{/snippet}
{#snippet branchIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M5 3v10M5 9c0-3 6-1 6-5"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
    /><circle cx="5" cy="3" r="1.5" fill="currentColor" /><circle
      cx="11"
      cy="4"
      r="1.5"
      fill="currentColor"
    /><circle cx="5" cy="13" r="1.5" fill="currentColor" />
  </svg>
{/snippet}
{#snippet stashIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M2.5 6h11v7.5h-11zM4 3h8l1.5 3h-11z"
      fill="none"
      stroke="currentColor"
      stroke-width="1.4"
      stroke-linejoin="round"
    /><path d="M6.5 9h3" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
  </svg>
{/snippet}
{#snippet popIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M2.5 8h11v5.5h-11zM8 7V1.5m0 0L5.5 4M8 1.5 10.5 4"
      fill="none"
      stroke="currentColor"
      stroke-width="1.4"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
{/snippet}
{#snippet gearIcon()}
  <svg viewBox="0 0 16 16">
    <circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.4" /><path
      d="M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M12.6 3.4l-1.4 1.4M4.8 11.2l-1.4 1.4"
      stroke="currentColor"
      stroke-width="1.4"
      stroke-linecap="round"
    />
  </svg>
{/snippet}

<header class="toolbar">
  <div class="brand">
    <img src={logo} alt="" width="28" height="28" />
    <span>{t("app.name")}</span>
  </div>
  <div class="actions">
    <SplitButton
      label={t("toolbar.fetch")}
      title={fetchTitle}
      icon={fetchIcon}
      busy={ops?.activity === "fetch"}
      disabled={unavailable}
      onhover={() => (now = Date.now())}
      onclick={() => run("fetch-all")}
      onmenu={(a) => dropdown(a, fetchMenu(remoteNames, unavailable))}
    />
    <SplitButton
      label={t("toolbar.pull")}
      title={t("toolbar.pull.title")}
      icon={pullIcon}
      badge={badgeText(badges.behind, "↓")}
      badgeTone="behind"
      busy={ops?.activity === "pull"}
      disabled={unavailable || (ops?.locked ?? true)}
      onclick={() => run("pull")}
      onmenu={(a) => dropdown(a, pullMenu(prefs.pullMode, unavailable || locked))}
    />
    <SplitButton
      label={t("toolbar.push")}
      title={t("toolbar.push.title")}
      icon={pushIcon}
      badge={badgeText(badges.ahead, "↑")}
      badgeTone="ahead"
      busy={ops?.activity === "push"}
      disabled={unavailable}
      onclick={() => run("push")}
      onmenu={(a) => dropdown(a, pushMenu(badges.hasUpstream, unavailable))}
    />
    <SplitButton
      label={t("toolbar.branch")}
      title={t("toolbar.branch.title")}
      icon={branchIcon}
      disabled={locked}
      onclick={() => tab && void createBranchFromHead(tab.id)}
    />
    <SplitButton
      label={t("toolbar.stash")}
      title={t("toolbar.stash.title")}
      icon={stashIcon}
      busy={ops?.activity === "stash"}
      disabled={unavailable || (ops?.locked ?? true)}
      onclick={() => run("stash")}
      onmenu={(a) => dropdown(a, stashMenu(unavailable || locked))}
    />
    <SplitButton
      label={t("toolbar.pop")}
      title={t("toolbar.pop.title")}
      icon={popIcon}
      badge={badges.stashCount > 0 ? String(badges.stashCount) : ""}
      busy={ops?.activity === "pop"}
      disabled={unavailable || locked || badges.stashCount === 0}
      onclick={() => run("pop")}
    />
  </div>
  <div class="spacer"></div>
  <SplitButton
    label={t("toolbar.settings")}
    title={t("toolbar.settings.title")}
    icon={gearIcon}
    onclick={openSettings}
  />
  <ProgressBar {progress} />
</header>

<style>
  .toolbar {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 12px;
    background: var(--surface-1);
    border-bottom: 1px solid var(--border);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--accent);
    margin-right: 12px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .spacer {
    flex: 1;
  }
</style>
