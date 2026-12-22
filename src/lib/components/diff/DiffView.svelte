<script lang="ts">
  import Loading from "#lib/components/common/Loading.svelte";
  import { i18n, t } from "#lib/i18n/index.ts";
  import type { DiffLine } from "#lib/api/diff.ts";
  import type { PatchAction } from "#lib/api/status.ts";
  import ConfirmDialog from "#lib/components/common/ConfirmDialog.svelte";
  import { getDetail } from "#lib/stores/detail.svelte.ts";
  import { getHistory } from "#lib/stores/history.svelte.ts";
  import { prefs, savePrefs, type DiffMode } from "#lib/stores/prefs.svelte.ts";
  import { getRepoStatus } from "#lib/stores/status.svelte.ts";
  import { SHORT_ENCODING_NAMES, TEXT_ENCODING_IDS, isTextEncodingId } from "#lib/api/encoding.ts";
  import {
    encodingFor,
    fileEncodingOverride,
    setFileEncodingOverride,
  } from "#lib/stores/encoding.svelte.ts";
  import { encodingKey } from "#lib/stores/encoding.ts";
  import { untrack } from "svelte";
  import { highlightLine, languageFor, MAX_HIGHLIGHT_LINES } from "./highlight";
  import { fileRows, splitRows, unifiedRows, type FileSide } from "./rows";
  import type { DiffSource } from "./source";
  import { createWordRanges, markRanges } from "./worddiff";
  import {
    EMPTY_SELECTION,
    blockSelection,
    buildLineIndex,
    isLineSelected,
    isSelectable,
    rangeSelection,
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
  /** The file shown, as the backend knows it: the encoding is chosen per file. */
  const encFile = $derived(
    source ? source.diffPath : working ? (wstatus.selection?.path ?? null) : store.selectedFile,
  );
  const encOverride = $derived(encFile ? fileEncodingOverride(path, encFile) : null);
  /** Changes whenever the encoding the file is read with changes (override or settings). */
  const encSig = $derived(encFile ? encodingKey(encodingFor(path, encFile)) : "");

  function pickEncoding(event: Event): void {
    if (!encFile) return;
    const value = (event.currentTarget as HTMLSelectElement).value;
    setFileEncodingOverride(path, encFile, isTextEncodingId(value) ? value : null);
  }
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
      (diff.status === "added" ||
        diff.status === "modified" ||
        diff.status === "deleted" ||
        // A staged rename with edits: lines are unstaged at the new path.
        diff.status === "renamed"),
  );
  const lineIndex = $derived(editable && diff ? buildLineIndex(diff.hunks) : new Map());
  const hunkByHeader = $derived(new Map((diff?.hunks ?? []).map((h, i) => [h.header, i] as const)));

  /** Lines under the pointer while picking; applied on mouse up. */
  let lineSel = $state.raw<LineSelection>(EMPTY_SELECTION);
  /** A pick in progress (mouse down on a changed line, not released yet). */
  let drag = $state.raw<{ hunk: number; anchor: number } | null>(null);
  /** The diff a patch was sent from: picking stays locked until a fresh one replaces it. */
  let submittedFrom = $state.raw<object | null>(null);
  /** `hunk: null` discards the whole file. */
  let pendingDiscard = $state.raw<{ hunk: number | null } | null>(null);
  const locked = $derived(wstatus.busy || (diff !== null && submittedFrom === diff));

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
    drag = null;
    submittedFrom = null;
    if (viewport) {
      viewport.scrollTop = 0;
      scrollTop = 0;
    }
  });

  // A new diff (after a refresh) invalidates every line index: drop any pick in progress.
  $effect(() => {
    void diff;
    lineSel = EMPTY_SELECTION;
    drag = null;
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
  let encSeen = untrack(() => `${encFile}\0${encSig}`);
  $effect(() => {
    const ws = prefs.diffIgnoreWhitespace;
    const full = prefs.diffMode === "file";
    // Another file shown re-reads with its own encoding: only a change of the same file counts.
    const enc = `${encFile}\0${encSig}`;
    const encChanged = enc !== encSeen && enc.split("\0")[0] === encSeen.split("\0")[0];
    if (ws === wsSeen && full === fullSeen && !encChanged) {
      encSeen = enc;
      return;
    }
    wsSeen = ws;
    fullSeen = full;
    encSeen = enc;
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
      if (drag) {
        drag = null;
        lineSel = EMPTY_SELECTION;
      } else close();
    } else if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      step(event.key === "ArrowUp" ? -1 : 1);
    }
  }

  /** Mouse down on a changed line starts a pick; shift picks the whole block of changes. */
  function startPick(line: DiffLine, event: MouseEvent): void {
    if (event.button !== 0 || !editable || !diff || locked || !isSelectable(line)) return;
    const ref = lineIndex.get(line);
    if (!ref) return;
    event.preventDefault();
    if (event.shiftKey) {
      lineSel = blockSelection(diff.hunks, ref.hunk, ref.line);
      void commitPick();
      return;
    }
    drag = { hunk: ref.hunk, anchor: ref.line };
    lineSel = rangeSelection(diff.hunks, ref.hunk, ref.line, ref.line);
  }

  /** The pointer moved over another line while picking. */
  function extendPick(line: DiffLine | null): void {
    if (!drag || !diff || !line) return;
    const ref = lineIndex.get(line);
    if (!ref || ref.hunk !== drag.hunk) return;
    lineSel = rangeSelection(diff.hunks, drag.hunk, drag.anchor, ref.line);
  }

  /** Mouse up: the picked lines are staged (or unstaged) in one patch. */
  async function commitPick(): Promise<void> {
    const sel = lineSel;
    drag = null;
    if (sel.hunk === null || sel.lines.size === 0) {
      lineSel = EMPTY_SELECTION;
      return;
    }
    await patch(sel.hunk, staged ? "unstage" : "stage", selectedIndices(sel));
  }

  function lineSelected(line: DiffLine): boolean {
    const ref = lineIndex.get(line);
    return !!ref && isLineSelected(lineSel, ref.hunk, ref.line);
  }

  /** Whether a line shows a checked marker: staged lines are checked until being unpicked. */
  function marked(line: DiffLine): boolean {
    return staged ? !lineSelected(line) : lineSelected(line);
  }

  function canPick(line: DiffLine | null): boolean {
    return editable && !locked && !!line && isSelectable(line);
  }

  async function patch(hunk: number, action: PatchAction, lines?: number[]): Promise<void> {
    if (!diff || !wstatus.selection || locked) return;
    const from = diff;
    submittedFrom = from;
    await wstatus.applyPatch({
      filePath: from.path,
      staged: wstatus.selection.staged,
      hunkIndex: hunk,
      hunkHeader: from.hunks[hunk]?.header,
      lineIndices: lines,
      action,
    });
    lineSel = EMPTY_SELECTION;
    // The refresh after the patch normally replaces the diff; never stay locked if it did not.
    setTimeout(() => {
      if (submittedFrom === from) submittedFrom = null;
    }, 2000);
  }

  function discardHunk(hunk: number): void {
    if (!prefs.confirmDestructive) void patch(hunk, "discard");
    else pendingDiscard = { hunk };
  }

  function discardFile(): void {
    if (!change) return;
    if (!prefs.confirmDestructive) void wstatus.discard([change]);
    else pendingDiscard = { hunk: null };
  }

  function confirmDiscard(): void {
    const p = pendingDiscard;
    pendingDiscard = null;
    if (!p) return;
    if (p.hunk === null) {
      if (change) void wstatus.discard([change]);
    } else void patch(p.hunk, "discard");
  }

  const fileDiffPath = $derived(
    splitPath(diff?.path ?? (working ? wstatus.selection?.path : store.selectedFile) ?? ""),
  );
  const position = $derived(t("diff.fileOf", { index: fileIndex + 1, total: fileTotal }));
  const canPrev = $derived(fileIndex > 0);
  const canNext = $derived(fileIndex >= 0 && fileIndex < fileTotal - 1);
  const numberFormat = $derived(new Intl.NumberFormat(i18n.locale));
</script>

<svelte:window
  onkeydown={onKeydown}
  onmouseup={() => drag && void commitPick()}
  onblur={() => {
    drag = null;
    lineSel = EMPTY_SELECTION;
  }}
/>

<!-- highlight.js escapes the text it returns, so the HTML is safe. -->
<!-- eslint-disable svelte/no-at-html-tags -->
<!-- prettier-ignore -->
{#snippet code(line: DiffLine)}{@html lineHtml(line)}{/snippet}
<!-- eslint-enable svelte/no-at-html-tags -->

{#snippet gutter(no: number | null, line: DiffLine)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <span class="g" class:pick={canPick(line)} onmousedown={(e) => startPick(line, e)}>
    {no ?? ""}
  </span>
{/snippet}

<!-- The per-line checkbox: filled when the line is staged (or about to be); click to toggle it. -->
{#snippet mark(line: DiffLine | null)}
  {#if line && isSelectable(line)}
    {@const on = marked(line)}
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <span
      class="mk"
      class:pick={canPick(line)}
      class:on
      role="checkbox"
      aria-checked={on}
      aria-label={staged ? t("diff.unstageLine") : t("diff.stageLine")}
      title={staged ? t("diff.unstageLine") : t("diff.stageLine")}
      onmousedown={(e) => startPick(line, e)}
    ></span>
  {:else}
    <span class="mk"></span>
  {/if}
{/snippet}

{#snippet hunkRow(header: string)}
  {@const hi = hunkByHeader.get(header) ?? -1}
  <div class="row hunk">
    {#if editable && hi >= 0}
      <button
        class="mk hk pick"
        class:on={staged}
        disabled={locked}
        role="checkbox"
        aria-checked={staged}
        aria-label={staged ? t("diff.unstageHunk") : t("diff.stageHunk")}
        title={staged ? t("diff.unstageHunk") : t("diff.stageHunk")}
        onclick={() => void patch(hi, staged ? "unstage" : "stage")}
      ></button>
    {/if}
    <span class="htext">{header}</span>
    {#if editable && hi >= 0 && !staged}
      <span class="hbtns">
        <button class="danger" disabled={locked} onclick={() => discardHunk(hi)}>
          {t("diff.discardHunk")}
        </button>
      </span>
    {/if}
  </div>
{/snippet}

{#snippet cell(line: DiffLine | null, side: "old" | "new")}
  {#if line}
    {#if editable}{@render mark(line)}{/if}
    {@render gutter(side === "old" ? line.oldNo : line.newNo, line)}
    <!-- prettier-ignore -->
    <span class="c {line.kind}" class:fill={line.kind !== "context"} class:sel={lineSelected(line)}>{@render code(line)}</span>
  {:else}
    {#if editable}<span class="mk"></span>{/if}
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
      {#if diff?.oldPath}<span class="dir old">{diff.oldPath} → </span>{/if}
      <!-- Right-to-left so the directory is cut from the left; the mark keeps the slash last. -->
      <span class="dir">{fileDiffPath.dir}&lrm;</span><span class="name">{fileDiffPath.name}</span>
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
    {#if working && !staged && change && !embedded}
      <button
        class="ws danger"
        disabled={locked}
        title={t("staging.discard")}
        aria-label={t("staging.discard")}
        onclick={discardFile}
      >
        <svg class="ic" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.5 8.5h6l.5-8.5"
            stroke="currentColor"
            stroke-width="1.4"
            fill="none"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        <span class="lbl">{t("staging.discard")}</span>
      </button>
    {/if}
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
    {#if encFile && !diff?.submodule}
      <select
        class="enc"
        class:active={encOverride !== null}
        value={encOverride ?? ""}
        title={`${t("diff.encoding")}: ${encOverride ? t(`encoding.${encOverride}`) : t("diff.encoding.default")}\n${t("diff.encoding.title")}`}
        aria-label={t("diff.encoding")}
        onchange={pickEncoding}
      >
        <option value="" title={t("diff.encoding.default")}>
          {t("diff.encoding.short.default")}
        </option>
        {#each TEXT_ENCODING_IDS as id (id)}
          <option value={id} title={t(`encoding.${id}`)}>
            {id === "auto" ? t("encoding.short.auto") : SHORT_ENCODING_NAMES[id]}
          </option>
        {/each}
      </select>
    {/if}
    <button
      class="ws"
      class:active={ignoreWs}
      aria-pressed={ignoreWs}
      title={t("diff.ignoreWhitespace.title")}
      aria-label={t("diff.ignoreWhitespace")}
      onclick={toggleWhitespace}
    >
      <svg class="ic" viewBox="0 0 16 16" aria-hidden="true">
        <path
          d="M2.5 9.5v3h11v-3M5 6.5l-2 2 2 2M11 6.5l2 2-2 2M3 8.5h10"
          stroke="currentColor"
          stroke-width="1.4"
          fill="none"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
      <span class="lbl">{t("diff.ignoreWhitespace")}</span>
    </button>
    <div class="modes" role="group">
      <button
        class:active={mode === "unified"}
        aria-pressed={mode === "unified"}
        title={t("diff.unified")}
        aria-label={t("diff.unified")}
        onclick={() => setMode("unified")}
      >
        <svg class="ic" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M2.5 4h11M2.5 8h11M2.5 12h11"
            stroke="currentColor"
            stroke-width="1.5"
            fill="none"
            stroke-linecap="round"
          />
        </svg>
        <span class="lbl">{t("diff.unified")}</span>
      </button>
      <button
        class:active={mode === "split"}
        aria-pressed={mode === "split"}
        title={t("diff.split")}
        aria-label={t("diff.split")}
        onclick={() => setMode("split")}
      >
        <svg class="ic" viewBox="0 0 16 16" aria-hidden="true">
          <rect
            x="2.5"
            y="3"
            width="11"
            height="10"
            rx="1.5"
            stroke="currentColor"
            stroke-width="1.4"
            fill="none"
          />
          <path d="M8 3v10" stroke="currentColor" stroke-width="1.4" />
        </svg>
        <span class="lbl">{t("diff.split")}</span>
      </button>
      <button
        class:active={mode === "file"}
        aria-pressed={mode === "file"}
        title={t("diff.file.title")}
        aria-label={t("diff.file")}
        onclick={() => setMode("file")}
      >
        <svg class="ic" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M4 2.5h5l3 3v8H4zM9 2.5v3h3"
            stroke="currentColor"
            stroke-width="1.4"
            fill="none"
            stroke-linejoin="round"
          />
        </svg>
        <span class="lbl">{t("diff.file")}</span>
      </button>
    </div>
  </header>

  {#if errorText}
    <div class="state error">{t("diff.error", { message: errorText })}</div>
  {:else if loading || !diff}
    <div class="state"><Loading text={t("diff.loading")} /></div>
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
      class:dragging={drag !== null}
      bind:this={viewport}
      bind:clientHeight={viewHeight}
      onscroll={() => viewport && (scrollTop = viewport.scrollTop)}
    >
      <div class="inner" class:split={mode === "split"} class:edit={editable}>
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
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div
                class="row u {row.line.kind}"
                class:sel={lineSelected(row.line)}
                class:stageable={canPick(row.line)}
                onmouseenter={() => extendPick(row.line)}
              >
                {#if editable}{@render mark(row.line)}{/if}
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
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <span
                  class="half left"
                  class:stageable={canPick(row.left)}
                  onmouseenter={() => extendPick(row.left)}
                >
                  {@render cell(row.left, "old")}
                </span>
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <span
                  class="half right"
                  class:stageable={canPick(row.right)}
                  onmouseenter={() => extendPick(row.right)}
                >
                  {@render cell(row.right, "new")}
                </span>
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
</section>

<ConfirmDialog
  open={pendingDiscard !== null}
  title={t("discard.title")}
  message={pendingDiscard?.hunk === null
    ? t("discard.message.one", { name: diff?.path ?? "" })
    : t("diff.discardHunk.message")}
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
    container-type: inline-size;
  }
  header > :global(*) {
    flex-shrink: 0;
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
  header > .file {
    flex: 0 1 auto;
    min-width: 0;
    display: flex;
    white-space: nowrap;
  }
  .dir {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-faint);
    /* Cut the directory from the left so the file name stays readable. */
    direction: rtl;
    text-align: left;
  }
  .dir.old {
    direction: ltr;
  }
  .name {
    flex-shrink: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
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
    white-space: nowrap;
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
  .ws {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .ic {
    display: none;
    width: 14px;
    height: 14px;
  }
  /* Narrow header: the text buttons become icon buttons (the label stays as tooltip). */
  @container (max-width: 880px) {
    .ic {
      display: block;
    }
    .lbl {
      display: none;
    }
    .ws {
      padding: 3px 7px;
    }
    .modes button {
      padding: 3px 7px;
    }
  }
  .enc {
    max-width: 130px;
    padding: 3px 6px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text-muted);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .enc.active {
    color: var(--accent);
  }
  .enc:hover {
    background: var(--hover);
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
    white-space: nowrap;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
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
  .inner.edit .row.u {
    grid-template-columns: 24px 52px 52px 18px 1fr;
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
  .inner.edit .half {
    grid-template-columns: 24px 48px minmax(0, 1fr);
  }
  .half.right {
    border-left: 1px solid var(--border);
  }
  .g.pick {
    cursor: pointer;
  }
  .g.pick:hover {
    color: var(--accent);
  }
  /* Per-line checkbox gutter. */
  .mk {
    position: relative;
    display: block;
    width: 24px;
    height: 20px;
    padding: 0;
    border: none;
    background: transparent;
    user-select: none;
  }
  .mk[role="checkbox"]::before {
    content: "";
    position: absolute;
    left: 6px;
    top: 4px;
    box-sizing: border-box;
    width: 12px;
    height: 12px;
    border: 1.5px solid var(--border-strong);
    border-radius: 3px;
    background: transparent;
  }
  .mk.on::before {
    border-color: var(--accent);
    background: var(--accent);
  }
  .mk.on::after {
    content: "";
    position: absolute;
    left: 9.5px;
    top: 6px;
    width: 3px;
    height: 6px;
    border: solid var(--bg);
    border-width: 0 1.5px 1.5px 0;
    transform: rotate(45deg);
  }
  .mk.pick {
    cursor: pointer;
  }
  .mk.pick:hover::before,
  .row.stageable:hover .mk::before,
  .half.stageable:hover .mk::before {
    border-color: var(--accent);
  }
  .mk:disabled {
    cursor: default;
  }
  .row.hunk .mk.hk {
    flex-shrink: 0;
    margin-left: -12px;
  }
  .row.stageable:hover,
  .half.stageable:hover .c {
    background-image: linear-gradient(
      color-mix(in srgb, var(--accent) 12%, transparent),
      color-mix(in srgb, var(--accent) 12%, transparent)
    );
  }
  .row.stageable,
  .half.stageable {
    cursor: pointer;
  }
  .viewport.dragging {
    cursor: pointer;
    user-select: none;
  }
  .row.sel,
  .row.sel:hover,
  .c.sel,
  .half.stageable:hover .c.sel {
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
  .hbtns button {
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
  .hbtns button:hover:not(:disabled) {
    background: var(--hover);
  }
  .hbtns button.danger,
  .ws.danger {
    color: var(--diff-del-fg);
  }
  .ws:disabled,
  .hbtns button:disabled {
    opacity: 0.4;
    cursor: default;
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
