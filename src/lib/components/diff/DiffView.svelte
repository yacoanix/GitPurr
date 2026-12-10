<script lang="ts">
  import { i18n, t } from "$lib/i18n";
  import type { DiffLine } from "$lib/api/diff";
  import type { PatchAction } from "$lib/api/status";
  import ConfirmDialog from "$lib/components/common/ConfirmDialog.svelte";
  import { getDetail } from "$lib/stores/detail.svelte";
  import { getHistory } from "$lib/stores/history.svelte";
  import { prefs, savePrefs, type DiffMode } from "$lib/stores/prefs.svelte";
  import { getRepoStatus } from "$lib/stores/status.svelte";
  import { untrack } from "svelte";
  import { highlightLine, languageFor, MAX_HIGHLIGHT_LINES } from "./highlight";
  import { fileRows, splitRows, unifiedRows, type FileSide } from "./rows";
  import type { DiffSource } from "./source";
  import { createWordRanges, markRanges } from "./worddiff";
  import {
    EMPTY_SELECTION,
    buildLineIndex,
    clickLine,
    isLineSelected,
    isSelectable,
    reconcile,
    selectedIndices,
    type LineSelection,
  } from "./selection";
  import StatusBadge from "./StatusBadge.svelte";
  import { rangeLabel } from "./submodule";
  import { splitPath } from "./tree";

  /** Fixed row height in px, required for virtualization. */
  const ROW_HEIGHT = 20;
  const VIRTUALIZE_ABOVE = 1000;
  const OVERSCAN = 30;
  const CACHE_LIMIT = 20000;

  let { path, source }: { path: string; source?: DiffSource } = $props();

  const store = $derived(getDetail(path));
  const wstatus = $derived(getRepoStatus(path));
  /** Showing the diff of a working tree file (stage / unstage / discard available). */
  const working = $derived(!source && wstatus.diffOpen);
  const embedded = $derived(!!source);
  const ignoreWs = $derived(prefs.diffIgnoreWhitespace);
  const staged = $derived(wstatus.selection?.staged ?? false);
  const diff = $derived(source ? source.diff : working ? wstatus.diff : store.diff);
  const change = $derived(
    source ? source.change : working ? wstatus.selectedChange : store.selectedFileChange,
  );
  const loading = $derived(
    source ? source.loading : working ? wstatus.diffLoading : store.diffLoading,
  );
  const errorText = $derived(source ? source.error : working ? wstatus.diffError : store.diffError);
  const fileKey = $derived(
    source
      ? `s\0${source.key}`
      : working
        ? `w\0${wstatus.selection?.staged}\0${wstatus.selection?.path}`
        : `c\0${store.selectedFile}`,
  );
  const fileIndex = $derived(working ? wstatus.fileIndex : store.fileIndex);
  const fileTotal = $derived(working ? wstatus.sideFiles.length : store.files.length);
  const mode = $derived(prefs.diffMode);
  /** Which version of the file the file view shows. */
  let fileSide = $state<FileSide>("after");

  /** Hunks can be edited for plain added, modified and deleted text files. */
  const editable = $derived(
    working &&
      !ignoreWs &&
      mode !== "file" &&
      !!diff &&
      !diff.isBinary &&
      !diff.truncated &&
      (diff.status === "added" || diff.status === "modified" || diff.status === "deleted"),
  );
  const lineIndex = $derived(editable && diff ? buildLineIndex(diff.hunks) : new Map());
  const hunkByHeader = $derived(new Map((diff?.hunks ?? []).map((h, i) => [h.header, i] as const)));

  let lineSel = $state.raw<LineSelection>(EMPTY_SELECTION);
  let pendingDiscard = $state.raw<{ hunk: number; lines?: number[] } | null>(null);

  const uRows = $derived(diff && mode === "unified" ? unifiedRows(diff.hunks) : []);
  const sRows = $derived(diff && mode === "split" ? splitRows(diff.hunks) : []);
  const fRows = $derived(diff && mode === "file" ? fileRows(diff.hunks, fileSide) : []);
  const rowCount = $derived(
    mode === "unified" ? uRows.length : mode === "split" ? sRows.length : fRows.length,
  );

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
  const fSlice = $derived(fRows.slice(start, end));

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

  const wordRanges = $derived(diff ? createWordRanges(diff.hunks) : () => []);
  const markedCache = $derived.by(() => {
    void diff;
    void language;
    return new Map<DiffLine, string>();
  });

  /** Highlighted HTML of a diff line, with the changed words marked. */
  function lineHtml(line: DiffLine): string {
    const ranges = wordRanges(line);
    if (ranges.length === 0) return html(line.content);
    let out = markedCache.get(line);
    if (out === undefined) {
      out = markRanges(highlightLine(line.content, language), ranges);
      markedCache.set(line, out);
    }
    return out;
  }

  // Back to the top (and no line selection) only when another file is shown, not on refreshes.
  $effect(() => {
    void fileKey;
    lineSel = EMPTY_SELECTION;
    if (viewport) {
      viewport.scrollTop = 0;
      scrollTop = 0;
    }
  });

  $effect(() => {
    const hunks = diff?.hunks ?? [];
    lineSel = reconcile(lineSel, hunks);
  });

  function setMode(next: DiffMode): void {
    prefs.diffMode = next;
    savePrefs();
  }

  function toggleWhitespace(): void {
    prefs.diffIgnoreWhitespace = !prefs.diffIgnoreWhitespace;
    savePrefs();
  }

  // Reload the diff when the whitespace option changes (here or in the settings) or when
  // the file view starts / stops asking for the whole file.
  let wsSeen = untrack(() => prefs.diffIgnoreWhitespace);
  let fullSeen = untrack(() => prefs.diffMode === "file");
  $effect(() => {
    const ws = prefs.diffIgnoreWhitespace;
    const full = prefs.diffMode === "file";
    if (ws === wsSeen && full === fullSeen) return;
    wsSeen = ws;
    fullSeen = full;
    untrack(() => {
      if (source) source.reload();
      else if (working) void wstatus.reloadDiff();
      else void store.reloadDiff();
    });
  });

  function close(): void {
    if (working) wstatus.closeDiff();
    else store.closeDiff();
  }

  /** The file the history and blame buttons open, as of HEAD or the shown commit. */
  const lineage = $derived.by(() => {
    if (embedded || !diff || diff.isBinary || diff.submodule) return null;
    // A file git does not track yet has no history.
    if (working && !staged && diff.status === "added") return null;
    const sha = working ? null : store.compare ? store.compare.to.sha : (store.detail?.sha ?? null);
    // HEAD knows a staged rename under its old path.
    const filePath = working && diff.status === "renamed" ? (diff.oldPath ?? diff.path) : diff.path;
    const noBlame = diff.status === "deleted" || (working && diff.status === "added");
    return { filePath, sha, noBlame };
  });

  function openHistory(): void {
    if (lineage) void getHistory(path).openHistory(lineage.filePath, lineage.sha);
  }

  function openBlame(): void {
    if (lineage) void getHistory(path).openBlame(lineage.filePath, lineage.sha);
  }

  function step(direction: -1 | 1): void {
    void (working ? wstatus.stepFile(direction) : store.stepFile(direction));
  }

  function onKeydown(event: KeyboardEvent): void {
    if (embedded || pendingDiscard || event.defaultPrevented) return;
    if (event.key === "Escape") {
      event.preventDefault();
      close();
    } else if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      step(event.key === "ArrowUp" ? -1 : 1);
    }
  }

  function onGutter(line: DiffLine, event: MouseEvent): void {
    if (!editable || !diff || !isSelectable(line)) return;
    const ref = lineIndex.get(line);
    if (!ref) return;
    event.preventDefault();
    lineSel = clickLine(lineSel, diff.hunks, ref.hunk, ref.line, event.shiftKey);
  }

  function lineSelected(line: DiffLine): boolean {
    const ref = lineIndex.get(line);
    return !!ref && isLineSelected(lineSel, ref.hunk, ref.line);
  }

  async function patch(hunk: number, action: PatchAction, lines?: number[]): Promise<void> {
    if (!diff || !wstatus.selection) return;
    const ok = await wstatus.applyPatch({
      filePath: diff.path,
      staged: wstatus.selection.staged,
      hunkIndex: hunk,
      hunkHeader: diff.hunks[hunk]?.header,
      lineIndices: lines,
      action,
    });
    if (ok) lineSel = EMPTY_SELECTION;
  }

  function discard(hunk: number, lines?: number[]): void {
    if (!prefs.confirmDestructive) {
      void patch(hunk, "discard", lines);
      return;
    }
    pendingDiscard = { hunk, lines };
  }

  function confirmDiscard(): void {
    const p = pendingDiscard;
    pendingDiscard = null;
    if (p) void patch(p.hunk, "discard", p.lines);
  }

  const selectedLines = $derived(selectedIndices(lineSel));

  const fileDiffPath = $derived(
    splitPath(diff?.path ?? (working ? wstatus.selection?.path : store.selectedFile) ?? ""),
  );
  const position = $derived(t("diff.fileOf", { index: fileIndex + 1, total: fileTotal }));
  const canPrev = $derived(fileIndex > 0);
  const canNext = $derived(fileIndex >= 0 && fileIndex < fileTotal - 1);
  const numberFormat = $derived(new Intl.NumberFormat(i18n.locale));
</script>

<svelte:window onkeydown={onKeydown} />

<!-- highlight.js escapes the text it returns, so the HTML is safe. -->
<!-- eslint-disable svelte/no-at-html-tags -->
<!-- prettier-ignore -->
{#snippet code(line: DiffLine)}{@html lineHtml(line)}{/snippet}
<!-- eslint-enable svelte/no-at-html-tags -->

{#snippet gutter(no: number | null, line: DiffLine)}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <span class="g" class:pick={editable && isSelectable(line)} onclick={(e) => onGutter(line, e)}>
    {no ?? ""}
  </span>
{/snippet}

{#snippet hunkRow(header: string)}
  {@const hi = hunkByHeader.get(header) ?? -1}
  <div class="row hunk">
    <span class="htext">{header}</span>
    {#if editable && hi >= 0}
      <span class="hbtns">
        {#if staged}
          <button onclick={() => void patch(hi, "unstage")}>{t("diff.unstageHunk")}</button>
        {:else}
          <button onclick={() => void patch(hi, "stage")}>{t("diff.stageHunk")}</button>
          <button class="danger" onclick={() => discard(hi)}>{t("diff.discardHunk")}</button>
        {/if}
      </span>
    {/if}
  </div>
{/snippet}

{#snippet cell(line: DiffLine | null, side: "old" | "new")}
  {#if line}
    {@render gutter(side === "old" ? line.oldNo : line.newNo, line)}
    <!-- prettier-ignore -->
    <span class="c {line.kind}" class:fill={line.kind !== "context"} class:sel={lineSelected(line)}>{@render code(line)}</span>
  {:else}
    <span class="g"></span>
    <span class="c empty"></span>
  {/if}
{/snippet}

<section class="diff" class:embedded aria-label={t("diff.title")}>
  <header>
    {#if !embedded}
      <button class="icon" title={t("diff.close")} aria-label={t("diff.close")} onclick={close}>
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
    {/if}
    {#if change}<StatusBadge status={change.status} />{/if}
    <span class="file" title={diff?.path}>
      {#if diff?.oldPath}<span class="dir">{diff.oldPath} → </span>{/if}
      <span class="dir">{fileDiffPath.dir}</span><span class="name">{fileDiffPath.name}</span>
    </span>
    {#if lineage}
      <span class="lineage">
        <button
          class="icon"
          title={t("menu.fileHistory")}
          aria-label={t("menu.fileHistory")}
          onclick={openHistory}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.4" fill="none" />
            <path
              d="M8 4.8V8l2.2 1.4"
              stroke="currentColor"
              stroke-width="1.4"
              fill="none"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <button
          class="icon"
          title={t("menu.fileBlame")}
          aria-label={t("menu.fileBlame")}
          disabled={lineage.noBlame}
          onclick={openBlame}
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M3 4h10M3 8h6M3 12h8"
              stroke="currentColor"
              stroke-width="1.5"
              fill="none"
              stroke-linecap="round"
            />
          </svg>
        </button>
      </span>
    {/if}
    {#if change && !change.isBinary}
      <span class="counts">
        <span class="plus">+{numberFormat.format(change.additions)}</span>
        <span class="minus">−{numberFormat.format(change.deletions)}</span>
      </span>
    {/if}
    <span class="spacer"></span>
    {#if mode === "file"}
      <div class="modes" role="group" aria-label={t("diff.fileSide")}>
        {#each ["after", "before", "both"] as const as side (side)}
          <button
            class:active={fileSide === side}
            aria-pressed={fileSide === side}
            onclick={() => (fileSide = side)}
          >
            {t(`diff.file.${side}`)}
          </button>
        {/each}
      </div>
    {/if}
    {#if !embedded}
      <span class="pos">{position}</span>
      <button
        class="icon"
        title={t("diff.prevFile")}
        aria-label={t("diff.prevFile")}
        disabled={!canPrev}
        onclick={() => step(-1)}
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
        onclick={() => step(1)}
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
    {/if}
    <button
      class="ws"
      class:active={ignoreWs}
      aria-pressed={ignoreWs}
      title={t("diff.ignoreWhitespace.title")}
      onclick={toggleWhitespace}
    >
      {t("diff.ignoreWhitespace")}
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
      <button
        class:active={mode === "file"}
        aria-pressed={mode === "file"}
        title={t("diff.file.title")}
        onclick={() => setMode("file")}
      >
        {t("diff.file")}
      </button>
    </div>
  </header>

  {#if errorText}
    <div class="state error">{t("diff.error", { message: errorText })}</div>
  {:else if loading || !diff}
    <div class="state" aria-busy="true">{t("diff.loading")}</div>
  {:else if diff.submodule}
    <div class="state submodule">
      <strong>{t("submodule.changed")}</strong>
      <code>{rangeLabel(diff.submodule)}</code>
      <span>
        {diff.submodule.oldSha === null
          ? t("submodule.added")
          : diff.submodule.newSha === null
            ? t("submodule.removed")
            : t("submodule.moved")}
      </span>
    </div>
  {:else if diff.isBinary}
    <div class="state">{t("diff.binary")}</div>
  {:else if diff.hunks.length === 0}
    <div class="state">
      {ignoreWs ? t("diff.emptyWhitespace") : t("diff.empty")}
    </div>
  {:else}
    <div
      class="viewport"
      bind:this={viewport}
      bind:clientHeight={viewHeight}
      onscroll={() => viewport && (scrollTop = viewport.scrollTop)}
    >
      <div class="inner" class:split={mode === "split"}>
        {#if virtual}<div style:height="{start * ROW_HEIGHT}px"></div>{/if}
        {#if mode === "file"}
          {#each fSlice as line, i (start + i)}
            <div class="row f {line.kind}">
              <span class="g">
                {(fileSide === "before" ? line.oldNo : (line.newNo ?? line.oldNo)) ?? ""}
              </span>
              <!-- prettier-ignore -->
              <span class="m">{line.kind === "add" ? "+" : line.kind === "del" ? "-" : ""}</span>
              <span class="c">{@render code(line)}</span>
            </div>
          {:else}
            <div class="row meta">{t("diff.file.emptySide")}</div>
          {/each}
        {:else if mode === "unified"}
          {#each uSlice as row, i (start + i)}
            {#if row.kind === "hunk"}
              {@render hunkRow(row.header)}
            {:else}
              <div class="row u {row.line.kind}" class:sel={lineSelected(row.line)}>
                {@render gutter(row.line.oldNo, row.line)}
                {@render gutter(row.line.newNo, row.line)}
                <!-- prettier-ignore -->
                <span class="m">{row.line.kind === "add" ? "+" : row.line.kind === "del" ? "-" : ""}</span>
                <!-- prettier-ignore -->
                <span class="c">{#if row.line.kind === "meta"}{row.line.content}{:else}{@render code(row.line)}{/if}</span>
              </div>
            {/if}
          {/each}
        {:else}
          {#each sSlice as row, i (start + i)}
            {#if row.kind === "hunk"}
              {@render hunkRow(row.header)}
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

  {#if working && ignoreWs}
    <div class="notice">{t("diff.whitespaceNoStage")}</div>
  {:else if working && mode === "file"}
    <div class="notice">{t("diff.fileNoStage")}</div>
  {/if}

  {#if editable && lineSel.hunk !== null && selectedLines.length > 0}
    <div class="floating" role="toolbar" aria-label={t("diff.lineActions")}>
      <span class="fcount">{t("diff.linesSelected", { count: selectedLines.length })}</span>
      {#if staged}
        <button onclick={() => void patch(lineSel.hunk ?? 0, "unstage", selectedLines)}>
          {t("diff.unstageLines")}
        </button>
      {:else}
        <button onclick={() => void patch(lineSel.hunk ?? 0, "stage", selectedLines)}>
          {t("diff.stageLines")}
        </button>
        <button class="danger" onclick={() => discard(lineSel.hunk ?? 0, selectedLines)}>
          {t("diff.discardLines")}
        </button>
      {/if}
      <button class="ghost" onclick={() => (lineSel = EMPTY_SELECTION)}>
        {t("diff.clearLines")}
      </button>
    </div>
  {/if}
</section>

<ConfirmDialog
  open={pendingDiscard !== null}
  title={t("discard.title")}
  message={pendingDiscard?.lines ? t("diff.discardLines.message") : t("diff.discardHunk.message")}
  confirmLabel={t("staging.discard")}
  danger
  onconfirm={confirmDiscard}
  oncancel={() => (pendingDiscard = null)}
/>

<style>
  .diff {
    position: absolute;
    inset: 0;
    z-index: 5;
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
    font-size: calc(12px * var(--ui-scale, 1));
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
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .ws {
    padding: 3px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    white-space: nowrap;
    cursor: pointer;
  }
  .ws:hover {
    background: var(--hover);
  }
  .ws.active {
    background: var(--surface-3);
    color: var(--accent);
  }
  .diff.embedded {
    position: relative;
    inset: auto;
    z-index: auto;
    flex: 1;
    min-width: 0;
  }
  .viewport :global(.wd) {
    border-radius: 2px;
    color: inherit;
  }
  .row.u.add .c :global(.wd),
  .c.add :global(.wd) {
    background: color-mix(in srgb, var(--diff-add-fg) 38%, transparent);
  }
  .row.u.del .c :global(.wd),
  .c.del :global(.wd) {
    background: color-mix(in srgb, var(--diff-del-fg) 38%, transparent);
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
    font-size: calc(12px * var(--ui-scale, 1));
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
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .state.error {
    color: var(--diff-del-fg);
  }
  .state.submodule {
    align-content: center;
    justify-items: center;
    gap: 8px;
  }
  .state.submodule strong {
    color: var(--text);
  }
  .state.submodule code {
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--surface-3);
    color: var(--accent-2);
    font-size: calc(13px * var(--ui-scale, 1));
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
  .row.f {
    grid-template-columns: 52px 18px 1fr;
  }
  .row.f.add {
    background: var(--diff-add-bg);
  }
  .row.f.del {
    background: var(--diff-del-bg);
  }
  .row.f.add .m {
    color: var(--diff-add-fg);
  }
  .row.f.del .m {
    color: var(--diff-del-fg);
  }
  .row.f.add .c :global(.wd) {
    background: color-mix(in srgb, var(--diff-add-fg) 38%, transparent);
  }
  .row.f.del .c :global(.wd) {
    background: color-mix(in srgb, var(--diff-del-fg) 38%, transparent);
  }
  .lineage {
    display: inline-flex;
    opacity: 0;
    transition: opacity 0.12s;
  }
  header:hover .lineage,
  .lineage:focus-within {
    opacity: 1;
  }
  .row.u.meta .c {
    color: var(--text-faint);
    font-style: italic;
  }
  .row.hunk {
    display: flex;
    align-items: center;
    gap: 12px;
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
  .g.pick {
    cursor: pointer;
  }
  .g.pick:hover {
    background: var(--hover);
    color: var(--accent);
  }
  .row.sel,
  .c.sel {
    box-shadow: inset 3px 0 0 var(--accent);
    background-image: linear-gradient(
      color-mix(in srgb, var(--accent) 22%, transparent),
      color-mix(in srgb, var(--accent) 22%, transparent)
    );
  }
  .hbtns {
    display: inline-flex;
    gap: 6px;
  }
  .hbtns button,
  .floating button {
    padding: 0 8px;
    border: 1px solid var(--border-strong);
    border-radius: 4px;
    background: var(--surface-3);
    color: var(--accent);
    font: inherit;
    font-family: Inter, system-ui, sans-serif;
    font-size: calc(11px * var(--ui-scale, 1));
    line-height: 16px;
    cursor: pointer;
  }
  .hbtns button:hover,
  .floating button:hover {
    background: var(--hover);
  }
  .hbtns button.danger,
  .floating button.danger {
    color: var(--diff-del-fg);
  }
  .floating {
    position: absolute;
    left: 50%;
    bottom: 18px;
    transform: translateX(-50%);
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .floating button {
    padding: 3px 10px;
    line-height: 1.2;
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .floating button.ghost {
    color: var(--text-muted);
  }
  .fcount {
    color: var(--text-muted);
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
    font-size: calc(12px * var(--ui-scale, 1));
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
