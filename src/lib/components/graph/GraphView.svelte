<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { i18n, t } from "#lib/i18n/index.ts";
  import { theme } from "#lib/themes/theme.svelte.ts";
  import { getDetail } from "#lib/stores/detail.svelte.ts";
  import { ensureGraph, getGraph, loadGraphFor } from "#lib/stores/graph.svelte.ts";
  import { getSearch } from "#lib/stores/search.svelte.ts";
  import { getRepoCommit } from "#lib/stores/commit.svelte.ts";
  import { ensureStatus, getRepoStatus } from "#lib/stores/status.svelte.ts";
  import { ensureOps } from "#lib/stores/ops.svelte.ts";
  import {
    clampGraphWidth,
    clampWidth,
    fitColumns,
    lanesOverflow,
    loadGraphWidth,
    loadWidths,
    resolveGraphWidth,
    saveGraphWidth,
    saveWidths,
    type ColumnWidths,
    type ResizableColumn,
  } from "./columns";
  import { MESSAGE_MIN } from "./columns";
  import { OVERSCAN } from "./constants";
  import { changedSize } from "./measure";
  import { revealTop, scrollHeight, toScrollTop, toVirtualTop, visibleRange } from "./scroll";
  import { compareWithSelected } from "#lib/stores/compare.ts";
  import { rowMetrics } from "./rowheight.svelte";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { drawGraph, readPalette, type Palette } from "./draw";
  import GraphRow from "./GraphRow.svelte";
  import WipRow from "./WipRow.svelte";
  import { displayTotal, navigate, toCommitIndex, toDisplayIndex } from "./wip";
  import SearchBar from "./SearchBar.svelte";
  import GraphFilterBar from "./GraphFilterBar.svelte";
  import { getFilter } from "#lib/stores/graphfilter.svelte.ts";
  import { isFilterActive } from "#lib/stores/graphfilter.ts";
  import { resetFilter } from "#lib/stores/graphfilteractions.ts";
  import EmptyState from "#lib/components/common/EmptyState.svelte";

  let { path }: { path: string } = $props();

  const graph = $derived(getGraph(path));
  const total = $derived(graph.total);
  const search = $derived(getSearch(path));
  const detail = $derived(getDetail(path));
  const wipStatus = $derived(getRepoStatus(path));
  const hasWip = $derived(wipStatus.hasChanges);
  const draft = $derived(getRepoCommit(path));
  const rowsTotal = $derived(displayTotal(total, hasWip));
  const filtered = $derived(isFilterActive(getFilter(path)));
  const maxColumns = $derived(graph.meta?.maxColumns ?? 1);

  let widths = $state<ColumnWidths>(loadWidths(globalThis.localStorage));
  /** Graph width chosen by dragging; `null` follows the lane count of the repository. */
  let graphChoice = $state<number | null>(loadGraphWidth(globalThis.localStorage));
  let viewportWidth = $state(0);
  const fit = $derived(
    fitColumns(widths, resolveGraphWidth(maxColumns, graphChoice), viewportWidth, prefs.showSha),
  );
  const gWidth = $derived(fit.graph);
  const fadeEdge = $derived(lanesOverflow(maxColumns, gWidth));
  const gridColumns = $derived(
    `${fit.ref}px ${fit.graph}px minmax(${MESSAGE_MIN}px, 1fr) ${fit.author}px ${fit.date}px ${fit.sha}px`,
  );

  let viewport = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  let viewportHeight = $state(0);
  let section = $state<HTMLElement>();
  let rangeStart = $state(0);
  let rangeEnd = $state(0);
  /** Virtual offset of the visible window; differs from `scrollTop` on huge lists. */
  let virtualTop = $state(0);
  let now = $state(Date.now());
  let palette: Palette | null = null;
  let frame = 0;
  let restored = false;

  const indices = $derived(
    Array.from({ length: Math.max(0, rangeEnd - rangeStart) }, (_, i) => rangeStart + i),
  );

  /** Virtual offset of the viewport's current scroll position. */
  function currentTop(): number {
    if (!viewport) return 0;
    return toVirtualTop(viewport.scrollTop, rowsTotal, rowMetrics.height, viewport.clientHeight);
  }

  function updateRange(): void {
    if (!viewport) return;
    const top = currentTop();
    const { start, end } = visibleRange(
      top,
      viewport.clientHeight,
      rowsTotal,
      rowMetrics.height,
      OVERSCAN,
    );
    if (top !== virtualTop) virtualTop = top;
    if (start !== rangeStart) rangeStart = start;
    if (end !== rangeEnd) rangeEnd = end;
    // Rows (and pages) the user already scrolled past are no longer worth fetching.
    const offset = hasWip ? 1 : 0;
    graph.setVisible(Math.max(0, start - offset), Math.max(0, end - 1 - offset));
  }

  function onScroll(): void {
    if (!viewport) return;
    graph.scrollTop = viewport.scrollTop;
    updateRange();
    scheduleDraw();
  }

  function scheduleDraw(): void {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      draw();
    });
  }

  /** Single source of truth for the viewport size; assigns state only when it changed. */
  function measure(): void {
    if (!viewport) return;
    const next = changedSize(
      { width: viewportWidth, height: viewportHeight },
      { width: viewport.clientWidth, height: viewport.clientHeight },
    );
    if (!next) return;
    viewportWidth = next.width;
    viewportHeight = next.height;
  }

  function draw(): void {
    if (!canvas || !viewport) return;
    measure();
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    palette ??= readPalette(viewport);
    const dpr = window.devicePixelRatio || 1;
    const w = gWidth;
    const h = viewport.clientHeight;
    // Set imperatively too, so the visible size never depends on reactive state being fresh.
    canvas.style.height = `${h}px`;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    drawGraph(ctx, {
      rowAt: (i) => graph.rowAt(i),
      total: graph.total,
      scrollTop: currentTop(),
      width: w,
      height: h,
      dpr,
      palette,
      selectedIndex: graph.selectedIndex,
      rowHeight: rowMetrics.height,
      avatars: prefs.showAvatars,
      columns: maxColumns,
      wip: hasWip ? { selected: graph.wipSelected, headIndex: graph.headIndex } : null,
    });
  }

  // Redraw on data, selection, size and theme changes.
  $effect(() => {
    void graph.version;
    void graph.selectedIndex;
    void graph.wipSelected;
    void graph.headIndex;
    void hasWip;
    void gWidth;
    void rowMetrics.height;
    void prefs.showAvatars;
    void viewportHeight;
    void total;
    scheduleDraw();
  });

  $effect(() => {
    void theme.version;
    palette = null;
    scheduleDraw();
  });

  $effect(() => {
    void rowsTotal;
    void viewportHeight;
    updateRange();
  });

  $effect(() => {
    ensureGraph(path);
    ensureStatus(path);
    ensureOps(path);
  });

  // Anchor of the WIP node: the HEAD commit row.
  $effect(() => {
    void graph.meta;
    void graph.refreshHead();
  });

  // Drop the WIP selection when the working tree becomes clean.
  $effect(() => {
    if (graph.wipSelected && wipStatus.status && !hasWip) graph.wipSelected = false;
  });

  // Restore the scroll offset once the content has its height.
  $effect(() => {
    if (viewport && rowsTotal > 0 && !restored) {
      restored = true;
      viewport.scrollTop = graph.scrollTop;
    }
  });

  let handledReveal = untrack(() => graph.reveal?.nonce ?? 0);
  $effect(() => {
    const req = graph.reveal;
    if (!req || req.nonce === handledReveal || !viewport) return;
    handledReveal = req.nonce;
    const h = viewport.clientHeight;
    const rh = rowMetrics.height;
    const next = revealTop(currentTop(), toDisplayIndex(req.index, hasWip) * rh, rh, h, req.center);
    viewport.scrollTop = toScrollTop(next, rowsTotal, rh, h);
  });

  onMount(() => {
    const observer = new ResizeObserver(() => {
      measure();
      scheduleDraw();
    });
    if (viewport) observer.observe(viewport);
    if (section) observer.observe(section);
    const timer = setInterval(() => (now = Date.now()), 60_000);
    return () => {
      observer.disconnect();
      clearInterval(timer);
      if (frame) cancelAnimationFrame(frame);
    };
  });

  // The viewport is display:none until the graph has rows; measure once it is laid out.
  $effect(() => {
    if (!viewport || !graph.meta || rowsTotal === 0) return;
    const id = requestAnimationFrame(() => {
      measure();
      updateRange();
      scheduleDraw();
    });
    return () => cancelAnimationFrame(id);
  });

  function onWindowResize(): void {
    measure();
    scheduleDraw();
  }

  // Return keyboard focus to the list when the diff view closes.
  let diffWasOpen = false;
  $effect(() => {
    const open = detail.diffOpen;
    if (diffWasOpen && !open) viewport?.focus({ preventScroll: true });
    diffWasOpen = open;
  });

  function onWindowKeydown(event: KeyboardEvent): void {
    if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "f") {
      if (detail.diffOpen || wipStatus.diffOpen || total === 0) return;
      event.preventDefault();
      search.show();
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && search.open) {
      search.close();
      return;
    }
    if (rowsTotal === 0) return;
    const page = Math.max(1, Math.floor((viewport?.clientHeight ?? 0) / rowMetrics.height) - 1);
    const current = graph.wipSelected
      ? 0
      : graph.selectedIndex === null
        ? -1
        : toDisplayIndex(graph.selectedIndex, hasWip);
    const next = navigate(event.key, current, rowsTotal, page);
    if (next === null) return;
    event.preventDefault();
    selectDisplay(Math.min(Math.max(0, next), rowsTotal - 1), "nearest");
  }

  /** Selects the row at a display index (the WIP row or a commit). */
  function selectDisplay(display: number, reveal: "none" | "nearest" = "none"): void {
    const commitIndex = toCommitIndex(display, hasWip);
    if (commitIndex === null) graph.selectWip(reveal !== "none");
    else void graph.selectIndex(commitIndex, reveal);
  }

  /** Ctrl/Cmd+click on another commit compares it with the selected one. */
  function compareClick(display: number): boolean {
    const commitIndex = toCommitIndex(display, hasWip);
    const base = graph.selectedSha;
    if (commitIndex === null || !base) return false;
    const target = graph.rowAt(commitIndex);
    if (!target || target.sha === base) return false;
    void compareWithSelected(path, base, target.sha);
    return true;
  }

  function select(display: number, event?: MouseEvent): void {
    if (!(event && (event.ctrlKey || event.metaKey) && compareClick(display))) {
      selectDisplay(display);
    }
    viewport?.focus({ preventScroll: true });
  }

  function resizeStart(event: PointerEvent, column: ResizableColumn | "graph", dir: 1 | -1): void {
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = column === "graph" ? gWidth : widths[column];
    const move = (e: PointerEvent) => {
      const next = startWidth + dir * (e.clientX - startX);
      if (column === "graph") graphChoice = clampGraphWidth(next);
      else widths[column] = clampWidth(column, next);
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", up);
      if (column === "graph" && graphChoice !== null) {
        saveGraphWidth(globalThis.localStorage, graphChoice);
      } else {
        saveWidths(globalThis.localStorage, widths);
      }
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", up);
  }

  const count = $derived(new Intl.NumberFormat(i18n.locale).format(total));
</script>

<svelte:window onkeydown={onWindowKeydown} onresize={onWindowResize} />

<section class="graph" bind:this={section} style:--grid-columns={gridColumns}>
  <div class="bar">
    <button
      class="refresh"
      class:spin={graph.loading}
      title={t("graph.refresh")}
      aria-label={t("graph.refresh")}
      disabled={graph.loading}
      onclick={() => void loadGraphFor(path)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M13 8a5 5 0 1 1-1.6-3.7M13 2.5V5h-2.5"
          fill="none"
          stroke="currentColor"
          stroke-width="1.6"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </button>
    {#if graph.partial}
      <span class="count">{t("graph.loadingHistory")}</span>
    {:else if graph.meta}
      <span class="count">{t("graph.commits", { count })}</span>
    {/if}
    <span class="grow"></span>
    <button
      class="refresh"
      class:active={search.open}
      title={t("graph.search")}
      aria-label={t("graph.search")}
      disabled={total === 0}
      onclick={() => (search.open ? search.close() : search.show())}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.6" />
        <path
          d="M10.5 10.5L14 14"
          stroke="currentColor"
          stroke-width="1.6"
          stroke-linecap="round"
        />
      </svg>
    </button>
  </div>

  <GraphFilterBar {path} />

  <div class="header">
    <div class="h">
      {t("graph.col.refs")}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip right" onpointerdown={(e) => resizeStart(e, "ref", 1)}></div>
    </div>
    <div class="h">
      {t("graph.col.graph")}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip right" onpointerdown={(e) => resizeStart(e, "graph", 1)}></div>
    </div>
    <div class="h">{t("graph.col.message")}</div>
    <div class="h">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip left" onpointerdown={(e) => resizeStart(e, "author", -1)}></div>
      {t("graph.col.author")}
    </div>
    <div class="h">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="grip left" onpointerdown={(e) => resizeStart(e, "date", -1)}></div>
      {t("graph.col.date")}
    </div>
    {#if prefs.showSha}
      <div class="h">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="grip left" onpointerdown={(e) => resizeStart(e, "sha", -1)}></div>
        {t("graph.col.sha")}
      </div>
    {:else}
      <div class="h"></div>
    {/if}
  </div>

  {#if graph.error && !graph.meta}
    <div class="state error">
      <p>{t("graph.error", { message: graph.error })}</p>
      <button class="retry" onclick={() => void loadGraphFor(path)}>{t("graph.retry")}</button>
    </div>
  {:else if !graph.meta}
    <div class="skeleton" aria-busy="true" aria-label={t("status.loading")}>
      {#each Array.from({ length: 24 }, (_, i) => i) as i (i)}
        <div class="sk-row" style:opacity={1 - i / 28}>
          <span class="sk-dot"></span>
          <span class="sk-line" style:width="{35 + ((i * 37) % 45)}%"></span>
        </div>
      {/each}
    </div>
  {:else if total === 0 && filtered}
    <div class="state">
      <EmptyState kind="search" title={t("filter.empty")} hint={t("filter.empty.hint")} />
      <button class="retry" onclick={() => resetFilter(path)}>{t("filter.reset")}</button>
    </div>
  {:else if total === 0 && !hasWip}
    <div class="state">
      <EmptyState kind="commits" title={t("graph.empty")} hint={t("graph.empty.hint")} />
    </div>
  {/if}

  <div
    class="viewport"
    class:hidden={!graph.meta || rowsTotal === 0}
    bind:this={viewport}
    tabindex="0"
    role="listbox"
    aria-label={t("graph.title")}
    onscroll={onScroll}
    onkeydown={onKeydown}
  >
    <div class="content" style:height="{scrollHeight(rowsTotal, rowMetrics.height)}px">
      <div class="sticky">
        <div
          class="rows"
          style:transform="translateY({rangeStart * rowMetrics.height - virtualTop}px)"
        >
          {#each indices as i (i)}
            {@const c = toCommitIndex(i, hasWip)}
            {#if c === null}
              <WipRow
                top={(i - rangeStart) * rowMetrics.height}
                selected={graph.wipSelected}
                count={wipStatus.count}
                draft={draft.summary}
                onselect={() => select(i)}
              />
            {:else}
              <GraphRow
                {path}
                row={graph.rowAt(c)}
                index={i}
                top={(i - rangeStart) * rowMetrics.height}
                selected={!graph.wipSelected && graph.selectedIndex === c}
                match={search.matches.has(c)}
                refWidth={fit.ref}
                {now}
                onselect={select}
              />
            {/if}
          {/each}
        </div>
        <canvas
          bind:this={canvas}
          style:left="{fit.ref}px"
          style:width="{gWidth}px"
          style:height="{viewportHeight}px"
        ></canvas>
        {#if fadeEdge}
          <div
            class="fade"
            style:left="{fit.ref + gWidth - 16}px"
            style:height="{viewportHeight}px"
          ></div>
        {/if}
      </div>
    </div>
  </div>

  {#if search.open && search.query.trim() !== "" && search.results.length === 0 && !search.error}
    <div class="no-results">
      <EmptyState kind="search" title={t("search.none")} hint={t("search.none.hint")} />
    </div>
  {/if}

  {#if search.open}
    <SearchBar {path} />
  {/if}
</section>

<style>
  .graph {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .bar {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
  }
  .refresh {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .refresh:hover:not(:disabled) {
    background: var(--hover);
    color: var(--accent);
  }
  .refresh svg {
    width: 15px;
    height: 15px;
  }
  .refresh.spin svg {
    animation: spin 0.9s linear infinite;
  }
  .grow {
    flex: 1;
  }
  .refresh.active {
    background: var(--surface-3);
    color: var(--accent);
  }
  .count {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .header {
    flex-shrink: 0;
    display: grid;
    grid-template-columns: var(--grid-columns);
    height: 26px;
    border-bottom: 1px solid var(--border);
    background: var(--surface-1);
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .h {
    position: relative;
    display: flex;
    align-items: center;
    padding: 0 8px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .grip {
    position: absolute;
    top: 4px;
    bottom: 4px;
    width: 9px;
    cursor: col-resize;
    touch-action: none;
  }
  .grip.right {
    right: 0;
  }
  .grip.left {
    left: 0;
  }
  .grip::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 4px;
    width: 1px;
    background: var(--border-strong);
  }
  .grip:hover::after {
    background: var(--accent);
  }
  .viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-x: hidden;
    overflow-y: auto;
    outline: none;
  }
  .viewport.hidden {
    display: none;
  }
  .content {
    position: relative;
    /* `clip` (not `hidden`): a hidden overflow makes this a scroll container and the sticky
       layer below would never stick to the viewport. */
    overflow: clip;
  }
  .rows {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 0;
    pointer-events: auto;
    will-change: transform;
  }
  .sticky {
    position: sticky;
    top: 0;
    height: 0;
    z-index: 2;
    pointer-events: none;
  }
  canvas {
    position: absolute;
    top: 0;
  }
  /* Subtle fade where lanes beyond the visible width are clipped. */
  .fade {
    position: absolute;
    top: 0;
    width: 16px;
    background: linear-gradient(to right, transparent, var(--bg));
    opacity: 0.85;
  }
  .no-results {
    position: absolute;
    inset: 60px 0 0;
    z-index: 3;
    display: flex;
    justify-content: center;
    align-items: center;
    background: var(--bg);
  }
  .state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: calc(14px * var(--ui-scale, 1));
  }
  .state p {
    margin: 0;
  }
  .retry {
    padding: 6px 14px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
  }
  .retry:hover {
    background: var(--hover);
  }
  .skeleton {
    flex: 1;
    overflow: hidden;
  }
  .sk-row {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 28px;
    padding: 0 14px 0 224px;
  }
  .sk-dot,
  .sk-line {
    background: linear-gradient(
      90deg,
      var(--surface-2) 25%,
      var(--surface-3) 50%,
      var(--surface-2) 75%
    );
    background-size: 200% 100%;
    animation: shimmer 1.4s linear infinite;
  }
  .sk-dot {
    width: 20px;
    height: 20px;
    border-radius: 50%;
  }
  .sk-line {
    height: 10px;
    border-radius: 5px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }
</style>
