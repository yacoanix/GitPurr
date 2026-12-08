<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "$lib/i18n";
  import { appInfo, type AppInfo } from "$lib/api/app";

  import { activeTab } from "$lib/stores/repos.svelte";

  let info = $state<AppInfo | null>(null);
  const tab = $derived(activeTab());
  const branchLabel = $derived.by(() => {
    if (!tab) return null;
    if (tab.info.isDetached)
      return t("status.detached", { sha: (tab.info.headSha ?? "").slice(0, 7) });
    return tab.info.head;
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
  {:else}
    <span>{t("status.noRepo")}</span>
  {/if}
  <span class="spacer"></span>
  <span>{info ? t("status.version", { version: info.version }) : t("status.loading")}</span>
</footer>

<style>
  .statusbar {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 24px;
    padding: 0 12px;
    font-size: 11px;
    color: var(--text-muted);
    background: var(--surface-1);
    border-top: 1px solid var(--border);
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
  .spacer {
    flex: 1;
  }
  .name {
    font-weight: 600;
    color: var(--text);
  }
</style>
