<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "$lib/i18n";
  import { appInfo, type AppInfo } from "$lib/api/app";

  let info = $state<AppInfo | null>(null);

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
  .name {
    font-weight: 600;
    color: var(--text);
  }
</style>
