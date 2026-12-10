<script lang="ts">
  import { t } from "$lib/i18n";
  import { dismissOutdated, firstRun } from "$lib/stores/firstrun.svelte";
</script>

<div class="banner" role="status">
  <span>
    {t("git.outdated.message", {
      version: firstRun.check?.version ?? "",
      min: firstRun.check?.minVersion ?? "",
    })}
  </span>
  <button onclick={dismissOutdated}>{t("git.outdated.dismiss")}</button>
</div>

<style>
  .banner {
    position: fixed;
    left: 50%;
    bottom: 16px;
    z-index: 200;
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(640px, calc(100vw - 32px));
    padding: 8px 12px;
    transform: translateX(-50%);
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--text);
    font-size: calc(12px * var(--ui-scale, 1));
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35);
  }
  button {
    flex: none;
    height: 26px;
    padding: 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-3);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
</style>
