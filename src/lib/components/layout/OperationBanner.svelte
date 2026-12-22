<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { askConfirm } from "#lib/stores/dialogs.svelte.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";

  let { path }: { path: string } = $props();

  const ops = $derived(getRepoOps(path));
  const state = $derived(ops.state);
  const count = $derived(state.conflictedFiles.length);

  const title = $derived.by(() => {
    const head = state.head ?? "HEAD";
    const onto = state.onto ?? "…";
    switch (state.kind) {
      case "merge":
        return t("banner.merge", { onto, head });
      case "rebase":
        return t("banner.rebase", { head, onto });
      case "cherryPick":
        return t("banner.cherryPick", { onto });
      case "revert":
        return t("banner.revert", { onto });
      default:
        return "";
    }
  });

  const summary = $derived(
    count === 0
      ? t("banner.resolved")
      : count === 1
        ? t("banner.conflicts.one")
        : t("banner.conflicts", { count }),
  );

  async function abort(): Promise<void> {
    const ok = await askConfirm({
      title: t("banner.abort.title"),
      message: t("banner.abort.message"),
      confirmLabel: t("banner.abort"),
      danger: true,
    });
    if (ok) await ops.abortOperation();
  }
</script>

{#if ops.inProgress}
  <div class="banner" role="status">
    <span class="icon" aria-hidden="true">!</span>
    <div class="text">
      <strong>{title}</strong>
      <span class="sub" class:ok={count === 0}>{summary}</span>
    </div>
    <div class="buttons">
      <button
        class="btn primary"
        disabled={count > 0 || ops.busy}
        onclick={() => void ops.continueOperation()}
      >
        {t("banner.continue")}
      </button>
      {#if state.kind === "rebase"}
        <button class="btn" disabled={ops.busy} onclick={() => void ops.skipOperation()}>
          {t("banner.skip")}
        </button>
      {/if}
      <button class="btn danger" disabled={ops.busy} onclick={() => void abort()}>
        {t("banner.abort")}
      </button>
    </div>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 14px;
    border-bottom: 1px solid var(--status-modified);
    background: color-mix(in srgb, var(--status-modified) 16%, var(--surface-1));
  }
  .icon {
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--status-modified);
    color: var(--bg);
    font-weight: 700;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .text strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-modified);
  }
  .sub.ok {
    color: var(--status-added);
  }
  .buttons {
    display: flex;
    gap: 6px;
  }
  .btn {
    padding: 4px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--surface-3);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .btn.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .btn.danger {
    color: var(--status-deleted);
  }
</style>
