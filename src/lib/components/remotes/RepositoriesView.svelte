<script lang="ts">
  import Loading from "#lib/components/common/Loading.svelte";
  import { onMount } from "svelte";
  import { t, i18n } from "#lib/i18n/index.ts";
  import { accounts } from "#lib/stores/accounts.svelte.ts";
  import { openSettings } from "#lib/stores/settings.svelte.ts";
  import { hideBrowser } from "#lib/stores/repos.svelte.ts";
  import { openCreateRemoteRepo } from "#lib/stores/repodialogs.svelte.ts";
  import { primaryAction } from "#lib/stores/repoactions.ts";
  import {
    browser,
    currentErrors,
    hasMore,
    initBrowser,
    load,
    loadMore,
    refresh,
    selectedRepo,
    setSearch,
    setSort,
    visibleRows,
  } from "#lib/stores/repobrowser.svelte.ts";
  import { rowId, updatedLabel, type BrowsedRepo } from "#lib/stores/repobrowser.ts";
  import type { RepoSort } from "#lib/api/integrations.ts";
  import ConnectAccountDialog from "#lib/components/settings/ConnectAccountDialog.svelte";
  import ProviderIcon from "#lib/components/settings/ProviderIcon.svelte";
  import RemoteSidebar from "./RemoteSidebar.svelte";
  import RepoActions from "./RepoActions.svelte";
  import RepoDetail from "./RepoDetail.svelte";

  let connecting = $state(false);
  let sentinel = $state<HTMLElement>();
  let list = $state<HTMLElement>();
  let searchInput = $state<HTMLInputElement>();
  const now = Date.now();

  const rows = $derived(visibleRows());
  const more = $derived(hasMore());
  const errors = $derived(currentErrors());
  const selected = $derived(selectedRepo());
  const empty = $derived(accounts.loaded && accounts.list.length === 0);

  onMount(() => {
    void initBrowser();
    searchInput?.focus();
  });

  // Infinite scroll: reading the end of the list asks for the next page.
  $effect(() => {
    const el = sentinel;
    if (!el || !list) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && browser.loading === 0) void loadMore();
      },
      { root: list, rootMargin: "120px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  });

  function pickRow(repo: BrowsedRepo): void {
    browser.selectedId = rowId(repo);
  }

  function move(delta: number): void {
    if (rows.length === 0) return;
    const index = rows.findIndex((r) => rowId(r) === browser.selectedId);
    const next = Math.min(rows.length - 1, Math.max(0, index === -1 ? 0 : index + delta));
    browser.selectedId = rowId(rows[next]);
    queueMicrotask(() => {
      list
        ?.querySelector<HTMLElement>(`[data-row="${CSS.escape(rowId(rows[next]))}"]`)
        ?.scrollIntoView({
          block: "nearest",
        });
    });
  }

  function onListKey(event: KeyboardEvent): void {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      move(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      move(-1);
    } else if (event.key === "Enter" && selected) {
      event.preventDefault();
      void primaryAction(selected);
    }
  }

  function onSearchKey(event: KeyboardEvent): void {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (!browser.selectedId && rows.length > 0) browser.selectedId = rowId(rows[0]);
      list?.focus();
    }
  }

  function onConnectClose(): void {
    connecting = false;
    void load();
  }
</script>

<div class="view">
  <RemoteSidebar
    onconnect={() => (connecting = true)}
    onmanage={() => openSettings("integrations")}
  />

  <section class="main" aria-label={t("remotes.title")}>
    <header class="bar">
      <h1>{t("remotes.title")}</h1>
      <div class="spacer"></div>
      <button class="btn" onclick={openCreateRemoteRepo} disabled={empty}>
        {t("remotes.new.button")}
      </button>
      <button class="btn" onclick={() => void refresh()} disabled={empty || browser.loading > 0}>
        {t("remotes.refresh")}
      </button>
      <button
        class="btn close"
        onclick={hideBrowser}
        aria-label={t("remotes.close")}
        title={t("remotes.close")}
      >
        ×
      </button>
    </header>

    {#if empty}
      <div class="placeholder">
        <p>{t("remotes.noAccounts")}</p>
        <button class="btn primary" onclick={() => (connecting = true)}>
          {t("remotes.connect")}
        </button>
      </div>
    {:else}
      <div class="filters">
        <input
          bind:this={searchInput}
          class="search"
          type="search"
          value={browser.search}
          oninput={(e) => setSearch(e.currentTarget.value)}
          onkeydown={onSearchKey}
          placeholder={t("remotes.search")}
          aria-label={t("remotes.search")}
          spellcheck="false"
          autocomplete="off"
        />
        <label class="field">
          <span>{t("remotes.sort")}</span>
          <select value={browser.sort} onchange={(e) => setSort(e.currentTarget.value as RepoSort)}>
            <option value="updated">{t("remotes.sort.updated")}</option>
            <option value="name">{t("remotes.sort.name")}</option>
          </select>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={browser.filters.hideForks} />
          <span>{t("remotes.filter.forks")}</span>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={browser.filters.hideArchived} />
          <span>{t("remotes.filter.archived")}</span>
        </label>
      </div>

      {#each errors as failure (failure.account.id)}
        <p class="failure" role="alert">
          {t("remotes.failed", { account: failure.account.displayName, message: failure.message })}
        </p>
      {/each}

      <div class="body">
        <ul
          class="list"
          role="listbox"
          tabindex="0"
          aria-label={t("remotes.list")}
          aria-activedescendant={browser.selectedId ? `repo-${browser.selectedId}` : undefined}
          bind:this={list}
          onkeydown={onListKey}
        >
          {#each rows as repo (rowId(repo))}
            {@const id = rowId(repo)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              id={`repo-${id}`}
              data-row={id}
              role="option"
              aria-selected={browser.selectedId === id}
              class="row"
              class:selected={browser.selectedId === id}
              onclick={() => pickRow(repo)}
              ondblclick={() => void primaryAction(repo)}
            >
              <div class="info">
                <div class="title">
                  <ProviderIcon provider={repo.provider} size={14} />
                  <span class="owner">{repo.owner}/</span><span class="name">{repo.name}</span>
                  <span class="badge">
                    {repo.private ? t("remotes.private") : t("remotes.public")}
                  </span>
                  {#if repo.fork}<span class="badge">{t("remotes.fork")}</span>{/if}
                  {#if repo.archived}<span class="badge">{t("remotes.archived")}</span>{/if}
                </div>
                {#if repo.description}<div class="desc">{repo.description}</div>{/if}
                <div class="meta">
                  {#if repo.language}<span>{repo.language}</span>{/if}
                  {#if repo.defaultBranch}<span>{repo.defaultBranch}</span>{/if}
                  {#if repo.stars !== null}<span>★ {repo.stars}</span>{/if}
                  {#if repo.updatedAt}
                    <span>
                      {t("remotes.updated", {
                        when: updatedLabel(repo.updatedAt, now, i18n.locale, t),
                      })}
                    </span>
                  {/if}
                </div>
                {#if browser.cloneErrors[id]}
                  <div class="failure inline" role="alert">{browser.cloneErrors[id]}</div>
                {/if}
              </div>
              <RepoActions {repo} compact />
            </li>
          {/each}
          {#if browser.loading > 0}
            <li class="note"><Loading text={t("status.loading")} /></li>
          {:else if rows.length === 0 && errors.length === 0}
            <li class="note">{t("remotes.empty")}</li>
          {/if}
          {#if more && browser.loading === 0}
            <li class="more">
              <button class="btn" onclick={() => void loadMore()}>{t("remotes.more")}</button>
            </li>
          {/if}
          <li class="sentinel" bind:this={sentinel} aria-hidden="true"></li>
        </ul>

        <aside class="detail">
          {#if selected}
            <RepoDetail repo={selected} />
          {:else}
            <p class="note">{t("remotes.detail.empty")}</p>
          {/if}
        </aside>
      </div>
    {/if}
  </section>
</div>

{#if connecting}
  <ConnectAccountDialog onclose={onConnectClose} />
{/if}

<style>
  .view {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    background: var(--bg);
  }
  .main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--border);
  }
  h1 {
    margin: 0;
    font-size: calc(16px * var(--ui-scale, 1));
    font-weight: 600;
  }
  .spacer {
    flex: 1;
  }
  .filters {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--border);
  }
  .search {
    flex: 1;
    min-width: 180px;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .search:focus {
    outline: none;
    border-color: var(--accent);
  }
  .field,
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .check {
    cursor: pointer;
  }
  select {
    padding: 5px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
  }
  input[type="checkbox"] {
    accent-color: var(--accent);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .list {
    flex: 1;
    min-width: 0;
    margin: 0;
    padding: 6px 8px;
    overflow-y: auto;
    list-style: none;
  }
  .list:focus-visible {
    outline: 1px solid var(--accent);
    outline-offset: -1px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px;
    border-left: 2px solid transparent;
    border-bottom: 1px solid var(--border);
    cursor: default;
  }
  .row:hover {
    background: var(--hover);
  }
  .row.selected {
    border-left-color: var(--accent);
    background: var(--surface-3);
  }
  .info {
    flex: 1;
    min-width: 0;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .owner {
    margin-left: 2px;
    color: var(--text-muted);
  }
  .name {
    margin-left: -6px;
    font-weight: 600;
  }
  .badge {
    padding: 0 6px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    color: var(--text-muted);
    font-size: calc(10px * var(--ui-scale, 1));
  }
  .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin-top: 2px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .meta {
    display: flex;
    gap: 12px;
    margin-top: 2px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .detail {
    width: 320px;
    flex-shrink: 0;
    padding: 14px 16px;
    overflow-y: auto;
    border-left: 1px solid var(--border);
    background: var(--surface-1);
  }
  .note {
    padding: 10px;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--text-faint);
    list-style: none;
  }
  .more {
    padding: 8px;
    text-align: center;
    list-style: none;
  }
  .sentinel {
    height: 1px;
    list-style: none;
  }
  .failure {
    margin: 8px 16px 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-deleted);
    overflow-wrap: anywhere;
  }
  .failure.inline {
    margin: 4px 0 0;
  }
  .placeholder {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    color: var(--text-muted);
  }
  .btn {
    padding: 5px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--hover);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .btn.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.close {
    padding: 2px 9px;
    font-size: calc(16px * var(--ui-scale, 1));
  }
</style>
