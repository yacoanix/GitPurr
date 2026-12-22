<script lang="ts">
  import Loading from "#lib/components/common/Loading.svelte";
  import { i18n, t } from "#lib/i18n/index.ts";
  import Avatar from "#lib/components/common/Avatar.svelte";
  import FileList from "#lib/components/diff/FileList.svelte";
  import StagingPanel from "#lib/components/staging/StagingPanel.svelte";
  import { formatAbsolute, formatDate } from "#lib/components/graph/format.ts";
  import { getDetail } from "#lib/stores/detail.svelte.ts";
  import { getGraph } from "#lib/stores/graph.svelte.ts";
  import { showContextMenu } from "#lib/stores/menuactions.ts";
  import type { FileChange } from "#lib/api/diff.ts";
  import { clampDetailWidth, prefs, savePrefs } from "#lib/stores/prefs.svelte.ts";
  import { toggleDetail } from "#lib/stores/layout.ts";
  import { withHint } from "#lib/stores/shortcuts.ts";
  import { activeTab } from "#lib/stores/repos.svelte.ts";

  const BODY_COLLAPSE_CHARS = 280;
  const BODY_COLLAPSE_LINES = 6;

  const tab = $derived(activeTab());
  const graph = $derived(tab ? getGraph(tab.id) : null);
  const store = $derived(tab ? getDetail(tab.id) : null);
  const detail = $derived(store?.detail ?? null);
  const commit = $derived(graph?.selectedCommit ?? null);
  const wip = $derived(graph?.wipSelected ?? false);

  let windowWidth = $state(1280);
  let dragWidth = $state<number | null>(null);
  const width = $derived(clampDetailWidth(dragWidth ?? prefs.detailWidth, windowWidth));
  const collapsed = $derived(prefs.detailCollapsed);

  let copied = $state(false);
  let bodyExpanded = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let now = $state(Date.now());

  $effect(() => {
    store?.request(graph?.selectedSha ?? null);
  });

  /** The selected commit is a stash: its untracked files are listed too. */
  const stashSha = $derived.by(() => {
    const sha = graph?.selectedSha ?? null;
    return sha && tab?.refs?.stashes.some((s) => s.sha === sha) ? sha : null;
  });

  $effect(() => {
    void store?.loadUntracked(stashSha);
  });

  const tagInfo = $derived(store?.tag ?? null);
  const tagTime = $derived(
    tagInfo?.taggerTime != null ? formatAbsolute(tagInfo.taggerTime, i18n.locale) : "",
  );

  $effect(() => {
    void detail?.sha;
    bodyExpanded = false;
    now = Date.now();
  });

  const longBody = $derived(
    !!detail &&
      (detail.body.length > BODY_COLLAPSE_CHARS ||
        detail.body.split("\n").length > BODY_COLLAPSE_LINES),
  );
  const addRatio = $derived.by(() => {
    const total = (detail?.stats.additions ?? 0) + (detail?.stats.deletions ?? 0);
    return total === 0 ? 0 : ((detail?.stats.additions ?? 0) / total) * 100;
  });
  const sameCommitter = $derived(
    !!detail &&
      detail.committerName === detail.authorName &&
      detail.committerEmail === detail.authorEmail,
  );
  const relative = $derived(detail ? formatDate(detail.authorTime, now, i18n.locale, t) : "");
  const absolute = $derived(detail ? formatAbsolute(detail.authorTime, i18n.locale) : "");

  const compare = $derived(store?.compare ?? null);
  const compareStats = $derived(compare?.stats ?? null);

  /** Right click on a file: history and blame as of the shown commit (the target when comparing). */
  function fileMenu(file: FileChange, event: MouseEvent): void {
    if (!tab) return;
    const sha = compare ? compare.to.sha : (detail?.sha ?? null);
    showContextMenu(event, tab.id, { type: "file", filePath: file.path, status: file.status, sha });
  }

  function swapCompare(): void {
    if (compare) void store?.startCompare(compare.to.sha, compare.from.sha);
  }

  async function copySha(): Promise<void> {
    if (!detail) return;
    try {
      await navigator.clipboard.writeText(detail.sha);
    } catch {
      return;
    }
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), 1500);
  }

  function resizeStart(event: PointerEvent): void {
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = width;
    const move = (e: PointerEvent) => {
      dragWidth = clampDetailWidth(startWidth + (startX - e.clientX), windowWidth);
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", up);
      if (dragWidth !== null) {
        prefs.detailWidth = dragWidth;
        savePrefs();
      }
      dragWidth = null;
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", up);
  }

  function resizeKey(event: KeyboardEvent): void {
    const step = event.key === "ArrowLeft" ? 16 : event.key === "ArrowRight" ? -16 : 0;
    if (!step) return;
    event.preventDefault();
    prefs.detailWidth = clampDetailWidth(width + step, windowWidth);
    savePrefs();
  }
</script>

<svelte:window bind:innerWidth={windowWidth} />

<aside
  class="detail"
  class:collapsed
  class:dragging={dragWidth !== null}
  style:width="{collapsed ? 0 : width}px"
  aria-hidden={collapsed}
>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="grip"
    role="separator"
    aria-orientation="vertical"
    aria-label={t("detail.resize")}
    aria-valuenow={width}
    tabindex="0"
    onpointerdown={resizeStart}
    onkeydown={resizeKey}
  ></div>
  <div class="inner" style:width="{width}px">
    {#if wip && tab}
      <StagingPanel path={tab.id} />
    {:else}
      <div class="scroll">
        <h2>{t("detail.title")}</h2>
        {#if !commit}
          <p class="hint">{t("detail.empty")}</p>
        {:else if store?.comparing}
          <div class="cmp-head">
            <span class="cmp-title">
              {t("compare.heading", {
                from: (store.compareFrom ?? "").slice(0, 7),
                to: (store.compareTo ?? "").slice(0, 7),
              })}
            </span>
            <button class="cmp-btn" disabled={!compare} onclick={swapCompare}>
              {t("compare.swap")}
            </button>
            <button class="cmp-btn primary" onclick={() => store.exitCompare()}>
              {t("compare.exit")}
            </button>
          </div>
          {#if store.compareError}
            <p class="error">{t("compare.error", { message: store.compareError })}</p>
          {:else if !compare}
            <p class="hint"><Loading text={t("compare.loading")} /></p>
          {:else}
            {#each [{ label: t("compare.base"), commit: compare.from }, { label: t("compare.target"), commit: compare.to }] as side (side.label)}
              <div class="cmp-side">
                <span class="cmp-label">{side.label}</span>
                <button class="parent" onclick={() => void graph?.selectSha(side.commit.sha)}>
                  {side.commit.shortSha}
                </button>
                <span class="cmp-summary" title={side.commit.summary}>{side.commit.summary}</span>
                <span class="faint">{side.commit.authorName}</span>
              </div>
            {/each}
            <div class="stats">
              {#if compareStats && compareStats.filesChanged === 0}
                <span>{t("compare.identical")}</span>
              {:else if compareStats}
                <span>
                  {compareStats.filesChanged === 1
                    ? t("detail.files.one")
                    : t("detail.files", { count: compareStats.filesChanged })},
                  <span class="plus">+{compareStats.additions}</span>
                  <span class="minus">−{compareStats.deletions}</span>
                </span>
              {/if}
            </div>
            {#if compare.files.length > 0}
              <FileList
                files={compare.files}
                selected={store.selectedFile}
                onselect={(path) => void store.selectFile(path)}
                oncontext={fileMenu}
              />
            {/if}
          {/if}
        {:else if store?.error}
          <p class="error">{t("detail.error", { message: store.error })}</p>
        {:else if !detail}
          <p class="hint"><Loading text={t("detail.loading")} /></p>
        {:else}
          {#if tagInfo || store?.tagError}
            <section class="tag-info" aria-label={t("detail.tag")}>
              {#if tagInfo}
                <div class="tag-head">
                  <span class="tag">{tagInfo.name}</span>
                  <span class="faint">
                    {tagInfo.annotated ? t("detail.tag.annotated") : t("detail.tag.lightweight")}
                  </span>
                </div>
                {#if tagInfo.annotated}
                  {#if tagInfo.taggerName}
                    <div class="tag-tagger">
                      {t("detail.tag.tagger", { name: tagInfo.taggerName })}
                      {#if tagTime}<span class="faint"> · {tagTime}</span>{/if}
                    </div>
                  {/if}
                  {#if tagInfo.message}<div class="body">{tagInfo.message}</div>{/if}
                {/if}
              {:else}
                <p class="error">{t("detail.tag.error", { message: store?.tagError ?? "" })}</p>
              {/if}
            </section>
          {/if}
          <p class="summary">{detail.summary}</p>
          {#if commit.isMerge}<span class="tag">{t("detail.merge")}</span>{/if}
          {#if commit.isStash}<span class="tag">{t("detail.stash")}</span>{/if}
          {#if detail.body}
            <div class="body" class:clamped={longBody && !bodyExpanded}>{detail.body}</div>
            {#if longBody}
              <button class="link" onclick={() => (bodyExpanded = !bodyExpanded)}>
                {bodyExpanded ? t("detail.showLess") : t("detail.showMore")}
              </button>
            {/if}
          {/if}

          <div class="author">
            <Avatar name={detail.authorName} email={detail.authorEmail} size={32} />
            <div class="who">
              <div class="name">{detail.authorName}</div>
              <div class="email">{detail.authorEmail}</div>
            </div>
          </div>
          <div class="date" title={absolute}>
            {relative}{#if relative !== absolute}<span class="faint"> · {absolute}</span>{/if}
          </div>
          {#if !sameCommitter}
            <div class="committer">
              <span>{t("detail.committer", { name: detail.committerName })}</span>
              <span class="faint">{formatAbsolute(detail.committerTime, i18n.locale)}</span>
            </div>
          {/if}

          <dl>
            <dt>{t("detail.sha")}</dt>
            <dd class="sha">
              <code>{detail.sha}</code>
              <button class="copy" onclick={copySha}>
                {copied ? t("detail.copied") : t("detail.copy")}
              </button>
            </dd>
            <dt>{t("detail.parents")}</dt>
            <dd class="parents">
              {#each detail.parents as parent (parent)}
                <button class="parent" onclick={() => void graph?.selectSha(parent)}>
                  {parent.slice(0, 7)}
                </button>
              {:else}
                <span class="faint">{t("detail.noParents")}</span>
              {/each}
            </dd>
          </dl>

          <div class="stats">
            {#if detail.stats.filesChanged === 0}
              <span>{t("detail.filesNone")}</span>
            {:else}
              <span>
                {detail.stats.filesChanged === 1
                  ? t("detail.files.one")
                  : t("detail.files", { count: detail.stats.filesChanged })},
                <span class="plus">+{detail.stats.additions}</span>
                <span class="minus">−{detail.stats.deletions}</span>
              </span>
              <div class="ratio" aria-hidden="true">
                <span class="r-add" style:width="{addRatio}%"></span>
                <span class="r-del" style:width="{100 - addRatio}%"></span>
              </div>
            {/if}
          </div>

          {#if store && detail.files.length > 0}
            <FileList
              files={detail.files}
              selected={store.selectedFile}
              onselect={(path) => void store.selectFile(path)}
              oncontext={fileMenu}
            />
          {/if}
          {#if store && store.untracked.length > 0}
            <h3 class="untracked-title">
              {t("detail.stash.untracked", { count: store.untracked.length })}
            </h3>
            <FileList
              files={store.untracked}
              selected={store.selectedFile}
              onselect={(path) => void store.selectFile(path)}
              showToggle={false}
            />
          {/if}
        {/if}
      </div>
    {/if}
  </div>
</aside>
{#if collapsed}
  <button
    class="edge"
    class:active={wip || commit !== null}
    title={withHint(t("detail.expand"), "toggleDetail")}
    aria-label={t("detail.expand")}
    onclick={toggleDetail}
  >
    <span aria-hidden="true">‹</span>
  </button>
{/if}

<style>
  .detail {
    position: relative;
    flex-shrink: 0;
    display: flex;
    overflow: hidden;
    background: var(--pane-side, var(--surface-1));
    border-left: 1px solid var(--border-strong);
    transition:
      width 0.16s ease,
      border-color 0.16s ease;
  }
  .detail.dragging {
    transition: none;
    overflow: visible;
  }
  .detail.collapsed {
    border-left-color: transparent;
  }
  .inner {
    flex-shrink: 0;
    display: flex;
    min-width: 0;
    height: 100%;
  }
  .edge {
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: 14px;
    padding: 0;
    border: none;
    border-left: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
    cursor: pointer;
    animation: edge-in 0.16s ease-out;
  }
  .edge:hover,
  .edge.active {
    background: var(--surface-3);
    color: var(--accent);
  }
  @keyframes edge-in {
    from {
      opacity: 0;
    }
  }
  .scroll {
    flex: 1;
    min-width: 0;
    padding: 14px;
    overflow-y: auto;
  }
  .grip {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: 8px;
    z-index: 3;
    cursor: col-resize;
    touch-action: none;
    outline: none;
  }
  .grip:hover,
  .grip:focus-visible {
    background: var(--accent);
    opacity: 0.7;
  }
  h2 {
    margin: 0 0 10px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .cmp-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-bottom: 10px;
  }
  .cmp-title {
    flex: 1 1 100%;
    font-size: calc(14px * var(--ui-scale, 1));
    font-weight: 600;
    font-family: var(--diff-font, "JetBrains Mono", Consolas, monospace);
  }
  .cmp-btn {
    padding: 3px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .cmp-btn:hover:not(:disabled) {
    background: var(--hover);
  }
  .cmp-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .cmp-btn.primary {
    border-color: var(--accent);
    color: var(--accent);
  }
  .cmp-side {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin-bottom: 4px;
    font-size: calc(12.5px * var(--ui-scale, 1));
  }
  .cmp-label {
    flex-shrink: 0;
    min-width: 44px;
    color: var(--text-faint);
  }
  .cmp-summary {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    margin: 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .error {
    margin: 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--diff-del-fg);
  }
  .summary {
    margin: 0 0 8px;
    font-size: calc(14px * var(--ui-scale, 1));
    font-weight: 600;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .tag {
    display: inline-block;
    margin-bottom: 8px;
    margin-right: 6px;
    padding: 1px 8px;
    border-radius: 8px;
    background: var(--surface-3);
    color: var(--accent-2);
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .tag-info {
    margin-bottom: 10px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-2);
  }
  .tag-head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .tag-head .tag {
    margin-bottom: 0;
  }
  .tag-tagger {
    margin: 4px 0;
    font-size: calc(12.5px * var(--ui-scale, 1));
  }
  .untracked-title {
    margin: 12px 0 4px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .body {
    margin: 0 0 4px;
    font-size: calc(12.5px * var(--ui-scale, 1));
    line-height: 1.5;
    color: var(--text-muted);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .body.clamped {
    max-height: 7.5em;
    overflow: hidden;
    mask-image: linear-gradient(to bottom, #000 60%, transparent);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .author {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 12px;
  }
  .who {
    min-width: 0;
  }
  .name {
    font-size: calc(13px * var(--ui-scale, 1));
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .email {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .date,
  .committer {
    margin-top: 6px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .committer {
    display: flex;
    flex-direction: column;
  }
  .faint {
    color: var(--text-faint);
  }
  dl {
    margin: 6px 0 0;
  }
  dt {
    margin-top: 10px;
    font-size: calc(11px * var(--ui-scale, 1));
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-faint);
  }
  dd {
    margin: 2px 0 0;
    font-size: calc(13px * var(--ui-scale, 1));
    overflow-wrap: anywhere;
  }
  code {
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .sha {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }
  .copy {
    padding: 2px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .copy:hover {
    background: var(--hover);
  }
  .parents {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .parent {
    padding: 1px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .parent:hover {
    background: var(--hover);
  }
  .stats {
    margin: 16px 0 8px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
    font-size: calc(12.5px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .plus {
    color: var(--diff-add-fg);
    font-weight: 600;
  }
  .minus {
    color: var(--diff-del-fg);
    font-weight: 600;
  }
  .ratio {
    display: flex;
    height: 4px;
    margin-top: 6px;
    border-radius: 2px;
    overflow: hidden;
    background: var(--surface-3);
  }
  .r-add {
    background: var(--diff-add-fg);
  }
  .r-del {
    background: var(--diff-del-fg);
  }
</style>
