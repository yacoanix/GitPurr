<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { t } from "#lib/i18n/index.ts";
  import {
    defaultBranchName,
    initRepository,
    listInitTemplates,
    type InitTemplate,
  } from "#lib/api/clone.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { closeNewRepo } from "#lib/stores/repodialogs.svelte.ts";
  import { openRepo } from "#lib/stores/repos.svelte.ts";
  import { INIT_PARENT_KEY, loadParent, newRepoReady, parentOf, saveParent } from "./clone";

  let dir = $state(loadParent(INIT_PARENT_KEY, globalThis.localStorage));
  let branch = $state("main");
  let template = $state("");
  let readme = $state(false);
  let initialCommit = $state(false);
  let templates = $state<InitTemplate[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let dirInput = $state<HTMLInputElement>();

  const ready = $derived(newRepoReady(dir, branch) && !busy);

  onMount(() => {
    dirInput?.focus();
    void defaultBranchName()
      .then((b) => (branch = b))
      .catch(() => {});
    void listInitTemplates()
      .then((list) => (templates = list))
      .catch(() => {});
  });

  async function browse(): Promise<void> {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") dir = picked;
  }

  async function submit(): Promise<void> {
    if (!ready) return;
    busy = true;
    error = null;
    try {
      const path = await initRepository({
        dir: dir.trim(),
        branch: branch.trim(),
        gitignore: template || null,
        readme,
        initialCommit,
      });
      saveParent(INIT_PARENT_KEY, parentOf(path), globalThis.localStorage);
      closeNewRepo();
      await openRepo(path);
    } catch (e) {
      error = t("newrepo.error", { message: errorMessage(e) });
    } finally {
      busy = false;
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeNewRepo();
    } else if (event.key === "Enter" && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={closeNewRepo}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="newrepo-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="newrepo-title">{t("newrepo.title")}</h3>

    <label class="field">
      <span>{t("newrepo.folder")}</span>
      <div class="row">
        <input
          bind:this={dirInput}
          bind:value={dir}
          placeholder={t("newrepo.folder.placeholder")}
          spellcheck="false"
          autocomplete="off"
        />
        <button class="btn" type="button" onclick={() => void browse()}>
          {t("worktree.browse")}
        </button>
      </div>
    </label>
    <p class="status">{t("newrepo.folder.hint")}</p>

    <div class="grid">
      <label class="field">
        <span>{t("newrepo.branch")}</span>
        <input bind:value={branch} spellcheck="false" autocomplete="off" />
      </label>
      <label class="field">
        <span>{t("newrepo.gitignore")}</span>
        <select bind:value={template}>
          <option value="">{t("newrepo.gitignore.none")}</option>
          {#each templates as tpl (tpl.id)}
            <option value={tpl.id}>{tpl.name}</option>
          {/each}
        </select>
      </label>
    </div>

    <label class="check">
      <input type="checkbox" bind:checked={readme} />
      <span>{t("newrepo.readme")}</span>
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={initialCommit} />
      <span>{t("newrepo.commit")}</span>
    </label>

    {#if error}<p class="failure" role="alert">{error}</p>{/if}

    <div class="actions">
      <button class="btn" onclick={closeNewRepo}>{t("dialog.cancel")}</button>
      <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
        {t("newrepo.confirm")}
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
    width: min(500px, calc(100vw - 32px));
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
  input:not([type="checkbox"]),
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
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .status {
    margin: 2px 0 4px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .failure {
    margin: 10px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-deleted);
    overflow-wrap: anywhere;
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
