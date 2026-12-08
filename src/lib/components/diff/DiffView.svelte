<script lang="ts">
  import { i18n, t } from "$lib/i18n";
  import type { DiffLine } from "$lib/api/diff";
  import { getDetail } from "$lib/stores/detail.svelte";
  import { prefs, savePrefs, type DiffMode } from "$lib/stores/prefs.svelte";
  import { highlightLine, languageFor, MAX_HIGHLIGHT_LINES } from "./highlight";
  import { splitRows, unifiedRows } from "./rows";
  import StatusBadge from "./StatusBadge.svelte";
  import { splitPath } from "./tree";

  /** Fixed row height in px, required for virtualization. */
  const ROW_HEIGHT = 20;
  const VIRTUALIZE_ABOVE = 1000;
  const OVERSCAN = 30;
  const CACHE_LIMIT = 20000;

  let { path }: { path: string } = $props();

  const store = $derived(getDetail(path));
  const diff = $derived(store.diff);
  const change = $derived(store.selectedFileChange);
  const mode = $derived(prefs.diffMode);

  const uRows = $derived(diff && mode === "unified" ? unifiedRows(diff.hunks) : []);
  const sRows = $derived(diff && mode === "split" ? splitRows(diff.hunks) : []);
  const rowCount = $derived(mode === "unified" ? uRows.length : sRows.length);

  const language = $derived(
    diff && rowCount <= MAX_HIGHLIGHT_LINES ? languageFor(diff.path) : null,
  );
  const shownLines = $derived(diff ? diff.hunks.reduce((n, h) => n + h.lines.length, 0) : 0);

  let viewport = $state<HTMLDivElement>();
  let viewHeight = $state(0);
  let scrollTop = $state(0);

  const virtual = $derived(rowCount > VIRTUALIZE_ABOVE);
  const start = $derived(virtual ? Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN) : 0);
  const end = $derived(
    virtual
      ? Math.min(rowCount, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + OVERSCAN)
      : rowCount,
  );
  const uSlice = $derived(uRows.slice(start, end));
  const sSlice = $derived(sRows.slice(start, end));

  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  const cache = new Map<string, string>();
  function html(content: string): string {
    const key = `${language ?? ""}\0${content}`;
    let out = cache.get(key);
    if (out === undefined) {
      if (cache.size > CACHE_LIMIT) cache.clear();
      out = highlightLine(content, language);
      cache.set(key, out);
    }
    return out;
  }

  $effect(() => {
    void diff;
    if (viewport) {
      viewport.scrollTop = 0;
      scrollTop = 0;
    }
  });

  function setMode(next: DiffMode): void {
    prefs.diffMode = next;
    savePrefs();
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      store.closeDiff();
    } else if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      void store.stepFile(event.key === "ArrowUp" ? -1 : 1);
    }
  }

  const fileDiffPath = $derived(splitPath(diff?.path ?? store.selectedFile ?? ""));
  const position = $derived(
    t("diff.fileOf", { index: store.fileIndex + 1, total: store.files.length }),
  );
  const canPrev = $derived(store.fileIndex > 0);
  const canNext = $derived(store.fileIndex >= 0 && store.fileIndex < store.files.length - 1);
  const numberFormat = $derived(new Intl.NumberFormat(i18n.locale));
</script>

<svelte:window onkeydown={onKeydown} />

<!-- highlight.js escapes the text it returns, so the HTML is safe. -->
<!-- eslint-disable svelte/no-at-html-tags -->
<!-- prettier-ignore -->
{#snippet code(content: string)}{@html html(content)}{/snippet}
<!-- eslint-enable svelte/no-at-html-tags -->

{#snippet gutter(no: number | null)}
  <span class="g">{no ?? ""}</span>
{/snippet}

{#snippet cell(line: DiffLine | null, side: "old" | "new")}
  {#if line}
    {@render gutter(side === "old" ? line.oldNo : line.newNo)}
    <!-- prettier-ignore -->
    <span class="c {line.kind}" class:fill={line.kind !== "context"}>{@render code(line.content)}</span>
  {:else}
    <span class="g"></span>
    <span class="c empty"></span>
  {/if}
{/snippet}

<section class="diff" aria-label={t("diff.title")}>
  <header>
    <button
      class="icon"
      title={t("diff.close")}
      aria-label={t("diff.close")}
      onclick={() => store.closeDiff()}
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
    {#if change}<StatusBadge status={change.status} />{/if}
    <span class="file" title={diff?.path}>
      {#if diff?.oldPath}<span class="dir">{diff.oldPath} → </span>{/if}
      <span class="dir">{fileDiffPath.dir}</span><span class="name">{fileDiffPath.name}</span>
    </span>
    {#if change && !change.isBinary}
      <span class="counts">
        <span class="plus">+{numberFormat.format(change.additions)}</span>
        <span class="minus">−{numberFormat.format(change.deletions)}</span>
      </span>
    {/if}
    <span class="spacer"></span>
    <span class="pos">{position}</span>
    <button
      class="icon"
      title={t("diff.prevFile")}
      aria-label={t("diff.prevFile")}
      disabled={!canPrev}
      onclick={() => void store.stepFile(-1)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M4 10l4-4 4 4"
          stroke="currentColor"
          stroke-width="1.7"
          fill="none"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </button>
    <button
      class="icon"
      title={t("diff.nextFile")}
      aria-label={t("diff.nextFile")}
      disabled={!canNext}
      onclick={() => void store.stepFile(1)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M4 6l4 4 4-4"
          stroke="currentColor"
          stroke-width="1.7"
          fill="none"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </button>
    <div class="modes" role="group">
      <button
        class:active={mode === "unified"}
        aria-pressed={mode === "unified"}
        onclick={() => setMode("unified")}
      >
        {t("diff.unified")}
      </button>
      <button
        class:active={mode === "split"}
        aria-pressed={mode === "split"}
        onclick={() => setMode("split")}
      >
        {t("diff.split")}
      </button>
    </div>
  </header>

  {#if store.diffError}
    <div class="state error">{t("diff.error", { message: store.diffError })}</div>
  {:else if store.diffLoading || !diff}
    <div class="state" aria-busy="true">{t("diff.loading")}</div>
  {:else if diff.isBinary}
    <div class="state">{t("diff.binary")}</div>
  {:else if diff.hunks.length === 0}
    <div class="state">{t("diff.empty")}</div>
  {:else}
    <div
      class="viewport"
      bind:this={viewport}
      bind:clientHeight={viewHeight}
      onscroll={() => viewport && (scrollTop = viewport.scrollTop)}
    >
      <div class="inner" class:split={mode === "split"}>
        {#if virtual}<div style:height="{start * ROW_HEIGHT}px"></div>{/if}
        {#if mode === "unified"}
          {#each uSlice as row, i (start + i)}
            {#if row.kind === "hunk"}
              <div class="row hunk">{row.header}</div>
            {:else}
              <div class="row u {row.line.kind}">
                <span class="g">{row.line.oldNo ?? ""}</span>
                <span class="g">{row.line.newNo ?? ""}</span>
                <!-- prettier-ignore -->
                <span class="m">{row.line.kind === "add" ? "+" : row.line.kind === "del" ? "-" : ""}</span>
                <!-- prettier-ignore -->
                <span class="c">{#if row.line.kind === "meta"}{row.line.content}{:else}{@render code(row.line.content)}{/if}</span>
              </div>
            {/if}
          {/each}
        {:else}
          {#each sSlice as row, i (start + i)}
            {#if row.kind === "hunk"}
              <div class="row hunk">{row.header}</div>
            {:else if row.kind === "meta"}
              <div class="row meta"><span class="c">{row.line.content}</span></div>
            {:else}
              <div class="row s">
                <span class="half left">{@render cell(row.left, "old")}</span>
                <span class="half right">{@render cell(row.right, "new")}</span>
              </div>
            {/if}
          {/each}
        {/if}
        {#if virtual}<div style:height="{(rowCount - end) * ROW_HEIGHT}px"></div>{/if}
      </div>
    </div>
    {#if diff.truncated}
      <div class="notice">
        {t("diff.truncated", { count: numberFormat.format(shownLines) })}
      </div>
    {/if}
  {/if}
</section>

<style>
  .diff {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--bg);
    --mono: "JetBrains Mono", "Cascadia Code", Consolas, "Ubuntu Mono", monospace;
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
    font-size: 13px;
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
  .icon:hover:not(:disabled) {
    background: var(--hover);
    color: var(--accent);
  }
  .icon:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .icon svg {
    width: 15px;
    height: 15px;
  }
  .file {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dir {
    color: var(--text-faint);
  }
  .name {
    font-weight: 600;
  }
  .counts {
    display: inline-flex;
    gap: 6px;
    font-family: var(--mono);
    font-size: 12px;
  }
  .plus {
    color: var(--diff-add-fg);
  }
  .minus {
    color: var(--diff-del-fg);
  }
  .spacer {
    flex: 1;
  }
  .pos {
    font-size: 12px;
    color: var(--text-faint);
  }
  .modes {
    display: flex;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    overflow: hidden;
  }
  .modes button {
    padding: 3px 10px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .modes button:hover {
    background: var(--hover);
  }
  .modes button.active {
    background: var(--surface-3);
    color: var(--accent);
  }
  .state {
    flex: 1;
    display: grid;
    place-items: center;
    color: var(--text-muted);
    font-size: 13px;
  }
  .state.error {
    color: var(--diff-del-fg);
  }
  .viewport {
    flex: 1;
    min-height: 0;
    overflow: auto;
    font-family: var(--mono);
    font-size: 12.5px;
  }
  .inner {
    width: max-content;
    min-width: 100%;
  }
  .inner.split {
    width: 100%;
  }
  .row {
    display: grid;
    height: 20px;
    line-height: 20px;
    white-space: pre;
  }
  .row.u {
    grid-template-columns: 52px 52px 18px 1fr;
  }
  .row.u.add {
    background: var(--diff-add-bg);
  }
  .row.u.del {
    background: var(--diff-del-bg);
  }
  .row.u.add .m {
    color: var(--diff-add-fg);
  }
  .row.u.del .m {
    color: var(--diff-del-fg);
  }
  .row.u.meta .c {
    color: var(--text-faint);
    font-style: italic;
  }
  .row.hunk {
    display: block;
    padding: 0 12px;
    background: var(--surface-2);
    color: var(--text-faint);
    position: sticky;
    left: 0;
  }
  .row.meta {
    display: block;
    padding-left: 12px;
    color: var(--text-faint);
    font-style: italic;
  }
  .row.s {
    grid-template-columns: 1fr 1fr;
  }
  .half {
    display: grid;
    grid-template-columns: 48px minmax(0, 1fr);
    min-width: 0;
  }
  .half.right {
    border-left: 1px solid var(--border);
  }
  .g {
    padding-right: 8px;
    text-align: right;
    color: var(--text-faint);
    user-select: none;
  }
  .m {
    text-align: center;
    user-select: none;
  }
  .c {
    padding-right: 12px;
    overflow: hidden;
  }
  .c.add.fill {
    background: var(--diff-add-bg);
  }
  .c.del.fill {
    background: var(--diff-del-bg);
  }
  .c.empty {
    background: var(--surface-1);
  }
  .notice {
    flex-shrink: 0;
    padding: 6px 12px;
    border-top: 1px solid var(--border);
    background: var(--surface-2);
    color: var(--text-muted);
    font-size: 12px;
  }
  .viewport :global(.hljs-keyword),
  .viewport :global(.hljs-selector-tag),
  .viewport :global(.hljs-tag),
  .viewport :global(.hljs-name),
  .viewport :global(.hljs-doctag),
  .viewport :global(.hljs-section) {
    color: var(--syntax-keyword);
  }
  .viewport :global(.hljs-string),
  .viewport :global(.hljs-regexp),
  .viewport :global(.hljs-symbol),
  .viewport :global(.hljs-bullet),
  .viewport :global(.hljs-addition) {
    color: var(--syntax-string);
  }
  .viewport :global(.hljs-number),
  .viewport :global(.hljs-literal) {
    color: var(--syntax-number);
  }
  .viewport :global(.hljs-comment),
  .viewport :global(.hljs-quote),
  .viewport :global(.hljs-meta) {
    color: var(--syntax-comment);
    font-style: italic;
  }
  .viewport :global(.hljs-title),
  .viewport :global(.hljs-title.function_),
  .viewport :global(.hljs-function) {
    color: var(--syntax-function);
  }
  .viewport :global(.hljs-type),
  .viewport :global(.hljs-built_in),
  .viewport :global(.hljs-title.class_),
  .viewport :global(.hljs-class) {
    color: var(--syntax-type);
  }
  .viewport :global(.hljs-variable),
  .viewport :global(.hljs-attr),
  .viewport :global(.hljs-attribute),
  .viewport :global(.hljs-property),
  .viewport :global(.hljs-params),
  .viewport :global(.hljs-template-variable) {
    color: var(--syntax-variable);
  }
  .viewport :global(.hljs-punctuation),
  .viewport :global(.hljs-operator) {
    color: var(--syntax-punctuation);
  }
  .viewport :global(.hljs-emphasis) {
    font-style: italic;
  }
  .viewport :global(.hljs-strong) {
    font-weight: 700;
  }
</style>
