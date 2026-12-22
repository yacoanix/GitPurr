<script lang="ts">
  import Loading from "#lib/components/common/Loading.svelte";
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { getHistory } from "#lib/stores/history.svelte.ts";
  import { highlightRuns, rankFiles, type FileMatch } from "./fuzzy";
  import { splitPath } from "./tree";

  /** Fixed row height in px, required for virtualization. */
  const ROW_HEIGHT = 28;
  const OVERSCAN = 8;
  /** Matches kept for a typed query; the empty query lists every file. */
  const MAX_MATCHES = 2000;

  let { path }: { path: string } = $props();

  const history = $derived(getHistory(path));

  let query = $state("");
  let selected = $state(0);
  let scrollTop = $state(0);
  let viewHeight = $state(0);
  let input = $state<HTMLInputElement>();
  let viewport = $state<HTMLDivElement>();

  const trimmed = $derived(query.trim());
  const fileSet = $derived(new Set(history.files));
  const matches = $derived(
    rankFiles(history.files, query, trimmed === "" ? history.files.length : MAX_MATCHES),
  );
  /** A typed path that is not tracked at HEAD can still have a history (deleted files). */
  const customPath = $derived(trimmed !== "" && !fileSet.has(trimmed) ? trimmed : null);
  const rowCount = $derived(matches.length + (customPath ? 1 : 0));

  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN));
  const end = $derived(
    Math.min(rowCount, Math.ceil((scrollTop + viewHeight) / ROW_HEIGHT) + OVERSCAN),
  );
  const visible = $derived(
    Array.from({ length: Math.max(0, end - start) }, (_, i) => ({
      index: start + i,
      match: matches[start + i] as FileMatch | undefined,
    })),
  );

  // A new query starts again at the best match.
  $effect(() => {
    void query;
    selected = 0;
    if (viewport) viewport.scrollTop = 0;
  });

  onMount(() => input?.focus());

  function choose(index: number): void {
    const match = matches[index];
    const file = match ? match.path : customPath;
    if (file) void history.openHistory(file, null);
  }

  function move(to: number): void {
    if (rowCount === 0) return;
    selected = Math.min(Math.max(0, to), rowCount - 1);
    if (!viewport) return;
    const top = selected * ROW_HEIGHT;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + ROW_HEIGHT > viewport.scrollTop + viewport.clientHeight) {
      viewport.scrollTop = top + ROW_HEIGHT - viewport.clientHeight;
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    const page = Math.max(1, Math.floor(viewHeight / ROW_HEIGHT) - 1);
    switch (event.key) {
      case "ArrowDown":
        move(selected + 1);
        break;
      case "ArrowUp":
        move(selected - 1);
        break;
      case "PageDown":
        move(selected + page);
        break;
      case "PageUp":
        move(selected - page);
        break;
      case "Enter":
        choose(selected);
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  function onWindowKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      history.cancelPicker();
    }
  }

  const hint = $derived(
    trimmed === ""
      ? t("history.picker.hint", { count: history.files.length })
      : t("history.picker.hintMatches", { shown: matches.length, count: history.files.length }),
  );
</script>

<svelte:window onkeydown={onWindowKeydown} />

{#snippet runs(text: string, positions: number[])}
  {#each highlightRuns(text, positions) as run, i (i)}
    {#if run.hit}<mark>{run.text}</mark>{:else}{run.text}{/if}
  {/each}
{/snippet}

<section class="picker" aria-label={t("history.picker.title")}>
  <header>
    <button
      class="icon"
      title={t("history.picker.close")}
      aria-label={t("history.picker.close")}
      onclick={() => history.cancelPicker()}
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
    <span class="title">{t("history.picker.heading")}</span>
  </header>

  <div class="search">
    <input
      bind:this={input}
      bind:value={query}
      type="text"
      spellcheck="false"
      autocomplete="off"
      placeholder={t("history.picker.placeholder")}
      aria-label={t("history.picker.placeholder")}
      onkeydown={onKeydown}
    />
    <span class="count">{hint}</span>
  </div>

  {#if history.filesError}
    <p class="state error">{t("history.picker.error", { message: history.filesError })}</p>
  {:else if history.filesLoading && history.files.length === 0}
    <p class="state"><Loading text={t("history.picker.loading")} /></p>
  {:else if rowCount === 0}
    <p class="state">{t("history.picker.empty", { query: trimmed })}</p>
  {:else}
    <div
      class="list"
      role="listbox"
      aria-label={t("history.picker.list")}
      bind:this={viewport}
      bind:clientHeight={viewHeight}
      onscroll={() => viewport && (scrollTop = viewport.scrollTop)}
    >
      <div class="inner" style:height="{rowCount * ROW_HEIGHT}px">
        {#each visible as { index, match } (index)}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div
            class="row"
            class:selected={index === selected}
            class:custom={!match}
            role="option"
            tabindex="-1"
            aria-selected={index === selected}
            style:top="{index * ROW_HEIGHT}px"
            style:height="{ROW_HEIGHT}px"
            onclick={() => choose(index)}
            onmousemove={() => (selected = index)}
          >
            {#if match}
              {@const parts = splitPath(match.path)}
              {@const nameAt = parts.dir.length}
              <span class="dir">
                {@render runs(
                  parts.dir,
                  match.positions.filter((p) => p < nameAt),
                )}
              </span>
              <span class="name">
                {@render runs(
                  parts.name,
                  match.positions.filter((p) => p >= nameAt).map((p) => p - nameAt),
                )}
              </span>
            {:else}
              <span class="usepath">{t("history.picker.usePath", { path: customPath ?? "" })}</span>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</section>

<style>
  .picker {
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
    font-weight: 600;
  }
  .search {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
  }
  input {
    flex: 1;
    min-width: 0;
    padding: 7px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(14px * var(--ui-scale, 1));
    outline: none;
  }
  input:focus {
    border-color: var(--accent);
  }
  .count {
    flex-shrink: 0;
    color: var(--text-faint);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .state {
    margin: 0;
    padding: 18px 14px;
    color: var(--text-muted);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .state.error {
    color: var(--diff-del-fg);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .inner {
    position: relative;
  }
  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    padding: 0 14px;
    overflow: hidden;
    white-space: nowrap;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .row.selected {
    background: var(--surface-3);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .dir {
    flex-shrink: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-faint);
  }
  .name {
    flex-shrink: 0;
    font-weight: 600;
  }
  .usepath {
    color: var(--accent);
  }
  mark {
    background: transparent;
    color: var(--accent);
    text-decoration: underline;
  }
</style>
