<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { t } from "#lib/i18n/index.ts";
  import { createValidator, IDLE_VALIDATION, type ValidationState } from "./validation";
  import {
    defaultPath,
    suggestPath,
    worktreeReady,
    type WorktreeConfig,
    type WorktreeResult,
  } from "./worktree";

  interface Props {
    config: WorktreeConfig;
    onsubmit: (result: WorktreeResult) => void;
    oncancel: () => void;
  }

  let { config, onsubmit, oncancel }: Props = $props();

  let mode = $state<"new" | "existing">("new");
  let name = $state("");
  let start = $state("");
  let existing = $state(untrack(() => config.branches[0] ?? ""));
  let dir = $state("");
  /** The user typed or picked the folder: stop following the branch name. */
  let dirTouched = false;
  let validation = $state<ValidationState>(IDLE_VALIDATION);
  let nameInput = $state<HTMLInputElement>();

  const validator = untrack(() => createValidator(config.validate, (s) => (validation = s)));
  onDestroy(() => validator.cancel());

  $effect(() => {
    nameInput?.focus();
  });

  const branchForFolder = $derived(mode === "new" ? name : existing);

  $effect(() => {
    const branch = branchForFolder;
    if (!dirTouched && branch.trim() !== "") dir = defaultPath(config.repoPath, branch);
  });

  const ready = $derived(worktreeReady(mode, dir, name, existing, validation.status === "valid"));

  function onName(): void {
    validator.input(name);
  }

  async function browse(): Promise<void> {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked !== "string") return;
    dir = suggestPath(picked, branchForFolder);
    dirTouched = true;
  }

  function submit(): void {
    if (!ready) return;
    onsubmit({
      dir: dir.trim(),
      branch:
        mode === "new"
          ? { kind: "new", name: name.trim(), start: start.trim() || null }
          : { kind: "existing", name: existing },
    });
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      oncancel();
    } else if (event.key === "Enter") {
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
    aria-labelledby="worktree-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="worktree-title">{t("worktree.add.title")}</h3>

    <div class="modes" role="radiogroup" aria-label={t("worktree.branch")}>
      <label>
        <input type="radio" bind:group={mode} value="new" />
        <span>{t("worktree.mode.new")}</span>
      </label>
      <label class:disabled={config.branches.length === 0}>
        <input
          type="radio"
          bind:group={mode}
          value="existing"
          disabled={config.branches.length === 0}
        />
        <span>{t("worktree.mode.existing")}</span>
      </label>
    </div>

    {#if mode === "new"}
      <label class="field">
        <span>{t("prompt.branchName")}</span>
        <input
          bind:value={name}
          bind:this={nameInput}
          oninput={onName}
          class:invalid={validation.status === "invalid" && validation.message !== null}
          placeholder="feature/my-branch"
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <p class="status" class:error={validation.status === "invalid"} aria-live="polite">
        {#if validation.status === "checking"}
          {t("prompt.checking")}
        {:else if validation.status === "invalid" && validation.message}
          {validation.message}
        {/if}
      </p>
      <label class="field">
        <span>{t("worktree.start")}</span>
        <input bind:value={start} placeholder="HEAD" spellcheck="false" autocomplete="off" />
      </label>
    {:else}
      <label class="field">
        <span>{t("worktree.existingBranch")}</span>
        <select bind:value={existing}>
          {#each config.branches as branch (branch)}
            <option value={branch}>{branch}</option>
          {/each}
        </select>
      </label>
    {/if}

    <label class="field">
      <span>{t("worktree.folder")}</span>
      <div class="row">
        <input
          bind:value={dir}
          oninput={() => (dirTouched = true)}
          spellcheck="false"
          autocomplete="off"
        />
        <button class="btn" type="button" onclick={() => void browse()}>
          {t("worktree.browse")}
        </button>
      </div>
    </label>

    <div class="actions">
      <button class="btn" onclick={oncancel}>{t("dialog.cancel")}</button>
      <button class="btn primary" disabled={!ready} onclick={submit}>
        {t("worktree.add.confirm")}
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
    width: min(480px, calc(100vw - 32px));
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 10px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .modes {
    display: flex;
    gap: 16px;
    margin-bottom: 10px;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .modes label {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }
  .modes label.disabled {
    opacity: 0.5;
    cursor: default;
  }
  .field {
    display: block;
    margin-bottom: 4px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .field > span {
    display: block;
    margin-bottom: 4px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  input:not([type="radio"]),
  select {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  input:focus,
  select:focus {
    outline: none;
    border-color: var(--accent);
  }
  input.invalid {
    border-color: var(--status-deleted);
  }
  .status {
    min-height: 18px;
    margin: 2px 0 6px;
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
    margin-top: 12px;
  }
  .btn {
    flex-shrink: 0;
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
