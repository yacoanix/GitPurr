<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { appInfo, type AppInfo } from "#lib/api/app.ts";

  import { activeTab } from "#lib/stores/repos.svelte.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { headBadges } from "./toolbar";
  import Spinner from "#lib/components/common/Spinner.svelte";
  import { busyState, summarizeBusy } from "#lib/stores/busy.svelte.ts";

  let info = $state<AppInfo | null>(null);
  const tab = $derived(activeTab());
  const branchLabel = $derived.by(() => {
    if (!tab) return null;
    if (tab.info.isDetached)
      return t("status.detached", { sha: (tab.info.headSha ?? "").slice(0, 7) });
    return tab.info.head;
  });

  const badges = $derived(headBadges(tab?.refs ?? null));
  const opKind = $derived(tab ? getRepoOps(tab.id).state.kind : "none");

  // Clock that only ticks while something is running, to time the "still working" hint.
  let now = $state(Date.now());
  $effect(() => {
    if (busyState.entries.length === 0) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(timer);
  });
  const busy = $derived(summarizeBusy(busyState.entries, now, tab?.id ?? null));
  const busyText = $derived.by(() => {
    if (!busy) return "";
    if (!busy.slow) return busy.label;
    const seconds = Math.floor((now - busy.startedAt) / 1000);
    return t("busy.stillWorking", { label: busy.label, seconds });
  });

  onMount(async () => {
    try {
      info = await appInfo();
    } catch {
      info = null;
    }
  });
</script>

<footer class="statusbar">
  <span class="name">{info?.name ?? t("app.name")}</span>
  {#if tab}
    <span class="path" title={tab.info.path}>{tab.info.path}</span>
    <span class="branch">⎇ {branchLabel}</span>
    {#if badges.hasUpstream}
      <span class="sync" title={t("status.sync", { ahead: badges.ahead, behind: badges.behind })}>
        <span class="ahead">↑{badges.ahead}</span>
        <span class="behind">↓{badges.behind}</span>
      </span>
    {/if}
    {#if opKind !== "none"}
      <span class="op" role="status">{t(`status.op.${opKind}`)}</span>
    {/if}
  {:else}
    <span>{t("status.noRepo")}</span>
  {/if}
  <span class="spacer"></span>
  {#if busy}
    <span
      class="busy"
      data-testid="busy-indicator"
      class:slow={busy.slow}
      role="status"
      aria-live="polite"
    >
      <Spinner size={11} label={busy.label} />
      <span class="busy-text">{busyText}</span>
      {#if busy.count > 1}
        <span class="busy-more">{t("busy.more", { count: busy.count - 1 })}</span>
      {/if}
      {#if busy.cancel}
        <button class="busy-cancel" onclick={busy.cancel}>{t("busy.cancel")}</button>
      {/if}
    </span>
  {/if}
  <span>{info ? t("status.version", { version: info.version }) : t("status.loading")}</span>
</footer>

<style>
  .statusbar {
    display: flex;
    align-items: center;
    gap: 12px;
    height: var(--status-h, 24px);
    padding: 0 12px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-muted);
    background: var(--bar-toolbar, var(--surface-1));
    border-top: 1px solid var(--border-strong);
  }
  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .branch {
    color: var(--accent);
    white-space: nowrap;
  }
  .sync {
    display: inline-flex;
    gap: 6px;
    white-space: nowrap;
  }
  .ahead {
    color: var(--lane-4);
  }
  .behind {
    color: var(--lane-3);
  }
  .op {
    padding: 0 8px;
    border-radius: 8px;
    background: var(--status-modified);
    color: var(--bg);
    font-weight: 600;
    white-space: nowrap;
  }
  .busy {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
    white-space: nowrap;
  }
  .busy.slow {
    color: var(--status-modified);
  }
  .busy-more {
    color: var(--text-muted);
  }
  .busy-cancel {
    padding: 0 6px;
    font-size: inherit;
    color: var(--accent);
    background: transparent;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    cursor: pointer;
  }
  .spacer {
    flex: 1;
  }
  .name {
    font-weight: 600;
    color: var(--text);
  }
</style>
