<script lang="ts">
  import { onMount } from "svelte";
  import { listCleanupCandidates, type CleanupList, type DeleteResult } from "#lib/api/ops.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { formatDate } from "#lib/components/graph/format.ts";
  import { i18n, t } from "#lib/i18n/index.ts";
  import { closeCleanup } from "#lib/stores/cleanup.svelte.ts";
  import { askConfirm, dialogs } from "#lib/stores/dialogs.svelte.ts";
  import { getRepoOps, toOpError } from "#lib/stores/ops.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import {
    defaultSelection,
    deletionRequest,
    recoveryText,
    selectAllState,
    splitResults,
    toggleAll,
    toggleOne,
    unmergedSelected,
  } from "./cleanup";

  interface Props {
    path: string;
  }
  let { path }: Props = $props();

  let list = $state.raw<CleanupList | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let selected = $state.raw<ReadonlySet<string>>(new Set());
  let results = $state.raw<DeleteResult[] | null>(null);
  let deleting = $state(false);
  let copied = $state<string | null>(null);
  let dialog = $state<HTMLDivElement>();
  let generation = 0;

  const candidates = $derived(list?.candidates ?? []);
  const all = $derived(selectAllState(candidates, selected));
  const count = $derived(deletionRequest(candidates, selected).length);
  const risky = $derived(candidates.some((c) => c.status === "gone"));
  const outcome = $derived(results ? splitResults(results) : null);
  const locked = $derived(getRepoOps(path).locked);

  async function load(base: string | null): Promise<void> {
    const request = ++generation;
    loading = true;
    error = null;
    try {
      const next = await listCleanupCandidates(path, base);
      if (request !== generation) return;
      list = next;
      selected = defaultSelection(next.candidates);
    } catch (e) {
      if (request !== generation) return;
      const failure = toOpError(e);
      error = failure.message || errorMessage(e);
      selected = new Set();
    } finally {
      if (request === generation) loading = false;
    }
  }

  onMount(() => {
    dialog?.focus();
    void load(null);
  });

  async function remove(): Promise<void> {
    if (!list || count === 0 || deleting) return;
    const base = list.base;
    const request = deletionRequest(candidates, selected);
    const unmerged = unmergedSelected(candidates, selected);
    if (unmerged.length > 0) {
      const names = unmerged.slice(0, 5).map((c) => c.name);
      if (unmerged.length > names.length) names.push("…");
      const ok = await askConfirm({
        title: t("cleanup.force.title"),
        message: t("cleanup.force.message", {
          n: unmerged.length,
          base,
          names: names.join(", "),
        }),
        confirmLabel: t("cleanup.force.confirm"),
        danger: true,
      });
      if (!ok) return;
    }
    deleting = true;
    results = await getRepoOps(path).deleteBranches(base, request);
    deleting = false;
    // The call itself failed: the error panel explains it, this dialog gets out of the way.
    if (results === null) closeCleanup();
  }

  async function copy(key: string, text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      copied = key;
    } catch {
      copied = null;
    }
  }

  function close(): void {
    if (!deleting) closeCleanup();
  }

  function onKeydown(event: KeyboardEvent): void {
    // The confirmation on top of this dialog handles its own keys.
    if (event.key !== "Escape" || event.defaultPrevented || dialogs.confirm) return;
    event.preventDefault();
    event.stopPropagation();
    close();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={close}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="cleanup-title"
    tabindex="-1"
    bind:this={dialog}
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="cleanup-title">{t("cleanup.title")}</h3>

    {#if outcome}
      <div class="scroll" data-testid="cleanup-results">
        {#if outcome.failed.length > 0}
          <h4 class="bad">{t("cleanup.failed", { n: outcome.failed.length })}</h4>
          <ul>
            {#each outcome.failed as r (r.name)}
              <li class="result">
                <span class="name">{r.name}</span>
                <span class="reason">
                  {#if r.failure?.kind === "git"}
                    {r.failure.message}
                  {:else if r.failure}
                    {t(`cleanup.failure.${r.failure.kind}`)}
                  {/if}
                </span>
              </li>
            {/each}
          </ul>
        {/if}
        {#if outcome.deleted.length > 0}
          <h4>{t("cleanup.deleted", { n: outcome.deleted.length })}</h4>
          <p class="hint">{t("cleanup.recover")}</p>
          <ul>
            {#each outcome.deleted as r (r.name)}
              <li class="result">
                <span class="name">{r.name}</span>
                <code title={r.sha}>{r.sha.slice(0, 10)}</code>
                <button
                  class="btn small"
                  aria-label={t("cleanup.copySha", { name: r.name })}
                  onclick={() => void copy(r.name, r.sha)}
                >
                  {copied === r.name ? t("cleanup.copied") : t("cleanup.copy")}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
      <div class="actions">
        {#if outcome.deleted.length > 1}
          <button class="btn" onclick={() => void copy("", recoveryText(outcome.deleted))}>
            {copied === "" ? t("cleanup.copied") : t("cleanup.copyAll")}
          </button>
        {/if}
        <button class="btn primary" onclick={close}>{t("cleanup.close")}</button>
      </div>
    {:else}
      {#if list && list.bases.length > 0}
        <label class="base">
          <span>{t("cleanup.base")}</span>
          <select
            value={list.base}
            disabled={loading || deleting}
            onchange={(e) => void load(e.currentTarget.value)}
          >
            {#if !list.bases.includes(list.base)}
              <option value={list.base}>{list.base}</option>
            {/if}
            {#each list.bases as base (base)}
              <option value={base}>{base}</option>
            {/each}
          </select>
        </label>
      {/if}

      {#if loading}
        <p class="state" role="status">{t("cleanup.loading")}</p>
      {:else if error}
        <p class="state bad" role="alert">{error}</p>
        <button class="btn retry" onclick={() => void load(list?.base ?? null)}>
          {t("cleanup.retry")}
        </button>
      {:else if candidates.length === 0}
        <p class="state">{t("cleanup.empty", { base: list?.base ?? "" })}</p>
      {:else}
        {#if risky}
          <p class="warning">{t("cleanup.warning")}</p>
        {/if}
        <label class="all">
          <input
            type="checkbox"
            checked={all === "all"}
            indeterminate={all === "some"}
            disabled={deleting}
            onchange={() => (selected = toggleAll(candidates, selected))}
          />
          <span>{t("cleanup.selectAll")}</span>
          <span class="tally">
            {t("cleanup.selected", { n: count, total: candidates.length })}
          </span>
        </label>
        <ul class="scroll">
          {#each candidates as branch (branch.name)}
            <li>
              <label class="row" data-testid="cleanup-row">
                <input
                  type="checkbox"
                  checked={selected.has(branch.name)}
                  disabled={deleting}
                  onchange={() => (selected = toggleOne(selected, branch.name))}
                />
                <span class="main">
                  <span class="name" title={branch.name}>{branch.name}</span>
                  <span class="summary" title={branch.summary}>{branch.summary}</span>
                </span>
                {#if branch.unmerged > 0}
                  <span class="count">{t("cleanup.unmerged", { n: branch.unmerged })}</span>
                {/if}
                <span class="badge {branch.status}">{t(`cleanup.status.${branch.status}`)}</span>
                <span class="date">
                  {formatDate(branch.lastCommitTime, Date.now(), i18n.locale, t, prefs.dateFormat)}
                </span>
              </label>
            </li>
          {/each}
        </ul>
      {/if}

      <p class="hint">{t("cleanup.local")}</p>
      <div class="actions">
        <button class="btn" disabled={deleting} onclick={close}>{t("dialog.cancel")}</button>
        <button
          class="btn primary danger"
          disabled={loading || deleting || locked || count === 0}
          onclick={() => void remove()}
        >
          {deleting ? t("cleanup.deleting") : t("cleanup.delete", { n: count })}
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
    z-index: 190;
    display: grid;
    place-items: center;
    background: rgba(5, 3, 15, 0.55);
  }
  .dialog {
    animation: gp-dialog-in 0.12s ease-out;
    display: flex;
    flex-direction: column;
    width: min(640px, calc(100vw - 32px));
    max-height: calc(100vh - 64px);
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .dialog:focus {
    outline: none;
  }
  h3 {
    margin: 0 0 10px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  h4 {
    margin: 8px 0 4px;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .base {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
    color: var(--text-muted);
  }
  select {
    flex: 1;
    min-width: 0;
    padding: 5px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }
  .state {
    margin: 18px 0;
    text-align: center;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .bad {
    color: var(--status-deleted);
  }
  .retry {
    align-self: center;
  }
  .warning {
    margin: 0 0 10px;
    padding: 8px 10px;
    border: 1px solid var(--status-modified);
    border-radius: 6px;
    line-height: 1.45;
  }
  .all {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 9px;
  }
  .tally {
    margin-left: auto;
    color: var(--text-muted);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  ul.scroll {
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }
  .row,
  .result {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 8px;
  }
  .row {
    cursor: pointer;
    /* Keeps long lists cheap to lay out. */
    content-visibility: auto;
    contain-intrinsic-size: auto 42px;
  }
  .row:hover {
    background: var(--hover);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name,
  .summary {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .result .name {
    flex: 1;
    min-width: 0;
  }
  .summary,
  .date,
  .count,
  .reason,
  .hint {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .reason {
    flex: 1.5;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .date,
  .count,
  .badge {
    flex-shrink: 0;
    white-space: nowrap;
  }
  .date {
    min-width: 10.5em;
    text-align: right;
  }
  .badge {
    padding: 0 8px;
    border: 1px solid var(--status-added);
    border-radius: 9px;
    font-size: calc(11px * var(--ui-scale, 1));
    line-height: 17px;
  }
  .badge.gone {
    border-color: var(--status-modified);
  }
  .hint {
    margin: 8px 0 0;
    line-height: 1.45;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 12px;
  }
  .btn {
    padding: 6px 14px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .btn.small {
    padding: 2px 10px;
    font-size: calc(12px * var(--ui-scale, 1));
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
  .btn.primary.danger {
    border-color: var(--status-deleted);
    background: var(--status-deleted);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
