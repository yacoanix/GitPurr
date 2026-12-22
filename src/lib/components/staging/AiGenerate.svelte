<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { providerNameKey } from "#lib/stores/ai.ts";
  import { getRepoAi } from "#lib/stores/ai.svelte.ts";
  import { openSettings } from "#lib/stores/settings.svelte.ts";

  let { path }: { path: string } = $props();

  const ai = $derived(getRepoAi(path));
  const block = $derived(ai.block());
  // Off and unconfigured states stay clickable: they lead to the settings.
  const leadsToSettings = $derived(block === "off" || block === "noProvider");
  const blocked = $derived(block !== null && !leadsToSettings);
  const tooltip = $derived(
    block === "off"
      ? t("ai.tooltip.off")
      : block === "noProvider"
        ? t("ai.tooltip.noProvider")
        : block === "nothingStaged"
          ? t("ai.tooltip.nothingStaged")
          : t("ai.tooltip.ready"),
  );
  const cloudName = $derived(ai.confirmingCloud ? t(providerNameKey(ai.confirmingCloud)) : "");

  function onGenerate(): void {
    if (blocked) return;
    if (leadsToSettings) openSettings("ai");
    else void ai.start();
  }
</script>

<div class="ai">
  {#if ai.generating}
    <div class="row">
      <span class="spinner" aria-hidden="true"></span>
      <span class="status" role="status">{t("ai.generating")}</span>
      <button type="button" class="link" onclick={() => void ai.cancel()}>
        {t("ai.cancel")}
      </button>
    </div>
  {:else}
    <div class="row">
      <button
        type="button"
        class="generate"
        class:muted={block !== null}
        aria-disabled={block !== null}
        title={tooltip}
        onclick={onGenerate}
      >
        <span aria-hidden="true">✨</span>
        {t("ai.generate")}
      </button>
    </div>
  {/if}

  {#if ai.confirmingCloud}
    <div
      class="notice"
      role="alertdialog"
      aria-label={t("ai.cloud.title", { provider: cloudName })}
    >
      <strong>{t("ai.cloud.title", { provider: cloudName })}</strong>
      <p>{t("ai.cloud.body", { provider: cloudName })}</p>
      <div class="buttons">
        <button type="button" class="primary" onclick={() => void ai.acceptCloud()}>
          {t("ai.cloud.accept")}
        </button>
        <button type="button" onclick={() => ai.declineCloud()}>{t("ai.cloud.decline")}</button>
      </div>
    </div>
  {/if}

  {#if ai.pendingReplace}
    <div class="notice" role="alertdialog" aria-label={t("ai.replace.title")}>
      <strong>{t("ai.replace.title")}</strong>
      <p class="preview">{ai.pendingReplace.summary}</p>
      <div class="buttons">
        <button type="button" class="primary" onclick={() => ai.replace()}>
          {t("ai.replace.accept")}
        </button>
        <button type="button" onclick={() => ai.keepMine()}>{t("ai.replace.keep")}</button>
      </div>
    </div>
  {/if}

  {#if ai.summarized && !ai.pendingReplace && !ai.generating}
    <p class="hint">{t("ai.summarized")}</p>
  {/if}

  {#if ai.error}
    <div class="error" role="alert">
      <div class="error-head">
        <strong>{t(ai.error.key)}</strong>
        <button
          type="button"
          class="dismiss"
          aria-label={t("error.dismiss")}
          title={t("error.dismiss")}
          onclick={() => ai.dismissError()}
        >
          ×
        </button>
      </div>
      {#if ai.error.detail}<pre>{ai.error.detail}</pre>{/if}
    </div>
  {/if}
</div>

<style>
  .ai {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .generate {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .generate:hover:not(:disabled) {
    background: var(--hover);
  }
  .generate.muted {
    color: var(--text-muted);
  }
  .generate:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .status {
    font-size: calc(12.5px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .spinner {
    width: 14px;
    height: 14px;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: ai-spin 0.8s linear infinite;
  }
  @keyframes ai-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .link {
    padding: 2px 6px;
    border: none;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .hint {
    margin: 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .notice {
    padding: 8px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    font-size: calc(12.5px * var(--ui-scale, 1));
  }
  .notice p {
    margin: 4px 0 8px;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .preview {
    font-style: italic;
  }
  .buttons {
    display: flex;
    gap: 8px;
  }
  .buttons button {
    padding: 4px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .buttons button:hover {
    background: var(--hover);
  }
  .buttons .primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
  }
  .buttons .primary:hover {
    background: var(--accent-hover);
  }
  .error {
    padding: 8px 10px;
    border: 1px solid var(--status-deleted);
    border-radius: 6px;
    background: var(--diff-del-bg);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .error-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--diff-del-fg);
  }
  .error pre {
    margin: 6px 0 0;
    max-height: 120px;
    overflow: auto;
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(11.5px * var(--ui-scale, 1));
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .dismiss {
    width: 20px;
    height: 20px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    font-size: calc(16px * var(--ui-scale, 1));
    line-height: 1;
    cursor: pointer;
  }
  .dismiss:hover {
    background: var(--hover);
  }
</style>
