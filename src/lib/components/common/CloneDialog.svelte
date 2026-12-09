<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { t, type MessageKey } from "$lib/i18n";
  import { cancelClone, cloneRepository, onCloneProgress, type CloneOptions } from "$lib/api/clone";
  import { errorMessage } from "$lib/api/repo";
  import { closeClone } from "$lib/stores/repodialogs.svelte";
  import { openRepo } from "$lib/stores/repos.svelte";
  import { overallPercent } from "$lib/stores/progress.svelte";
  import {
    CLONE_PARENT_KEY,
    cloneErrorMessage,
    cloneProblems,
    deriveFolderName,
    errorKind,
    joinPath,
    loadParent,
    parseCloneUrl,
    parseDepth,
    saveParent,
  } from "./clone";

  let url = $state("");
  let parent = $state(loadParent(CLONE_PARENT_KEY, globalThis.localStorage));
  let name = $state("");
  let nameTouched = false;
  let branch = $state("");
  let depth = $state("");
  let recurse = $state(false);
  let running = $state(false);
  let percent = $state<number | null>(null);
  let phase = $state<string | null>(null);
  let error = $state<string | null>(null);
  let urlInput = $state<HTMLInputElement>();
  let jobId = "";
  let unlisten: (() => void) | undefined;

  const problems = $derived(cloneProblems({ url, parent, name, depth }));
  const ready = $derived(problems.length === 0 && !running);
  const urlBad = $derived(url.trim() !== "" && parseCloneUrl(url) === null);
  const target = $derived(parent.trim() !== "" && name.trim() !== "" ? joinPath(parent, name) : "");

  onMount(() => {
    urlInput?.focus();
    void onCloneProgress((e) => {
      if (e.id !== jobId) return;
      phase = e.phase;
      percent = Math.max(percent ?? 0, overallPercent(e.phase, e.percent));
    }).then((fn) => (unlisten = fn));
  });
  onDestroy(() => unlisten?.());

  function onUrl(): void {
    if (!nameTouched) name = deriveFolderName(url);
  }

  async function browse(): Promise<void> {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") parent = picked;
  }

  async function submit(): Promise<void> {
    if (!ready) return;
    const depthValue = parseDepth(depth);
    const options: CloneOptions = {
      url: url.trim(),
      parent: parent.trim(),
      name: name.trim(),
      branch: branch.trim() || null,
      depth: depthValue === "invalid" ? null : depthValue,
      recurseSubmodules: recurse,
    };
    jobId = `clone-${Date.now()}`;
    running = true;
    percent = null;
    phase = null;
    error = null;
    try {
      const path = await cloneRepository(jobId, options);
      saveParent(CLONE_PARENT_KEY, options.parent, globalThis.localStorage);
      closeClone();
      await openRepo(path);
    } catch (e) {
      // A cancelled clone just returns to the form.
      if (errorKind(e) !== "cancelled") error = cloneErrorMessage(errorKind(e), errorMessage(e));
    } finally {
      running = false;
    }
  }

  async function cancel(): Promise<void> {
    if (running) {
      try {
        await cancelClone(jobId);
      } catch {
        // The clone promise reports the outcome.
      }
      return;
    }
    closeClone();
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void cancel();
    } else if (event.key === "Enter" && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => !running && closeClone()}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="clone-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="clone-title">{t("clone.title")}</h3>

    <label class="field">
      <span>{t("clone.url")}</span>
      <input
        bind:this={urlInput}
        bind:value={url}
        oninput={onUrl}
        class:invalid={urlBad}
        disabled={running}
        placeholder="https://github.com/user/repo.git"
        spellcheck="false"
        autocomplete="off"
      />
    </label>
    <p class="status" class:error={urlBad}>
      {urlBad ? t("clone.url.invalid") : t("clone.url.hint")}
    </p>

    <label class="field">
      <span>{t("clone.parent")}</span>
      <div class="row">
        <input bind:value={parent} disabled={running} spellcheck="false" autocomplete="off" />
        <button class="btn" type="button" disabled={running} onclick={() => void browse()}>
          {t("worktree.browse")}
        </button>
      </div>
    </label>

    <label class="field">
      <span>{t("clone.name")}</span>
      <input
        bind:value={name}
        oninput={() => (nameTouched = true)}
        disabled={running}
        spellcheck="false"
        autocomplete="off"
      />
    </label>
    {#if target}<p class="status">{t("clone.target", { path: target })}</p>{/if}

    <div class="grid">
      <label class="field">
        <span>{t("clone.branch")}</span>
        <input
          bind:value={branch}
          disabled={running}
          placeholder={t("clone.branch.placeholder")}
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <label class="field">
        <span>{t("clone.depth")}</span>
        <input
          bind:value={depth}
          class:invalid={problems.includes("depth")}
          disabled={running}
          placeholder={t("clone.depth.placeholder")}
          inputmode="numeric"
          autocomplete="off"
        />
      </label>
    </div>

    <label class="check">
      <input type="checkbox" bind:checked={recurse} disabled={running} />
      <span>{t("clone.recurse")}</span>
    </label>

    {#if running}
      <div class="progress" aria-live="polite">
        <div
          class="bar"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={percent ?? undefined}
        >
          <div
            class="fill"
            class:indeterminate={percent === null}
            style:width={percent === null ? undefined : `${percent}%`}
          ></div>
        </div>
        <span class="phase">
          {phase ? t(`progress.${phase}` as MessageKey) : t("clone.starting")}
          {percent !== null ? `· ${percent}%` : ""}
        </span>
      </div>
    {/if}
    {#if error}<p class="failure" role="alert">{error}</p>{/if}
    <p class="note">{t("clone.credentials")}</p>

    <div class="actions">
      <button class="btn" onclick={() => void cancel()}>
        {running ? t("clone.cancel") : t("dialog.cancel")}
      </button>
      <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
        {t("clone.confirm")}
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
    width: min(520px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    overflow-y: auto;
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
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
    margin-top: 6px;
  }
  input:not([type="checkbox"]) {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
  input.invalid {
    border-color: var(--status-deleted);
  }
  input:disabled {
    opacity: 0.6;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .status {
    min-height: 16px;
    margin: 2px 0 6px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
    overflow-wrap: anywhere;
  }
  .status.error,
  .failure {
    color: var(--status-deleted);
  }
  .failure {
    margin: 8px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    overflow-wrap: anywhere;
  }
  .note {
    margin: 10px 0 0;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .progress {
    margin-top: 12px;
  }
  .bar {
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--border);
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.15s ease;
  }
  .fill.indeterminate {
    width: 30%;
    animation: clone-slide 1.1s ease-in-out infinite;
  }
  @keyframes clone-slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  .phase {
    display: block;
    margin-top: 4px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 14px;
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
