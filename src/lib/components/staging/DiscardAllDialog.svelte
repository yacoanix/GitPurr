<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import {
    DISCARD_DELAY_MS,
    canContinueDiscard,
    onlyUntrackedKept,
    remainingDelay,
    type DiscardSummary,
  } from "./discardall";

  interface Props {
    summary: DiscardSummary;
    /** A merge, rebase, cherry-pick or revert is in progress: discarding is refused. */
    inProgress: boolean;
    onconfirm: (includeUntracked: boolean) => void;
    oncancel: () => void;
  }

  let { summary, inProgress, onconfirm, oncancel }: Props = $props();

  let step = $state<1 | 2>(1);
  let includeUntracked = $state(false);
  let startedAt = $state(0);
  let now = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;
  let cancelButton = $state<HTMLButtonElement>();

  const left = $derived(remainingDelay(startedAt, now));
  const ready = $derived(step === 2 && left === 0);
  const progress = $derived(Math.round(((DISCARD_DELAY_MS - left) / DISCARD_DELAY_MS) * 100));

  const canContinue = $derived(canContinueDiscard(summary, includeUntracked));
  const untrackedOnly = $derived(onlyUntrackedKept(summary, includeUntracked));

  const lines = $derived.by(() => {
    const out: string[] = [];
    if (summary.modified > 0) out.push(t("discardAll.modified", { count: summary.modified }));
    if (summary.staged > 0) out.push(t("discardAll.staged", { count: summary.staged }));
    if (summary.untracked > 0) {
      out.push(
        t(includeUntracked ? "discardAll.untrackedDeleted" : "discardAll.untrackedKept", {
          count: summary.untracked,
        }),
      );
    }
    return out;
  });

  function next(): void {
    startedAt = Date.now();
    now = startedAt;
    step = 2;
    timer = setInterval(() => {
      now = Date.now();
      if (remainingDelay(startedAt, now) === 0) clearInterval(timer);
    }, 50);
  }

  onMount(() => () => clearInterval(timer));

  $effect(() => {
    // Focus the safe button on each step.
    void step;
    cancelButton?.focus();
  });

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={oncancel}>
  <div
    class="dialog"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="discard-all-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    {#if step === 1}
      <h3 id="discard-all-title">{t("discardAll.title")}</h3>
      {#if inProgress}
        <p class="warn">{t("discardAll.inProgress")}</p>
      {:else}
        <p>{t("discardAll.intro")}</p>
        <ul>
          {#each lines as line (line)}
            <li>{line}</li>
          {/each}
        </ul>
        {#if summary.untracked > 0}
          <label class="toggle">
            <input type="checkbox" bind:checked={includeUntracked} />
            <span>{t("discardAll.includeUntracked")}</span>
          </label>
        {/if}
        {#if untrackedOnly}
          <p class="hint">{t("discardAll.onlyUntracked")}</p>
        {/if}
      {/if}
      <div class="actions">
        <button class="btn" bind:this={cancelButton} onclick={oncancel}>
          {t("dialog.cancel")}
        </button>
        <button class="btn danger" disabled={inProgress || !canContinue} onclick={next}>
          {t("discardAll.continue")}
        </button>
      </div>
    {:else}
      <h3 id="discard-all-title">{t("discardAll.final.title")}</h3>
      <p class="warn">
        {includeUntracked ? t("discardAll.final.withUntracked") : t("discardAll.final.message")}
      </p>
      <p>{t("discardAll.final.backup")}</p>
      <div class="actions">
        <button class="btn" bind:this={cancelButton} onclick={oncancel}>
          {t("dialog.cancel")}
        </button>
        <button
          class="btn primary danger confirm"
          disabled={!ready}
          style:--progress="{progress}%"
          onclick={() => onconfirm(includeUntracked)}
        >
          <span class="fill" aria-hidden="true"></span>
          <span class="label">
            {ready
              ? t("discardAll.final.confirm")
              : t("discardAll.final.wait", { seconds: Math.ceil(left / 1000) })}
          </span>
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    animation: gp-fade-in 0.12s ease-out;
    position: fixed;
    inset: 0;
    z-index: 200;
    display: grid;
    place-items: center;
    background: rgba(5, 3, 15, 0.55);
  }
  .dialog {
    animation: gp-dialog-in 0.12s ease-out;
    width: min(460px, calc(100vw - 32px));
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 8px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  p {
    margin: 0 0 12px;
    font-size: calc(13px * var(--ui-scale, 1));
    line-height: 1.5;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  p.hint {
    margin-top: -4px;
  }
  p.warn {
    color: var(--status-deleted);
  }
  ul {
    margin: 0 0 12px;
    padding-left: 20px;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--text);
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--text);
    cursor: pointer;
  }
  .toggle input {
    margin: 0;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 6px;
  }
  .btn {
    position: relative;
    overflow: hidden;
    padding: 6px 14px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--hover);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .btn.danger {
    border-color: var(--status-deleted);
    color: var(--status-deleted);
  }
  .btn.primary.danger {
    background: var(--status-deleted);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.primary.danger:hover:not(:disabled) {
    background: var(--status-deleted);
  }
  .confirm .fill {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--progress, 0%);
    background: rgba(255, 255, 255, 0.18);
    pointer-events: none;
  }
  /* Locked step 2: outlined and readable, countdown fills in behind the label. */
  .btn.primary.danger:disabled {
    opacity: 1;
    background: transparent;
    color: var(--status-deleted);
    font-weight: 500;
    cursor: not-allowed;
  }
  .btn.primary.danger:disabled .fill {
    background: color-mix(in srgb, var(--status-deleted) 28%, transparent);
  }
  .confirm .label {
    position: relative;
  }
</style>
