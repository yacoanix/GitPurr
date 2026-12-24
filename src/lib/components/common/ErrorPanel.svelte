<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { errorHintKey } from "#lib/stores/neterrors.ts";
  import type { NoticeAction } from "#lib/stores/ops.svelte.ts";

  interface Props {
    title: string;
    message: string;
    /** Error kind from the backend; selects an explanatory hint. */
    kind: string;
    /** Extra button; the panel closes before it runs. */
    action?: NoticeAction;
    ondismiss: () => void;
  }

  let { title, message, kind, action, ondismiss }: Props = $props();

  function runAction(): void {
    const run = action?.run;
    ondismiss();
    run?.();
  }

  const hintKey = $derived(errorHintKey(kind));
  const hint = $derived(hintKey ? t(hintKey) : null);

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      ondismiss();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={ondismiss}>
  <div
    class="panel"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="op-error-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="op-error-title">{title}</h3>
    {#if hint}<p class="hint">{hint}</p>{/if}
    <!-- A keychain message only repeats the hint, untranslated. -->
    {#if kind !== "secretStorage"}<pre>{message}</pre>{/if}
    <div class="actions">
      <button class="btn" onclick={ondismiss}>{t("error.dismiss")}</button>
      {#if action}
        <button class="btn primary" onclick={runAction}>{action.label}</button>
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    animation: gp-fade-in 0.12s ease-out;
    position: fixed;
    inset: 0;
    z-index: 210;
    display: grid;
    place-items: center;
    background: rgba(5, 3, 15, 0.55);
  }
  .panel {
    animation: gp-dialog-in 0.12s ease-out;
    width: min(560px, calc(100vw - 32px));
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-top: 3px solid var(--status-deleted);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 8px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .hint {
    margin: 0 0 10px;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  pre {
    max-height: 260px;
    margin: 0 0 14px;
    padding: 10px 12px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(12px * var(--ui-scale, 1));
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  /* Without the message the buttons still need the room it leaves below itself. */
  .hint + .actions {
    margin-top: 14px;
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
</style>
