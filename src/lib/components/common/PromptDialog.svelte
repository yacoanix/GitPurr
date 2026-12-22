<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { setToggle, type PromptConfig, type PromptResult } from "./prompt";
  import { createValidator, IDLE_VALIDATION, type ValidationState } from "./validation";

  interface Props {
    config: PromptConfig;
    onsubmit: (result: PromptResult) => void;
    oncancel: () => void;
  }

  let { config, onsubmit, oncancel }: Props = $props();

  const initial = untrack(() => config.initial ?? config.options?.[0] ?? "");
  let value = $state(initial);
  let secondary = $state(untrack(() => config.secondaryInitial ?? ""));
  const toggleList = untrack(() => config.toggles ?? []);
  let toggles = $state<Record<string, boolean>>(
    Object.fromEntries(toggleList.map((x) => [x.id, x.initial ?? false])),
  );
  let validation = $state<ValidationState>(IDLE_VALIDATION);
  let input = $state<HTMLInputElement | HTMLSelectElement>();

  const validator = untrack(() =>
    config.validate ? createValidator(config.validate, (s) => (validation = s)) : null,
  );
  onDestroy(() => validator?.cancel());

  $effect(() => {
    input?.focus();
    if (input instanceof HTMLInputElement) input.select();
  });

  // Validate the prefilled value too (e.g. rename).
  $effect(() => {
    if (validator && initial !== "") validator.input(initial);
  });

  const options = $derived(config.options ?? null);
  const mainReady = $derived(
    options
      ? value !== ""
      : validator
        ? validation.status === "valid"
        : config.allowEmpty || value.trim() !== "",
  );
  const canSubmit = $derived(mainReady && (!config.secondaryRequired || secondary.trim() !== ""));

  function oninput(): void {
    validator?.input(value);
  }

  function submit(): void {
    if (!canSubmit) return;
    onsubmit(toggleList.length > 0 ? { value, secondary, toggles } : { value, secondary });
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    } else if (event.key === "Enter" && !(event.target instanceof HTMLTextAreaElement)) {
      event.preventDefault();
      submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={oncancel}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="prompt-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="prompt-title">{config.title}</h3>
    {#if config.hint}<p class="hint">{config.hint}</p>{/if}
    <label class="field">
      <span>{config.label}</span>
      {#if options}
        <select bind:value bind:this={input}>
          {#each options as option (option)}
            <option value={option}>{option}</option>
          {/each}
        </select>
      {:else}
        <input
          bind:value
          bind:this={input}
          {oninput}
          class:invalid={validation.status === "invalid" && validation.message !== null}
          placeholder={config.placeholder}
          spellcheck="false"
          autocomplete="off"
        />
      {/if}
    </label>
    <p class="status" class:error={validation.status === "invalid"} aria-live="polite">
      {#if validation.status === "checking"}
        {t("prompt.checking")}
      {:else if validation.status === "invalid" && validation.message}
        {validation.message}
      {/if}
    </p>
    {#if config.secondaryLabel}
      <label class="field">
        <span>{config.secondaryLabel}</span>
        {#if config.secondarySingleLine}
          <input bind:value={secondary} spellcheck="false" autocomplete="off" />
        {:else}
          <textarea bind:value={secondary} rows="3"></textarea>
        {/if}
      </label>
    {/if}
    {#each toggleList as toggle (toggle.id)}
      <label class="toggle">
        <input
          type="checkbox"
          checked={toggles[toggle.id]}
          onchange={(e) =>
            (toggles = setToggle(toggleList, toggles, toggle.id, e.currentTarget.checked))}
        />
        <span>{toggle.label}</span>
      </label>
    {/each}
    <div class="actions">
      <button class="btn" onclick={oncancel}>{t("dialog.cancel")}</button>
      <button class="btn primary" disabled={!canSubmit} onclick={submit}>
        {config.confirmLabel}
      </button>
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
    width: min(440px, calc(100vw - 32px));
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
  .hint {
    margin: 0 0 10px;
    font-size: calc(12.5px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .field {
    display: block;
    margin-bottom: 4px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .field span {
    display: block;
    margin-bottom: 4px;
  }
  input,
  select,
  textarea {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  textarea {
    resize: vertical;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--text);
    cursor: pointer;
  }
  .toggle input {
    width: auto;
    margin: 0;
  }
  .toggle span {
    margin: 0;
  }
  input:focus,
  select:focus,
  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }
  input.invalid {
    border-color: var(--status-deleted);
  }
  .status {
    min-height: 18px;
    margin: 2px 0 8px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .status.error {
    color: var(--status-deleted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 10px;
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
  .btn:hover:not(:disabled) {
    background: var(--hover);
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
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
