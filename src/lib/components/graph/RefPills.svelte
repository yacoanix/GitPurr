<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import type { RefLabel } from "#lib/api/graph.ts";
  import { drag, beginDrag } from "#lib/stores/dnd.svelte.ts";
  import { showContextMenu, showDropMenu } from "#lib/stores/menuactions.ts";
  import { getDetail } from "#lib/stores/detail.svelte.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { switchToRemoteAndPull } from "#lib/stores/branchactions.ts";
  import { repos } from "#lib/stores/repos.svelte.ts";
  import { openPrDetail } from "#lib/stores/prdialogs.svelte.ts";
  import { getPullRequests } from "#lib/stores/pullrequests.svelte.ts";
  import { prForRef } from "#lib/stores/pullrequests.ts";
  import { rowMetrics } from "./rowheight.svelte";
  import { dropKey, type DragSource } from "./dnd";
  import type { MenuTarget } from "./menus";
  import { fitPills, groupRefs, pillState, prBadgeWidth, type RefPill } from "./refs";

  interface Props {
    path: string;
    refs: RefLabel[];
    /** Lane color index of the commit. */
    color: number;
    width: number;
  }

  let { path, refs, color, width }: Props = $props();

  function sourceOf(pill: RefPill): DragSource | null {
    if (pill.localName) return { name: pill.localName, remote: false };
    if (pill.remoteRef) return { name: pill.remoteRef, remote: true };
    return null;
  }

  function targetOf(pill: RefPill): MenuTarget | null {
    if (pill.localName) {
      return {
        type: "local",
        name: pill.localName,
        isCurrent: pill.current,
        remoteRef: pill.remoteRef,
      };
    }
    if (pill.remoteRef) {
      const slash = pill.remoteRef.indexOf("/");
      return {
        type: "remote",
        fullName: pill.remoteRef,
        remote: pill.remoteRef.slice(0, slash),
        name: pill.remoteRef.slice(slash + 1),
      };
    }
    if (pill.tagName) return { type: "tag", name: pill.tagName };
    if (pill.stash) {
      const index = /^stash@\{(\d+)\}$/.exec(pill.label)?.[1];
      if (index !== undefined) return { type: "stash", index: Number(index), message: "" };
    }
    return null;
  }

  function onContextMenu(event: MouseEvent, pill: RefPill): void {
    const target = targetOf(pill);
    if (target) showContextMenu(event, path, target);
  }

  /** Clicking a tag pill shows the tag's details; the row click selects its commit. */
  function onClick(pill: RefPill): void {
    if (!pill.tagName) return;
    const tag = repos.tabs
      .find((tb) => tb.id === path)
      ?.refs?.tags.find((x) => x.name === pill.tagName);
    if (tag) void getDetail(path).showTag(tag.name, tag.sha);
  }

  function onDblClick(event: MouseEvent, pill: RefPill): void {
    const ops = getRepoOps(path);
    if (ops.locked || (!pill.localName && !pill.remoteRef)) return;
    event.stopPropagation();
    if (pill.localName) {
      if (!pill.current) void ops.checkout(pill.localName);
    } else if (pill.remoteRef) {
      void switchToRemoteAndPull(path, pill.remoteRef);
    }
  }

  function onPointerDown(event: PointerEvent, pill: RefPill): void {
    const source = sourceOf(pill);
    if (!source) return;
    beginDrag(event, source, (target, x, y) => showDropMenu(path, source, target, x, y));
  }

  const prStore = $derived(getPullRequests(path));

  /** Open pull request coming from the branch of a pill (cheap lookup by source branch). */
  function prOf(pill: RefPill) {
    return prForRef(prStore.bySource, prStore.hosting, pill);
  }

  /** Tooltip: names plus a translated hint about where the branch exists. */
  function titleOf(pill: RefPill): string {
    const state = pillState(pill);
    if (state === "local") return `${pill.title}\n${t("graph.pill.local")}`;
    if (state === "remote") return `${pill.title}\n${t("graph.pill.remote")}`;
    if (state === "sync") {
      return `${pill.title}\n${t("graph.pill.sync", { remote: pill.remoteRef ?? "" })}`;
    }
    return pill.title;
  }

  const pills = $derived(groupRefs(refs));
  const fit = $derived(
    fitPills(pills, width - 12, (p) => {
      const pr = prOf(p);
      return pr ? prBadgeWidth(pr.number) : 0;
    }),
  );
  const hiddenTitle = $derived(fit.hidden.map((p) => titleOf(p)).join("\n"));
</script>

{#if pills.length > 0}
  <div class="pills" style:--c="var(--lane-{color % 8})" style:--row-h="{rowMetrics.height}px">
    {#each fit.shown as pill (pill.key)}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <span
        class="pill"
        class:current={pill.current}
        class:stash={pill.stash}
        class:draggable={pill.localName !== null || pill.remoteRef !== null}
        class:drop-over={pill.localName !== null && drag.over === dropKey(pill.localName)}
        class:remote-only={!pill.local && pill.remote !== null}
        title={titleOf(pill)}
        data-drop-branch={pill.localName}
        oncontextmenu={(e) => onContextMenu(e, pill)}
        onclick={() => onClick(pill)}
        ondblclick={(e) => onDblClick(e, pill)}
        onpointerdown={(e) => onPointerDown(e, pill)}
      >
        {#if pill.tag}
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path
              d="M2 2h5.6l6.4 6.4-5.6 5.6L2 7.6z M5 4.5a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8z"
              fill="none"
              stroke="currentColor"
              stroke-width="1.7"
              stroke-linejoin="round"
              fill-rule="evenodd"
            />
          </svg>
        {:else if pill.head}
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="3" fill="currentColor" />
          </svg>
        {/if}
        {#if pill.local}
          <!-- branch: lives on this machine -->
          <svg viewBox="0 0 16 16" class="state" aria-hidden="true">
            <path d="M5 3v10M5 9c0-3 6-1 6-5" />
            <circle cx="5" cy="3" r="1.5" />
            <circle cx="11" cy="4" r="1.5" />
            <circle cx="5" cy="13" r="1.5" />
          </svg>
        {/if}
        {#if pill.remote}
          <!-- cloud: lives on the remote -->
          <svg viewBox="0 0 16 16" class="state" aria-hidden="true">
            <path d="M4.5 12.5a3 3 0 0 1-.3-6 4 4 0 0 1 7.6 1 2.6 2.6 0 0 1-.3 5z" />
          </svg>
        {/if}
        <span class="label">{pill.label}</span>
        {#if pill.current}<span class="check" aria-label={t("graph.current")}>✓</span>{/if}
        {#if prOf(pill)}
          {@const pr = prOf(pill)}
          {#if pr}
            <button
              class="pr"
              title={t("pr.badge.title", { number: pr.number, title: pr.title })}
              onpointerdown={(e) => e.stopPropagation()}
              ondblclick={(e) => e.stopPropagation()}
              onclick={(e) => {
                e.stopPropagation();
                openPrDetail(path, pr);
              }}
            >
              PR #{pr.number}
            </button>
          {/if}
        {/if}
      </span>
    {/each}
    {#if fit.hidden.length > 0}
      <span class="more" title={hiddenTitle}>+{fit.hidden.length}</span>
    {/if}
  </div>
{/if}

<style>
  .pills {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    height: min(calc(22px * var(--ui-scale, 1)), calc(var(--row-h, 28px) - 2px));
    padding: 0 8px;
    border: 1px solid var(--c);
    border-radius: 10px;
    background: color-mix(in srgb, var(--c) 20%, transparent);
    color: var(--text);
    font-size: calc(11px * var(--ui-scale, 1));
    line-height: 1;
  }
  .pill.current {
    font-weight: 700;
    box-shadow: 0 0 8px color-mix(in srgb, var(--c) 55%, transparent);
  }
  .pill.draggable {
    cursor: grab;
    user-select: none;
  }
  .pill.drop-over {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
    background: color-mix(in srgb, var(--accent) 30%, transparent);
  }
  .pill.remote-only {
    background: color-mix(in srgb, var(--c) 6%, transparent);
    border-width: 1.5px;
  }
  .pill.stash {
    border-style: dashed;
  }
  svg {
    flex-shrink: 0;
    width: calc(14px * var(--ui-scale, 1));
    height: calc(14px * var(--ui-scale, 1));
    color: color-mix(in srgb, var(--c) 45%, var(--text));
  }
  svg.state circle {
    fill: currentColor;
    stroke: none;
  }
  svg.state {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pr {
    flex-shrink: 0;
    margin-left: 2px;
    padding: 0 5px;
    border: none;
    border-radius: 8px;
    background: var(--c);
    color: var(--accent-contrast);
    font: inherit;
    font-size: calc(10px * var(--ui-scale, 1));
    font-weight: 600;
    line-height: 14px;
    cursor: pointer;
  }
  .pr:hover {
    filter: brightness(1.15);
  }
  .check {
    flex-shrink: 0;
    color: var(--c);
  }
  .more {
    flex-shrink: 0;
    padding: 0 6px;
    border-radius: 10px;
    background: var(--surface-3);
    color: var(--text-muted);
    font-size: calc(11px * var(--ui-scale, 1));
    line-height: 20px;
    cursor: default;
  }
</style>
