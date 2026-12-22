<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "#lib/i18n/index.ts";

  interface Props {
    open: boolean;
    title: string;
    message: string;
    confirmLabel: string;
    cancelLabel?: string;
    /** Style the confirm button as destructive. */
    danger?: boolean;
    /** Extra content shown under the message (for example a link). */
    extra?: Snippet;
    onconfirm: () => void;
    oncancel: () => void;
  }

  let {
    open,
    title,
    message,
    confirmLabel,
    cancelLabel,
    danger = false,
    extra,
    onconfirm,
    oncancel,
  }: Props = $props();

  let cancelButton = $state<HTMLButtonElement>();

  $effect(() => {
    if (open) cancelButton?.focus();
  });

  function onKeydown(event: KeyboardEvent): void {
    if (!open) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={oncancel}>
    <div
      class="dialog"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="confirm-title"
      aria-describedby="confirm-message"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
    >
      <h3 id="confirm-title">{title}</h3>
      <p id="confirm-message">{message}</p>
      {#if extra}{@render extra()}{/if}
      <div class="actions">
        <button class="btn" bind:this={cancelButton} onclick={oncancel}>
          {cancelLabel ?? t("dialog.cancel")}
        </button>
        <button class="btn primary" class:danger onclick={onconfirm}>{confirmLabel}</button>
      </div>
    </div>
  </div>
{/if}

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
    width: min(420px, calc(100vw - 32px));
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
    margin: 0 0 16px;
    font-size: calc(13px * var(--ui-scale, 1));
    line-height: 1.5;
    color: var(--text-muted);
    overflow-wrap: anywhere;
    white-space: pre-line;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .btn {
    padding: 6px 14px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover {
    background: var(--hover);
  }
  .btn.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.primary:hover {
    background: var(--accent-hover);
  }
  .btn.primary.danger {
    border-color: var(--status-deleted);
    background: var(--status-deleted);
    color: var(--accent-contrast);
  }
</style>
