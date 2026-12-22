<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import type { ChoiceConfig } from "./choice";

  interface Props {
    config: ChoiceConfig;
    onchoose: (id: string | null) => void;
  }

  let { config, onchoose }: Props = $props();

  let cancelButton = $state<HTMLButtonElement>();

  $effect(() => {
    cancelButton?.focus();
  });

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onchoose(null);
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => onchoose(null)}>
  <div
    class="dialog"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="choice-title"
    aria-describedby="choice-message"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="choice-title">{config.title}</h3>
    <p id="choice-message">{config.message}</p>
    <div class="actions">
      <button class="btn" bind:this={cancelButton} onclick={() => onchoose(null)}>
        {t("dialog.cancel")}
      </button>
      {#each config.choices as choice (choice.id)}
        <button
          class="btn"
          class:primary={choice.primary}
          class:danger={choice.danger}
          onclick={() => onchoose(choice.id)}
        >
          {choice.label}
        </button>
      {/each}
    </div>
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
    width: min(480px, calc(100vw - 32px));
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
    flex-wrap: wrap;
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
  .btn.danger {
    border-color: var(--status-deleted);
    color: var(--status-deleted);
  }
  .btn.primary.danger {
    background: var(--status-deleted);
    color: var(--accent-contrast);
  }
</style>
