<script lang="ts">
  import { t } from "$lib/i18n";
  import { dismissUpdate, installUpdate, updater } from "$lib/stores/updater.svelte";

  const busy = $derived(updater.phase === "downloading" || updater.phase === "installing");
  const visible = $derived(updater.version !== null || busy);
</script>

{#if visible}
  <div class="banner" role="status">
    <span class="dot" aria-hidden="true"></span>
    <div class="body">
      {#if updater.phase === "installing"}
        <span>{t("update.installing")}</span>
      {:else if updater.phase === "downloading"}
        <span>
          {updater.percent === null
            ? t("update.downloadingUnknown")
            : t("update.downloading", { percent: updater.percent })}
        </span>
        <div class="track">
          <div
            class="fill"
            class:indeterminate={updater.percent === null}
            style:width="{updater.percent ?? 100}%"
          ></div>
        </div>
      {:else}
        <span>{t("update.available", { version: updater.version ?? "" })}</span>
        {#if updater.needsAdmin}
          <span class="note">{t("update.needsAdmin")}</span>
        {/if}
        {#if updater.error}
          <span class="error">{t("update.installFailed", { message: updater.error })}</span>
        {/if}
        <div class="actions">
          <button class="primary" onclick={() => void installUpdate()}>
            {t("update.install")}
          </button>
          <button onclick={dismissUpdate}>{t("update.later")}</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .banner {
    position: fixed;
    left: 16px;
    bottom: 40px;
    z-index: 100;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    max-width: 420px;
    padding: 10px 14px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-left: 3px solid var(--accent);
    border-radius: 8px;
    box-shadow: var(--shadow);
    font-size: calc(13px * var(--ui-scale, 1));
    animation: slide-in 0.18s ease-out;
  }
  .dot {
    flex-shrink: 0;
    width: 8px;
    height: 8px;
    margin-top: 5px;
    border-radius: 50%;
    background: var(--accent);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .note {
    color: var(--text-muted);
  }
  .error {
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  button {
    padding: 4px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button:hover {
    background: var(--hover);
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--bg);
  }
  .track {
    width: 240px;
    height: 4px;
    border-radius: 2px;
    background: var(--border-strong);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.15s ease;
  }
  .fill.indeterminate {
    opacity: 0.5;
  }
  @keyframes slide-in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
