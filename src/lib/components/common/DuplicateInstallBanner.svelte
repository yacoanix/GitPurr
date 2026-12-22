<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { dismissInstall, installs, uninstallInstall } from "#lib/stores/installs.svelte.ts";

  const other = $derived(installs.others[0] ?? null);
</script>

{#if other}
  <div class="banner" role="status" data-testid="duplicate-install-banner">
    <span class="dot" aria-hidden="true"></span>
    <div class="body">
      <span>
        {other.version
          ? t("install.duplicate.withVersion", { path: other.path, version: other.version })
          : t("install.duplicate", { path: other.path })}
      </span>
      {#if installs.error}
        <span class="error">{t("install.duplicate.failed", { message: installs.error })}</span>
      {/if}
      <div class="actions">
        <button
          class="primary"
          disabled={installs.busy !== null}
          onclick={() => void uninstallInstall(other.path)}
        >
          {t("install.duplicate.uninstall")}
        </button>
        <button onclick={() => dismissInstall(other.path)}>
          {t("install.duplicate.dismiss")}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .banner {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 14px;
    background: var(--surface-2);
    border-top: 1px solid var(--border-strong);
    border-left: 3px solid var(--accent);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .dot {
    flex-shrink: 0;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .body {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 14px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .error {
    color: var(--text-muted);
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }
  button {
    padding: 2px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: var(--hover);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--bg);
  }
</style>
