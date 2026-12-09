<script lang="ts">
  import { i18n, t } from "$lib/i18n";
  import { formatAbsolute, formatDate } from "$lib/components/graph/format";
  import { getGraph } from "$lib/stores/graph.svelte";
  import { getHistory } from "$lib/stores/history.svelte";
  import { notify } from "$lib/stores/ops.svelte";
  import { prefs } from "$lib/stores/prefs.svelte";
  import DiffView from "./DiffView.svelte";
  import StatusBadge from "./StatusBadge.svelte";

  let { path }: { path: string } = $props();

  const history = $derived(getHistory(path));
  const now = $derived.by(() => {
    void history.filePath;
    return Date.now();
  });

  /** Loads the next page when the list is scrolled close to its end. */
  function onScroll(event: Event): void {
    const el = event.currentTarget as HTMLElement;
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 120) void history.loadMore();
  }

  async function showInGraph(sha: string): Promise<void> {
    const found = await getGraph(path).selectSha(sha);
    if (found) history.close();
    else notify(t("history.notInGraph"));
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      history.close();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<section class="history" aria-label={t("history.title")}>
  <header>
    <button
      class="icon"
      title={t("history.close")}
      aria-label={t("history.close")}
      onclick={() => history.close()}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M10 3L5 8l5 5"
          stroke="currentColor"
          stroke-width="1.7"
          fill="none"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </button>
    <span class="title">{t("history.heading", { path: history.filePath })}</span>
    {#if history.startSha}
      <span class="from">{t("history.upTo", { sha: history.startSha.slice(0, 7) })}</span>
    {/if}
  </header>

  <div class="body">
    <div class="list" role="listbox" aria-label={t("history.list")} onscroll={onScroll}>
      {#each history.entries as entry (entry.sha)}
        <div class="item" class:selected={history.selectedSha === entry.sha}>
          <button
            class="entry"
            role="option"
            aria-selected={history.selectedSha === entry.sha}
            title={entry.summary}
            onclick={() => void history.selectEntry(entry.sha)}
            ondblclick={() => void showInGraph(entry.sha)}
          >
            <span class="top">
              <code class="sha">{entry.shortSha}</code>
              {#if entry.status !== "modified"}<StatusBadge status={entry.status} />{/if}
              <span class="summary">{entry.summary}</span>
            </span>
            <span class="meta">
              {entry.authorName} ·
              <span title={formatAbsolute(entry.authorTime, i18n.locale)}>
                {formatDate(entry.authorTime, now, i18n.locale, t, prefs.dateFormat)}
              </span>
            </span>
            {#if entry.oldPath}
              <span class="meta">{entry.oldPath} → {entry.path}</span>
            {/if}
          </button>
          <button
            class="jump"
            title={t("history.showInGraph")}
            aria-label={t("history.showInGraph")}
            onclick={() => void showInGraph(entry.sha)}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <circle cx="8" cy="8" r="2.6" fill="none" stroke="currentColor" stroke-width="1.5" />
              <path
                d="M8 1.5v3M8 11.5v3"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
              />
            </svg>
          </button>
        </div>
      {/each}
      {#if history.listLoading}
        <p class="hint" aria-busy="true">{t("history.loading")}</p>
      {:else if history.listError}
        <p class="hint error">{t("history.error", { message: history.listError })}</p>
      {:else if history.entries.length === 0}
        <p class="hint">{t("history.empty")}</p>
      {:else if history.hasMore}
        <button class="more" onclick={() => void history.loadMore()}>{t("history.more")}</button>
      {/if}
    </div>
    <div class="pane">
      {#if history.entries.length > 0}
        <DiffView {path} source={history} />
      {:else}
        <p class="hint">{history.listLoading ? "" : t("history.noSelection")}</p>
      {/if}
    </div>
  </div>
</section>

<style>
  .history {
    position: absolute;
    inset: 0;
    z-index: 6;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--bg);
  }
  header {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 38px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .icon {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .icon:hover {
    background: var(--hover);
    color: var(--accent);
  }
  .icon svg {
    width: 15px;
    height: 15px;
  }
  .title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .from {
    color: var(--text-faint);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .list {
    flex-shrink: 0;
    width: 340px;
    overflow-y: auto;
    border-right: 1px solid var(--border);
    background: var(--surface-1);
  }
  .item {
    display: flex;
    align-items: stretch;
    border-bottom: 1px solid var(--border);
  }
  .item:hover {
    background: var(--hover);
  }
  .item.selected {
    background: var(--surface-3);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .entry {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 7px 8px 7px 12px;
    border: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    text-align: left;
    cursor: pointer;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .sha {
    flex-shrink: 0;
    color: var(--accent);
    font-family: var(--diff-font, "JetBrains Mono", Consolas, monospace);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .summary {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-faint);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .jump {
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: 28px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
    opacity: 0;
  }
  .item:hover .jump,
  .jump:focus-visible {
    opacity: 1;
  }
  .jump:hover {
    color: var(--accent);
  }
  .jump svg {
    width: 15px;
    height: 15px;
  }
  .hint {
    margin: 0;
    padding: 14px 12px;
    color: var(--text-muted);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .hint.error {
    color: var(--diff-del-fg);
  }
  .more {
    width: 100%;
    padding: 10px;
    border: none;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .more:hover {
    background: var(--hover);
  }
  .pane {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
  }
</style>
