<script lang="ts">
  import { t } from "$lib/i18n";
  import type { RemoteBranch } from "$lib/api/repo";
  import { activeTab } from "$lib/stores/repos.svelte";
  import { getGraph } from "$lib/stores/graph.svelte";
  import { dropKey } from "$lib/components/graph/dnd";
  import type { MenuTarget } from "$lib/components/graph/menus";
  import { beginDrag, consumeDragClick, drag } from "$lib/stores/dnd.svelte";
  import { promptAddRemote, showContextMenu, showDropMenu } from "$lib/stores/menuactions";
  import { getRepoOps } from "$lib/stores/ops.svelte";
  import SidebarSection from "./SidebarSection.svelte";

  const tab = $derived(activeTab());
  const refs = $derived(tab?.refs ?? null);

  let selected = $state<string | null>(null);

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
    void (remote ? ops.checkoutRemote(name) : ops.checkout(name));
  }

  function select(key: string, sha: string) {
    if (consumeDragClick()) return;
    selected = key;
    if (tab) void getGraph(tab.id).selectSha(sha);
  }
</script>

{#snippet empty()}
  <p class="empty">{t("sidebar.empty")}</p>
{/snippet}

<aside class="sidebar">
  {#if !tab}
    <p class="empty norepo">{t("sidebar.noRepo")}</p>
  {:else}
    <SidebarSection title={t("sidebar.local")} count={refs?.local.length ?? 0}>
      {#each refs?.local ?? [] as branch (branch.name)}
        {@const key = `local:${branch.name}`}
        <button
          class="item"
          class:selected={selected === key}
          class:head={branch.isHead}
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
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="group"
          title={url}
          oncontextmenu={(e) => menu(e, { type: "remoteRepo", name: remote, url })}
        >
          {remote}
        </div>
        {#each branches as branch (branch.fullName)}
          {@const key = `remote:${branch.fullName}`}
          <button
            class="item nested"
            class:selected={selected === key}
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
            <span class="name">{branch.name}</span>
          </button>
        {/each}
      {:else}
        {@render empty()}
      {/each}
    </SidebarSection>

    <SidebarSection title={t("sidebar.tags")} count={refs?.tags.length ?? 0}>
      {#each refs?.tags ?? [] as tag (tag.name)}
        {@const key = `tag:${tag.name}`}
        <button
          class="item"
          class:selected={selected === key}
          title={tag.name}
          onclick={() => select(key, tag.sha)}
          oncontextmenu={(e) => menu(e, { type: "tag", name: tag.name })}
        >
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
          <span class="name">{stash.message}</span>
        </button>
      {:else}
        {@render empty()}
      {/each}
    </SidebarSection>
  {/if}
</aside>

<style>
  .sidebar {
    width: 240px;
    flex-shrink: 0;
    overflow-y: auto;
    padding: 8px 0;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  .empty {
    margin: 0;
    padding: 4px 14px 4px 28px;
    font-size: 12px;
    color: var(--text-faint);
  }
  .norepo {
    padding: 8px 14px;
  }
  .group {
    padding: 4px 14px 2px 28px;
    font-size: 11px;
    font-weight: 600;
    color: var(--accent-2);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 26px;
    padding: 0 12px 0 14px;
    border: none;
    border-left: 2px solid transparent;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
    transition:
      background 0.15s ease,
      border-color 0.15s ease;
  }
  .item.nested {
    padding-left: 28px;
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
    font-size: 10px;
    line-height: 16px;
  }
  .badge.ahead {
    color: var(--lane-4);
  }
  .badge.behind {
    color: var(--lane-3);
  }
</style>
