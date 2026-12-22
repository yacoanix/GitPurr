<script lang="ts">
  import Loading from "#lib/components/common/Loading.svelte";
  import { i18n, t } from "#lib/i18n/index.ts";
  import { formatAbsolute, formatDate } from "#lib/components/graph/format.ts";
  import { getGraph } from "#lib/stores/graph.svelte.ts";
  import { getHistory } from "#lib/stores/history.svelte.ts";
  import { notify } from "#lib/stores/ops.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { buildBlameRows } from "./blame";
  import { escapeHtml, highlightLine, languageFor, MAX_HIGHLIGHT_LINES } from "./highlight";

  /** Fixed row height in px, required for virtualization. */
  const ROW_HEIGHT = 20;
  const OVERSCAN = 30;

  let { path }: { path: string } = $props();

  const history = $derived(getHistory(path));
  const blame = $derived(history.blame);
  const rows = $derived(blame ? buildBlameRows(blame) : []);
  const language = $derived(
    blame && rows.length <= MAX_HIGHLIGHT_LINES ? languageFor(blame.path) : null,
  );
  const gutterWidth = $derived(`${String(rows.length).length}ch`);
  const now = $derived.by(() => {
    void blame;
    return Date.now();
  });

  let viewport = $state<HTMLDivElement>();
  let viewHeight = $state(0);
  let scrollTop = $state(0);

  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN));
  const end = $derived(
    Math.min(rows.length, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + OVERSCAN),
  );
  const slice = $derived(rows.slice(start, end));

  $effect(() => {
    void blame;
    if (viewport) viewport.scrollTop = 0;
    scrollTop = 0;
  });

  function code(text: string): string {
    return language ? highlightLine(text, language) : escapeHtml(text);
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

<section class="blame" aria-label={t("blame.title")}>
  <header>
    <button
      class="icon"
      title={t("blame.close")}
      aria-label={t("blame.close")}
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
    <span class="title">{t("blame.heading", { path: history.filePath })}</span>
    <span class="from">
      {blame ? t("blame.at", { sha: blame.sha.slice(0, 7) }) : ""}
    </span>
  </header>

  {#if history.blameError}
    <div class="state error">{t("blame.error", { message: history.blameError })}</div>
  {:else if history.blameLoading || !blame}
    <div class="state"><Loading text={t("blame.loading")} /></div>
  {:else if blame.isBinary}
    <div class="state">{t("blame.binary")}</div>
  {:else if blame.tooLarge}
    <div class="state">{t("blame.tooLarge")}</div>
  {:else if rows.length === 0}
    <div class="state">{t("blame.empty")}</div>
  {:else}
    <div
      class="viewport"
      bind:this={viewport}
      bind:clientHeight={viewHeight}
      onscroll={() => viewport && (scrollTop = viewport.scrollTop)}
    >
      <div class="inner" style:--gutter-digits={gutterWidth}>
        <div style:height="{start * ROW_HEIGHT}px"></div>
        {#each slice as row (row.no)}
          <div class="row" class:alt={row.hunkIndex % 2 === 1} class:first={row.first}>
            <span class="who">
              {#if row.first}
                <button
                  class="commit"
                  title={`${row.hunk.summary}\n${row.hunk.authorName} · ${formatAbsolute(row.hunk.authorTime, i18n.locale)}`}
                  onclick={() => void showInGraph(row.hunk.sha)}
                >
                  <code class="sha">{row.hunk.shortSha}</code>
                  <span class="author">{row.hunk.authorName}</span>
                  <span class="date">
                    {formatDate(row.hunk.authorTime, now, i18n.locale, t, prefs.dateFormat)}
                  </span>
                </button>
              {/if}
            </span>
            <span class="no">{row.no}</span>
            <!-- highlight.js and escapeHtml escape the text, so the HTML is safe. -->
            <!-- eslint-disable-next-line svelte/no-at-html-tags -->
            <span class="c">{@html code(row.text)}</span>
          </div>
        {/each}
        <div style:height="{(rows.length - end) * ROW_HEIGHT}px"></div>
      </div>
    </div>
  {/if}
</section>

<style>
  .blame {
    position: absolute;
    inset: 0;
    z-index: 6;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--bg);
    --mono: var(--diff-font, "JetBrains Mono", "Cascadia Code", Consolas, "Ubuntu Mono", monospace);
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
  .state {
    flex: 1;
    display: grid;
    place-items: center;
    color: var(--text-muted);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .state.error {
    color: var(--diff-del-fg);
  }
  .viewport {
    flex: 1;
    min-height: 0;
    overflow: auto;
    font-family: var(--mono);
    font-size: calc(12.5px * var(--ui-scale, 1));
  }
  .inner {
    width: max-content;
    min-width: 100%;
  }
  .row {
    display: grid;
    grid-template-columns: 300px calc(var(--gutter-digits) + 16px) 1fr;
    height: 20px;
    line-height: 20px;
    white-space: pre;
  }
  .row.alt {
    background: color-mix(in srgb, var(--surface-3) 55%, transparent);
  }
  .row.first {
    box-shadow: inset 0 1px 0 var(--border);
  }
  .who {
    position: sticky;
    left: 0;
    z-index: 1;
    overflow: hidden;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  .row.alt .who {
    background: var(--surface-2);
  }
  .commit {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 20px;
    padding: 0 8px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    text-align: left;
    cursor: pointer;
  }
  .commit:hover {
    background: var(--hover);
    color: var(--text);
  }
  .sha {
    flex-shrink: 0;
    color: var(--accent);
  }
  .author {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .date {
    flex-shrink: 0;
    color: var(--text-faint);
  }
  .no {
    padding-right: 8px;
    text-align: right;
    color: var(--text-faint);
    user-select: none;
  }
  .c {
    padding-right: 12px;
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
</style>
