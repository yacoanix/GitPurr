<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { dismissOutdated, firstRun } from "#lib/stores/firstrun.svelte.ts";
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
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border-strong);
    border-left: 3px solid var(--accent);
    background: var(--surface-2);
    color: var(--text);
    font-size: calc(12px * var(--ui-scale, 1));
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
