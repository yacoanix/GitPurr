<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { t } from "#lib/i18n/index.ts";
  import type { RemoteBranch } from "#lib/api/repo.ts";
  import { activeTab, openRepo } from "#lib/stores/repos.svelte.ts";
  import { getGraph } from "#lib/stores/graph.svelte.ts";
  import { dropKey } from "#lib/components/graph/dnd.ts";
  import type { MenuTarget } from "#lib/components/graph/menus.ts";
  import { beginDrag, consumeDragClick, drag } from "#lib/stores/dnd.svelte.ts";
  import type { SubmoduleInfo, SubmoduleState } from "#lib/api/submodule.ts";
  import { getDetail } from "#lib/stores/detail.svelte.ts";
  import { getExtras } from "#lib/stores/extras.svelte.ts";
  import {
    promptAddRemote,
    promptAddWorktree,
    promptCreateTag,
    runMenuAction,
    showContextMenu,
    showDropMenu,
  } from "#lib/stores/menuactions.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { switchToRemoteAndPull } from "#lib/stores/branchactions.ts";
  import { openPublish } from "#lib/stores/repodialogs.svelte.ts";
  import SidebarSection from "./SidebarSection.svelte";
  import PullRequestsSection from "./PullRequestsSection.svelte";
  import { openMenuAt } from "#lib/stores/menu.svelte.ts";
  import { toggleSidebar, setSidebarWidth } from "#lib/stores/layout.ts";
  import { clampSidebarWidth, prefs } from "#lib/stores/prefs.svelte.ts";
  import { withHint } from "#lib/stores/shortcuts.ts";
  import { runRepoAction } from "#lib/stores/menuactions.ts";
  import { repoMenu } from "./tabs";
  import { getFilter } from "#lib/stores/graphfilter.svelte.ts";
  import { isRefVisible, isRemoteKey, localKey, remoteKey } from "#lib/stores/graphfilter.ts";
  import { toggleBranch } from "#lib/stores/graphfilteractions.ts";

  const collapsed = $derived(prefs.sidebarCollapsed);
  let dragWidth = $state<number | null>(null);
  const width = $derived(dragWidth ?? prefs.sidebarWidth);

  function repoContext(event: MouseEvent) {
    if (!tab) return;
    const id = tab.id;
    openMenuAt(event, repoMenu(), (action) => void runRepoAction(id, action));
  }

  function resizeStart(event: PointerEvent): void {
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = width;
    const move = (e: PointerEvent) => {
      dragWidth = clampSidebarWidth(startWidth + (e.clientX - startX));
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", up);
      if (dragWidth !== null) setSidebarWidth(dragWidth);
      dragWidth = null;
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", up);
  }

  function resizeKey(event: KeyboardEvent): void {
    const step = event.key === "ArrowRight" ? 16 : event.key === "ArrowLeft" ? -16 : 0;
    if (!step) return;
    event.preventDefault();
    setSidebarWidth(width + step);
  }

  const tab = $derived(activeTab());
  const refs = $derived(tab?.refs ?? null);
  const filter = $derived(tab ? getFilter(tab.id) : null);
  const currentKey = $derived(tab?.info.head ? localKey(tab.info.head) : null);

  function visible(key: string): boolean {
    return filter ? isRefVisible(filter, key, currentKey) : true;
  }

  function toggleVisible(event: Event, key: string): void {
    event.stopPropagation();
    if (tab) toggleBranch(tab.id, key, refs, currentKey);
  }

  let selected = $state<string | null>(null);
  const closedRemotes = new SvelteSet<string>();

  function toggleRemote(name: string): void {
    if (!closedRemotes.delete(name)) closedRemotes.add(name);
  }

  const remoteGroups = $derived.by(() => {
    const groups: [string, RemoteBranch[]][] = (tab?.remotes ?? []).map((r) => [r.name, []]);
    for (const branch of refs?.remotes ?? []) {
      let group = groups.find(([remote]) => remote === branch.remote);
      if (!group) {
        group = [branch.remote, []];
        groups.push(group);
      }
      group[1].push(branch);
    }
    return groups;
  });

  $effect(() => {
    void tab?.id;
    selected = null;
  });

  function menu(event: MouseEvent, target: MenuTarget) {
    if (tab) showContextMenu(event, tab.id, target);
  }

  function press(event: PointerEvent, name: string, remote: boolean) {
    const id = tab?.id;
    if (!id) return;
    const source = { name, remote };
    beginDrag(event, source, (target, x, y) => showDropMenu(id, source, target, x, y));
  }

  function checkout(name: string, remote: boolean) {
    const ops = tab ? getRepoOps(tab.id) : null;
    if (!ops || ops.locked) return;
    void (remote ? switchToRemoteAndPull(ops.path, name) : ops.checkout(name));
  }

  function select(key: string, sha: string) {
    if (consumeDragClick()) return;
    selected = key;
    if (tab) void getGraph(tab.id).selectSha(sha);
  }

  /** Selects the tag's commit and shows the tag's own details. */
  function selectTag(key: string, name: string, sha: string) {
    if (tab) void getDetail(tab.id).showTag(name, sha);
    select(key, sha);
  }

  function checkoutTag(name: string) {
    if (tab) void runMenuAction(tab.id, { type: "tag", name }, "checkout-tag");
  }

  const extras = $derived(tab ? getExtras(tab.id) : null);

  $effect(() => {
    if (tab) void getExtras(tab.id).refresh();
  });

  function openSubmodule(sub: SubmoduleInfo) {
    if (sub.state !== "uninitialized") void openRepo(sub.absPath);
  }

  function stateLabel(state: SubmoduleState): string {
    return t(`submodule.state.${state}`);
  }
</script>

{#snippet eye(key: string)}
  {@const shown = visible(key)}
  {@const locked = isRemoteKey(key) && !!filter?.hideRemotes}
  <span
    class="eye"
    class:off={!shown}
    class:locked
    role="button"
    tabindex="-1"
    title={shown ? t("sidebar.hideBranch") : t("sidebar.showBranch")}
    aria-label={shown ? t("sidebar.hideBranch") : t("sidebar.showBranch")}
    aria-pressed={shown}
    onpointerdown={(e) => e.stopPropagation()}
    onclick={(e) => !locked && toggleVisible(e, key)}
    onkeydown={() => {}}
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M1.5 8s2.5-4.5 6.5-4.5S14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"
        fill="none"
        stroke="currentColor"
        stroke-width="1.3"
      />
      {#if shown}
        <circle cx="8" cy="8" r="2" fill="currentColor" />
      {:else}
        <path d="M2.5 13.5l11-11" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      {/if}
    </svg>
  </span>
{/snippet}

{#snippet icon(kind: "branch" | "remote" | "tag" | "stash" | "worktree" | "submodule" | "cloud")}
  <svg
    class="icon"
    viewBox="0 0 16 16"
    aria-hidden="true"
    fill="none"
    stroke="currentColor"
    stroke-width="1.4"
    stroke-linecap="round"
    stroke-linejoin="round"
  >
    {#if kind === "branch" || kind === "remote"}
      <circle cx="4.5" cy="3.5" r="1.6" />
      <circle cx="4.5" cy="12.5" r="1.6" />
      <circle cx="11.5" cy="5.5" r="1.6" />
      <path d="M4.5 5.1v5.8M11.5 7.1c0 2.4-3 2.2-7 4" />
    {:else if kind === "tag"}
      <path d="M2 2.5h5.5L14 9l-4.5 4.5L3 7V2.5z" />
      <circle cx="5" cy="5" r="0.9" fill="currentColor" stroke="none" />
    {:else if kind === "stash"}
      <path d="M2.5 9.5l1.2-5h8.6l1.2 5v3h-11v-3z" />
      <path d="M2.5 9.5h3.2l.8 1.5h3l.8-1.5h3.2" />
    {:else if kind === "worktree" || kind === "submodule"}
      <path
        d="M1.8 4.2c0-.7.5-1.2 1.2-1.2h3l1.5 1.7H13c.7 0 1.2.5 1.2 1.2v6.1c0 .7-.5 1.2-1.2 1.2H3c-.7 0-1.2-.5-1.2-1.2V4.2z"
      />
    {:else}
      <path d="M4.5 12.5a3 3 0 0 1-.3-6 4 4 0 0 1 7.6 1 2.6 2.6 0 0 1-.3 5H4.5z" />
    {/if}
  </svg>
{/snippet}

{#snippet empty()}
  <p class="empty">{t("sidebar.empty")}</p>
{/snippet}

<div
  class="wrap"
  class:collapsed
  class:dragging={dragWidth !== null}
  style:width="{collapsed ? 0 : width}px"
  aria-hidden={collapsed}
>
  <aside class="sidebar" style:width="{width}px">
    {#if !tab}
      <p class="empty norepo">{t("sidebar.noRepo")}</p>
    {:else}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="repo" title={tab.info.path} oncontextmenu={repoContext}>
        <span class="repo-name">{tab.info.name}</span>
        <button
          class="collapse"
          title={withHint(t("sidebar.collapse"), "toggleSidebar")}
          aria-label={t("sidebar.collapse")}
          onclick={toggleSidebar}
        >
          ‹
        </button>
      </div>
      <SidebarSection
        title={t("sidebar.local")}
        count={refs?.local.length ?? 0}
        oncontext={(e) => menu(e, { type: "locals" })}
      >
        {#each refs?.local ?? [] as branch (branch.name)}
          {@const key = `local:${branch.name}`}
          <button
            class="item"
            class:selected={selected === key}
            class:head={branch.isHead}
            class:dim={!visible(localKey(branch.name))}
            class:drop-over={drag.over === dropKey(branch.name)}
            data-drop-branch={branch.name}
            title={branch.upstream ? `${branch.name} → ${branch.upstream}` : branch.name}
            onclick={() => select(key, branch.sha)}
            ondblclick={() => !branch.isHead && checkout(branch.name, false)}
            onpointerdown={(e) => press(e, branch.name, false)}
            oncontextmenu={(e) =>
              menu(e, {
                type: "local",
                name: branch.name,
                isCurrent: branch.isHead,
                remoteRef: branch.upstream,
              })}
          >
            <span class="marker" class:on={branch.isHead} title={t("sidebar.head")}></span>
            {@render icon("branch")}
            <span class="name">{branch.name}</span>
            {#if branch.ahead > 0}
              <span class="badge ahead" title={t("sidebar.ahead", { n: branch.ahead })}>
                ↑{branch.ahead}
              </span>
            {/if}
            {#if branch.behind > 0}
              <span class="badge behind" title={t("sidebar.behind", { n: branch.behind })}>
                ↓{branch.behind}
              </span>
            {/if}
            {@render eye(localKey(branch.name))}
          </button>
        {:else}
          {@render empty()}
        {/each}
      </SidebarSection>

      <SidebarSection
        title={t("sidebar.remote")}
        count={remoteGroups.length}
        addLabel={t("sidebar.addRemote")}
        onadd={() => void promptAddRemote(tab.id)}
      >
        {#each remoteGroups as [remote, branches] (remote)}
          {@const url = tab.remotes.find((r) => r.name === remote)?.fetchUrl ?? ""}
          {@const open = !closedRemotes.has(remote)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="group"
            title={url}
            oncontextmenu={(e) => menu(e, { type: "remoteRepo", name: remote, url })}
          >
            <button class="group-btn" aria-expanded={open} onclick={() => toggleRemote(remote)}>
              <span class="chevron" class:collapsed={!open} aria-hidden="true">▾</span>
              {@render icon("cloud")}
              <span class="name">{remote}</span>
              <span class="badge">{branches.length}</span>
            </button>
          </div>
          {#each open ? branches : [] as branch (branch.fullName)}
            {@const key = `remote:${branch.fullName}`}
            <button
              class="item nested"
              class:selected={selected === key}
              class:dim={!visible(remoteKey(branch.fullName))}
              title={branch.fullName}
              onclick={() => select(key, branch.sha)}
              ondblclick={() => checkout(branch.fullName, true)}
              onpointerdown={(e) => press(e, branch.fullName, true)}
              oncontextmenu={(e) =>
                menu(e, {
                  type: "remote",
                  fullName: branch.fullName,
                  remote: branch.remote,
                  name: branch.name,
                })}
            >
              {@render icon("remote")}
              <span class="name">{branch.name}</span>
              {@render eye(remoteKey(branch.fullName))}
            </button>
          {/each}
        {:else}
          <p class="empty">{t("sidebar.noRemotes")}</p>
          <button class="publish" onclick={() => openPublish(tab.id, tab.info.name)}>
            {t("sidebar.publish")}
          </button>
        {/each}
      </SidebarSection>

      <PullRequestsSection path={tab.id} />

      <SidebarSection
        title={t("sidebar.tags")}
        count={refs?.tags.length ?? 0}
        addLabel={t("sidebar.addTag")}
        onadd={() => void promptCreateTag(tab.id)}
        oncontext={(e) => menu(e, { type: "tags" })}
      >
        {#each refs?.tags ?? [] as tag (tag.name)}
          {@const key = `tag:${tag.name}`}
          <button
            class="item"
            class:selected={selected === key}
            title={tag.name}
            onclick={() => selectTag(key, tag.name, tag.sha)}
            ondblclick={() => checkoutTag(tag.name)}
            oncontextmenu={(e) => menu(e, { type: "tag", name: tag.name })}
          >
            {@render icon("tag")}
            <span class="name">{tag.name}</span>
          </button>
        {:else}
          {@render empty()}
        {/each}
      </SidebarSection>

      <SidebarSection title={t("sidebar.stashes")} count={refs?.stashes.length ?? 0}>
        {#each refs?.stashes ?? [] as stash (stash.index)}
          {@const key = `stash:${stash.index}`}
          <button
            class="item"
            class:selected={selected === key}
            title={stash.message}
            onclick={() => select(key, stash.sha)}
            oncontextmenu={(e) =>
              menu(e, { type: "stash", index: stash.index, message: stash.message })}
          >
            {@render icon("stash")}
            <span class="name">{stash.message}</span>
          </button>
        {:else}
          {@render empty()}
        {/each}
      </SidebarSection>

      <SidebarSection title={t("sidebar.submodules")} count={extras?.submodules.length ?? 0}>
        {#each extras?.submodules ?? [] as sub (sub.path)}
          <button
            class="item"
            title={sub.url ? `${sub.path} (${sub.url})` : sub.path}
            ondblclick={() => openSubmodule(sub)}
            oncontextmenu={(e) =>
              menu(e, {
                type: "submodule",
                path: sub.path,
                state: sub.state,
                absPath: sub.absPath,
              })}
          >
            <span class="dot {sub.state}" title={stateLabel(sub.state)}></span>
            {@render icon("submodule")}
            <span class="name">{sub.path}</span>
            <span class="badge">{stateLabel(sub.state)}</span>
          </button>
        {:else}
          {@render empty()}
        {/each}
      </SidebarSection>

      <SidebarSection
        title={t("sidebar.worktrees")}
        count={extras?.worktrees.length ?? 0}
        addLabel={t("sidebar.addWorktree")}
        onadd={() => void promptAddWorktree(tab.id)}
        oncontext={(e) => menu(e, { type: "worktrees" })}
      >
        {#each extras?.worktrees ?? [] as wt (wt.path)}
          <button
            class="item"
            class:head={wt.isCurrent}
            title={wt.path}
            ondblclick={() => !wt.isCurrent && !wt.prunable && void openRepo(wt.path)}
            oncontextmenu={(e) =>
              menu(e, {
                type: "worktree",
                path: wt.path,
                isMain: wt.isMain,
                isCurrent: wt.isCurrent,
                locked: wt.locked,
                prunable: wt.prunable,
              })}
          >
            <span class="marker" class:on={wt.isCurrent} title={t("sidebar.worktree.current")}
            ></span>
            {@render icon("worktree")}
            <span class="name">{wt.branch ?? t("sidebar.detached")}</span>
            {#if wt.isMain}<span class="badge">{t("sidebar.worktree.main")}</span>{/if}
            {#if wt.locked}
              <span class="badge" title={wt.lockReason ?? ""}>{t("sidebar.worktree.locked")}</span>
            {/if}
            {#if wt.prunable}
              <span class="badge behind">{t("sidebar.worktree.prunable")}</span>
            {/if}
          </button>
        {:else}
          {@render empty()}
        {/each}
      </SidebarSection>
    {/if}
  </aside>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="grip"
    role="separator"
    aria-orientation="vertical"
    aria-label={t("sidebar.resize")}
    aria-valuenow={width}
    tabindex="0"
    onpointerdown={resizeStart}
    onkeydown={resizeKey}
  ></div>
</div>
{#if collapsed}
  <button
    class="edge"
    title={withHint(t("sidebar.expand"), "toggleSidebar")}
    aria-label={t("sidebar.expand")}
    onclick={toggleSidebar}
  >
    <span aria-hidden="true">›</span>
  </button>
{/if}

<style>
  .edge {
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: 14px;
    padding: 0;
    border: none;
    border-right: 1px solid var(--border);
    background: var(--surface-1);
    color: var(--text-faint);
    cursor: pointer;
    animation: edge-in 0.16s ease-out;
  }
  .edge:hover,
  .edge:focus-visible {
    background: var(--surface-3);
    color: var(--accent);
  }
  @keyframes edge-in {
    from {
      opacity: 0;
    }
  }
  .wrap {
    position: relative;
    flex-shrink: 0;
    overflow: hidden;
    border-right: 1px solid var(--border-strong);
    background: var(--pane-side, var(--surface-1));
    transition:
      width 0.16s ease,
      border-color 0.16s ease;
  }
  .wrap.dragging {
    transition: none;
  }
  .wrap.collapsed {
    border-right-color: transparent;
  }
  .sidebar {
    height: 100%;
    overflow-y: auto;
    padding: 0 0 8px;
  }
  .repo {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--head-h, 32px);
    margin-bottom: 4px;
    padding: 0 6px 0 14px;
    background: var(--pane-side, var(--surface-1));
    border-bottom: 1px solid var(--border-strong);
  }
  .repo-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(13px * var(--ui-scale, 1));
    font-weight: 600;
  }
  .collapse {
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    font-size: calc(16px * var(--ui-scale, 1));
    line-height: 1;
    cursor: pointer;
  }
  .collapse:hover {
    background: var(--hover);
    color: var(--text);
  }
  .grip {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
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
  .empty {
    margin: 0;
    padding: 4px 14px 4px 32px;
    font-size: calc(12px * var(--ui-scale, 1));
    font-style: italic;
    color: var(--text-faint);
  }
  .publish {
    margin: 4px 14px 6px 32px;
    padding: 4px 12px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .publish:hover {
    background: var(--hover);
  }
  .norepo {
    padding: 8px 14px;
  }
  .group-btn {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: var(--row-h, 26px);
    padding: 0 12px 0 12px;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .group-btn:hover {
    background: var(--hover);
    color: var(--text);
  }
  .chevron {
    width: 10px;
    flex-shrink: 0;
    font-size: calc(10px * var(--ui-scale, 1));
    transition: transform 0.15s ease;
  }
  .chevron.collapsed {
    transform: rotate(-90deg);
  }
  .icon {
    flex-shrink: 0;
    width: 14px;
    height: 14px;
    color: var(--text-muted);
  }
  .item.head .icon,
  .item.selected .icon {
    color: var(--accent);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: var(--row-h, 26px);
    padding: 0 12px 0 22px;
    border: none;
    border-left: 2px solid transparent;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    text-align: left;
    cursor: pointer;
    transition:
      background 0.15s ease,
      border-color 0.15s ease;
  }
  .item.nested {
    padding-left: 40px;
  }
  .item[data-drop-branch],
  .item.nested {
    user-select: none;
  }
  .item.drop-over {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    background: color-mix(in srgb, var(--accent) 20%, transparent);
  }
  .item:hover {
    background: var(--hover);
  }
  .item.selected {
    background: var(--surface-3);
    border-left-color: var(--accent);
  }
  .item.head .name {
    font-weight: 600;
    color: var(--accent);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item.dim .name {
    opacity: 0.45;
  }
  .eye {
    margin-left: auto;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    flex-shrink: 0;
    border-radius: 4px;
    color: var(--text-faint);
    opacity: 0;
  }
  .eye svg {
    width: 14px;
    height: 14px;
  }
  .item:hover .eye,
  .eye.off {
    opacity: 1;
  }
  .eye:hover:not(.locked) {
    background: var(--hover);
    color: var(--accent);
  }
  .eye.locked {
    cursor: default;
    opacity: 0.4;
  }
  .marker {
    flex-shrink: 0;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    border: 1px solid var(--border-strong);
  }
  .marker.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .badge {
    flex-shrink: 0;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--surface-3);
    font-size: calc(10px * var(--ui-scale, 1));
    line-height: 16px;
  }
  .dot {
    flex-shrink: 0;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--status-added);
  }
  .dot.modified,
  .dot.outOfSync {
    background: var(--status-modified);
  }
  .dot.uninitialized {
    background: transparent;
    border: 1px solid var(--border-strong);
  }
  .badge.ahead {
    color: var(--lane-4);
  }
  .badge.behind {
    color: var(--lane-3);
  }
</style>
