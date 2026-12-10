<script lang="ts">
  import Loading from "$lib/components/common/Loading.svelte";
  import { i18n, t } from "$lib/i18n";
  import { formatAbsolute, formatDate } from "$lib/components/graph/format";
  import { getGraph } from "$lib/stores/graph.svelte";
  import { getHistory } from "$lib/stores/history.svelte";
  import { notify } from "$lib/stores/ops.svelte";
  import { prefs } from "$lib/stores/prefs.svelte";
  import { isTypingTarget, withHint } from "$lib/stores/shortcuts";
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

  async function copySha(sha: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(sha);
    } catch {
      return;
    }
    notify(t("history.copied"));
  }

  const WIDTH_KEY = "gitpurr.historyListWidth";
  const LIST_MIN = 240;
  const LIST_DEFAULT = 320;

  function loadWidth(): number {
    try {
      const n = Number(localStorage.getItem(WIDTH_KEY));
      return Number.isFinite(n) && n >= LIST_MIN ? n : LIST_DEFAULT;
    } catch {
      return LIST_DEFAULT;
    }
  }

  let bodyWidth = $state(1000);
  let listWidth = $state(loadWidth());
  let dragging = $state(false);
  /** The list keeps at least 240px and leaves at least 360px for the diff. */
  const listShown = $derived(Math.round(Math.max(LIST_MIN, Math.min(listWidth, bodyWidth - 360))));

  function saveWidth(): void {
    try {
      localStorage.setItem(WIDTH_KEY, String(listShown));
    } catch {
      // Not persisted.
    }
  }

  function resizeStart(event: PointerEvent): void {
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = listShown;
    dragging = true;
    const move = (e: PointerEvent) => {
      listWidth = startWidth + (e.clientX - startX);
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", up);
      dragging = false;
      saveWidth();
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", up);
  }

  function resizeKey(event: KeyboardEvent): void {
    const step = event.key === "ArrowLeft" ? -16 : event.key === "ArrowRight" ? 16 : 0;
    if (!step) return;
    event.preventDefault();
    event.stopPropagation();
    listWidth = listShown + step;
    saveWidth();
  }

  let list = $state<HTMLDivElement>();
  let pane = $state<HTMLDivElement>();

  // Keep the selected commit visible while moving with the keyboard.
  $effect(() => {
    const sha = history.selectedSha;
    if (!sha || !list) return;
    list.querySelector(`[data-sha="${sha}"]`)?.scrollIntoView({ block: "nearest" });
  });

  function onKeydown(event: KeyboardEvent): void {
    if (event.defaultPrevented) return;
    if (event.key === "Escape") {
      event.preventDefault();
      history.close();
      return;
    }
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const target = event.target as HTMLElement | null;
    // The diff scrolls with the arrows when it has the focus; text fields keep their own.
    if (isTypingTarget(target) || pane?.contains(target)) return;
    event.preventDefault();
    void history.stepEntry(event.key === "ArrowUp" ? -1 : 1);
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
    <span class="title" title={history.filePath}>
      {t("history.heading", { path: history.filePath })}
    </span>
    {#if history.startSha}
      <span class="from">{t("history.upTo", { sha: history.startSha.slice(0, 7) })}</span>
    {/if}
    <span class="spacer"></span>
    <button
      class="change"
      title={withHint(t("history.changeFile.title"), "fileHistory")}
      onclick={() => void history.openPicker()}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="7" cy="7" r="4.2" fill="none" stroke="currentColor" stroke-width="1.5" />
        <path
          d="M10.2 10.2L14 14"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
        />
      </svg>
      {t("history.changeFile")}
    </button>
  </header>

  <div class="body" class:dragging bind:clientWidth={bodyWidth}>
    <div
      class="list"
      style:width="{listShown}px"
      role="listbox"
      aria-label={t("history.list")}
      bind:this={list}
      onscroll={onScroll}
    >
      {#each history.entries as entry (entry.sha)}
        <div class="item" class:selected={history.selectedSha === entry.sha} data-sha={entry.sha}>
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
              {#if entry.additions > 0 || entry.deletions > 0}
                <span class="counts">
                  <span class="plus">+{entry.additions}</span>
                  <span class="minus">−{entry.deletions}</span>
                </span>
              {/if}
            </span>
            {#if entry.oldPath}
              <span class="meta">{entry.oldPath} → {entry.path}</span>
            {/if}
          </button>
          <button
            class="jump"
            title={t("history.copySha")}
            aria-label={t("history.copySha")}
            onclick={() => void copySha(entry.sha)}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <rect
                x="5.5"
                y="5.5"
                width="8"
                height="8"
                rx="1.5"
                fill="none"
                stroke="currentColor"
                stroke-width="1.4"
              />
              <path
                d="M10.5 3.5v-.5A1.5 1.5 0 0 0 9 1.5H4A1.5 1.5 0 0 0 2.5 3v5A1.5 1.5 0 0 0 4 9.5h.5"
                fill="none"
                stroke="currentColor"
                stroke-width="1.4"
              />
            </svg>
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
        <p class="hint"><Loading text={t("history.loading")} /></p>
      {:else if history.listError}
        <p class="hint error">{t("history.error", { message: history.listError })}</p>
      {:else if history.entries.length === 0}
        <p class="hint">{t("history.empty")}</p>
      {:else if history.hasMore}
        <button class="more" onclick={() => void history.loadMore()}>{t("history.more")}</button>
      {/if}
    </div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="grip"
      role="separator"
      aria-orientation="vertical"
      aria-label={t("history.resize")}
      aria-valuenow={listShown}
      tabindex="0"
      onpointerdown={resizeStart}
      onkeydown={resizeKey}
    ></div>
    <div class="pane" bind:this={pane}>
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
  .spacer {
    flex: 1;
  }
  .change {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .change:hover {
    background: var(--hover);
    color: var(--accent);
  }
  .change svg {
    width: 13px;
    height: 13px;
  }
  .counts {
    margin-left: 6px;
    font-family: var(--diff-font, "JetBrains Mono", Consolas, monospace);
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .plus {
    color: var(--diff-add-fg);
  }
  .minus {
    color: var(--diff-del-fg);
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
    overflow-y: auto;
    background: var(--surface-1);
  }
  .body.dragging {
    cursor: col-resize;
    user-select: none;
  }
  .grip {
    position: relative;
    flex-shrink: 0;
    width: 1px;
    background: var(--border);
    cursor: col-resize;
    touch-action: none;
    outline: none;
  }
  /* Wider invisible hit area around the 1px divider. */
  .grip::before {
    content: "";
    position: absolute;
    inset: 0 -3px;
    z-index: 3;
  }
  .grip:hover,
  .grip:focus-visible,
  .body.dragging .grip {
    background: var(--accent);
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
