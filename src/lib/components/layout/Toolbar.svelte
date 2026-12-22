<script lang="ts">
  import { t, type MessageKey } from "#lib/i18n/index.ts";
  import { IDLE_UNDO } from "#lib/api/ops.ts";
  import logo from "#lib/assets/logo.svg";
  import type { MenuItem } from "#lib/components/common/menu.ts";
  import { activeTab, isWelcomeView, repos, showBrowser } from "#lib/stores/repos.svelte.ts";
  import { createBranchFromHead, runToolbarAction } from "#lib/stores/menuactions.ts";
  import { openMenu } from "#lib/stores/menu.svelte.ts";
  import { lastFetched } from "#lib/stores/network.svelte.ts";
  import { getHistory } from "#lib/stores/history.svelte.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { progressFor } from "#lib/stores/progress.svelte.ts";
  import { openClone, openNewRepo } from "#lib/stores/repodialogs.svelte.ts";
  import { openSettings, openShortcuts } from "#lib/stores/settings.svelte.ts";
  import { toggleDetail, toggleSidebar } from "#lib/stores/layout.ts";
  import { withHint } from "#lib/stores/shortcuts.ts";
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
  const welcome = $derived(isWelcomeView());
  const ops = $derived(tab ? getRepoOps(tab.id) : null);
  const history = $derived(tab ? getHistory(tab.id) : null);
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

  const undoInfo = $derived(ops?.undoInfo ?? IDLE_UNDO);
  const undoTitle = $derived(
    undoInfo.undo
      ? t("toolbar.undo.title", { what: t(`undo.kind.${undoInfo.undo.kind}` as MessageKey) })
      : t("toolbar.undo.none"),
  );
  const redoTitle = $derived(
    undoInfo.redo
      ? t("toolbar.redo.title", { what: t(`undo.kind.${undoInfo.redo.kind}` as MessageKey) })
      : t("toolbar.redo"),
  );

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
{#snippet undoIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M5.5 3 2.5 6l3 3M3 6h6.5a3.5 3.5 0 0 1 0 7H6"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
{/snippet}
{#snippet redoIcon()}
  <svg viewBox="0 0 16 16">
    <path
      d="M10.5 3 13.5 6l-3 3M13 6H6.5a3.5 3.5 0 0 0 0 7H10"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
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
      title={withHint(fetchTitle, "fetch")}
      icon={fetchIcon}
      busy={ops?.activity === "fetch"}
      disabled={unavailable}
      onhover={() => (now = Date.now())}
      onclick={() => run("fetch-all")}
      onmenu={(a) => dropdown(a, fetchMenu(remoteNames, unavailable))}
    />
    <SplitButton
      label={t("toolbar.pull")}
      title={withHint(t("toolbar.pull.title"), "pull")}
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
      title={withHint(t("toolbar.push.title"), "push")}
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
      title={withHint(t("toolbar.branch.title"), "newBranch")}
      icon={branchIcon}
      disabled={locked}
      onclick={() => tab && void createBranchFromHead(tab.id)}
    />
    <SplitButton
      label={t("toolbar.stash")}
      title={withHint(t("toolbar.stash.title"), "stash")}
      icon={stashIcon}
      busy={ops?.activity === "stash"}
      disabled={unavailable || (ops?.locked ?? true)}
      onclick={() => run("stash")}
      onmenu={(a) => dropdown(a, stashMenu(unavailable || locked))}
    />
    <SplitButton
      label={t("toolbar.undo")}
      title={withHint(undoTitle, "undo")}
      icon={undoIcon}
      disabled={locked || !undoInfo.undo}
      onclick={() => run("undo")}
    />
    {#if undoInfo.redo}
      <SplitButton
        label={t("toolbar.redo")}
        title={withHint(redoTitle, "redo")}
        icon={redoIcon}
        disabled={locked}
        onclick={() => run("redo")}
      />
    {/if}
    <SplitButton
      label={t("toolbar.pop")}
      title={withHint(t("toolbar.pop.title"), "popStash")}
      icon={popIcon}
      badge={badges.stashCount > 0 ? String(badges.stashCount) : ""}
      busy={ops?.activity === "pop"}
      disabled={unavailable || locked || badges.stashCount === 0}
      onclick={() => run("pop")}
    />
  </div>
  <div class="spacer"></div>
  <button
    class="icon"
    title={withHint(t("toolbar.clone"), "cloneRepo")}
    aria-label={t("toolbar.clone")}
    onclick={openClone}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M8 2v8m0 0L5 7m3 3 3-3M3 13h10"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  </button>
  <button
    class="icon"
    title={withHint(t("toolbar.remote.title"), "remoteRepos")}
    aria-label={t("toolbar.remote")}
    aria-pressed={repos.browserOpen}
    onclick={showBrowser}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M4.5 12.5a3 3 0 0 1-.4-5.97A4 4 0 0 1 11.8 5.6 3.2 3.2 0 0 1 11.5 12.5z"
        fill="none"
        stroke="currentColor"
        stroke-width="1.4"
        stroke-linejoin="round"
      />
    </svg>
  </button>
  <button
    class="icon"
    title={withHint(t("toolbar.newRepo"), "newRepo")}
    aria-label={t("toolbar.newRepo")}
    onclick={openNewRepo}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M8 3v10M3 8h10"
        fill="none"
        stroke="currentColor"
        stroke-width="1.6"
        stroke-linecap="round"
      />
    </svg>
  </button>
  {#if !welcome}
    <button
      class="icon"
      title={withHint(t("toolbar.history.title"), "fileHistory")}
      aria-label={t("toolbar.history")}
      aria-pressed={history?.mode === "pick" || history?.mode === "history"}
      onclick={() => void history?.openPicker()}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path
          d="M8 4.8V8l2.2 1.4"
          fill="none"
          stroke="currentColor"
          stroke-width="1.4"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </button>
    <button
      class="icon"
      title={withHint(t("toolbar.sidebar"), "toggleSidebar")}
      aria-label={t("toolbar.sidebar")}
      aria-pressed={!prefs.sidebarCollapsed}
      onclick={toggleSidebar}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <rect
          x="2"
          y="3"
          width="12"
          height="10"
          rx="1.5"
          fill="none"
          stroke="currentColor"
          stroke-width="1.4"
        />
        <path d="M6 3v10" stroke="currentColor" stroke-width="1.4" />
      </svg>
    </button>
    <button
      class="icon"
      title={withHint(t("toolbar.detail"), "toggleDetail")}
      aria-label={t("toolbar.detail")}
      aria-pressed={!prefs.detailCollapsed}
      onclick={toggleDetail}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <rect
          x="2"
          y="3"
          width="12"
          height="10"
          rx="1.5"
          fill="none"
          stroke="currentColor"
          stroke-width="1.4"
        />
        <path d="M10 3v10" stroke="currentColor" stroke-width="1.4" />
      </svg>
    </button>
  {/if}
  <button
    class="icon"
    title={withHint(t("toolbar.shortcuts"), "shortcuts")}
    aria-label={t("toolbar.shortcuts")}
    onclick={openShortcuts}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <rect
        x="1.5"
        y="4"
        width="13"
        height="8"
        rx="1.5"
        fill="none"
        stroke="currentColor"
        stroke-width="1.4"
      />
      <path
        d="M4 7h1M7 7h1M10 7h2M5 10h6"
        stroke="currentColor"
        stroke-width="1.3"
        stroke-linecap="round"
      />
    </svg>
  </button>
  <SplitButton
    label={t("toolbar.settings")}
    title={withHint(t("toolbar.settings.title"), "settings")}
    icon={gearIcon}
    onclick={() => openSettings()}
  />
  <ProgressBar {progress} />
</header>

<style>
  .toolbar {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--toolbar-h, 48px);
    padding: 0 12px;
    background: var(--bar-toolbar, var(--surface-1));
    border-bottom: 1px solid var(--border-strong);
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
  .icon {
    display: grid;
    place-items: center;
    width: var(--ctl-h, 30px);
    height: var(--ctl-h, 30px);
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .icon svg {
    width: calc(var(--ctl-h, 30px) * 0.57);
    height: calc(var(--ctl-h, 30px) * 0.57);
  }
  .icon:hover {
    background: var(--hover);
    color: var(--text);
  }
  .icon[aria-pressed="true"] {
    color: var(--accent);
  }
</style>
