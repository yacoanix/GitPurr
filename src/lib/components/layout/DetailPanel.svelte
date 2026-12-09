<script lang="ts">
  import { i18n, t } from "$lib/i18n";
  import Avatar from "$lib/components/common/Avatar.svelte";
  import FileList from "$lib/components/diff/FileList.svelte";
  import StagingPanel from "$lib/components/staging/StagingPanel.svelte";
  import { formatAbsolute, formatDate } from "$lib/components/graph/format";
  import { getDetail } from "$lib/stores/detail.svelte";
  import { getGraph } from "$lib/stores/graph.svelte";
  import { clampDetailWidth, prefs, savePrefs } from "$lib/stores/prefs.svelte";
  import { toggleDetail } from "$lib/stores/layout";
  import { withHint } from "$lib/stores/shortcuts";
  import { activeTab } from "$lib/stores/repos.svelte";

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
        {:else if store?.error}
          <p class="error">{t("detail.error", { message: store.error })}</p>
        {:else if !detail}
          <p class="hint" aria-busy="true">{t("detail.loading")}</p>
        {:else}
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
    background: var(--surface-1);
    border-left: 1px solid var(--border);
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
    width: 6px;
    z-index: 3;
    cursor: col-resize;
    touch-action: none;
    outline: none;
  }
  .grip:hover,
  .grip:focus-visible {
    background: var(--accent);
    opacity: 0.5;
  }
  h2 {
    margin: 0 0 10px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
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
