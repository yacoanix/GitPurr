<script lang="ts">
  import { onMount } from "svelte";
  import logo from "#lib/assets/logo.svg";
  import { t } from "#lib/i18n/index.ts";
  import { getRecentRepos, removeRecentRepo, type RecentRepo } from "#lib/api/repo.ts";
  import { openRepo, showBrowser } from "#lib/stores/repos.svelte.ts";
  import { pickAndOpenRepo } from "#lib/stores/appactions.ts";
  import { withHint } from "#lib/stores/shortcuts.ts";
  import { openClone, openNewRepo } from "#lib/stores/repodialogs.svelte.ts";

  let recents = $state<RecentRepo[]>([]);

  async function loadRecents() {
    try {
      recents = await getRecentRepos();
    } catch {
      recents = [];
    }
  }

  onMount(loadRecents);

  const pickFolder = pickAndOpenRepo;

  async function remove(event: Event, path: string) {
    event.stopPropagation();
    try {
      await removeRecentRepo(path);
    } catch {
      // Ignore: the list is reloaded below either way.
    }
    await loadRecents();
  }
</script>

<div class="welcome">
  <div class="hero">
    <img src={logo} alt="" width="72" height="72" />
    <h1>{t("main.empty.title")}</h1>
    <p>{t("main.empty.hint")}</p>
    <button class="primary" onclick={pickFolder} title={withHint(t("welcome.open"), "openRepo")}>
      {t("welcome.open")}
    </button>
    <div class="secondary">
      <button class="ghost" onclick={openClone} title={withHint(t("welcome.clone"), "cloneRepo")}>
        {t("welcome.clone")}
      </button>
      <button class="ghost" onclick={openNewRepo} title={withHint(t("welcome.new"), "newRepo")}>
        {t("welcome.new")}
      </button>
      <button
        class="ghost"
        onclick={showBrowser}
        title={withHint(t("welcome.remote"), "remoteRepos")}
      >
        {t("welcome.remote")}
      </button>
    </div>
    <span class="drag">{t("welcome.dragHint")}</span>
  </div>

  <section class="recent">
    <h2>{t("welcome.recent")}</h2>
    {#if recents.length === 0}
      <p class="none">{t("welcome.noRecent")}</p>
    {:else}
      <ul>
        {#each recents as repo (repo.path)}
          <li>
            <button
              class="item"
              data-testid="recent-repo"
              onclick={() => openRepo(repo.path)}
              title={repo.path}
            >
              <span class="name">{repo.name}</span>
              <span class="path">{repo.path}</span>
            </button>
            <button
              class="remove"
              onclick={(e) => remove(e, repo.path)}
              title={t("welcome.remove")}
              aria-label={t("welcome.remove")}
            >
              ×
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .welcome {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 32px;
    padding: 48px 24px;
    background: var(--bg);
  }
  .hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    max-width: 380px;
  }
  .hero img {
    margin-bottom: 16px;
  }
  h1 {
    margin: 0 0 6px;
    font-size: calc(22px * var(--ui-scale, 1));
    font-weight: 600;
  }
  .hero p {
    margin: 0 0 20px;
    color: var(--text-muted);
  }
  .primary {
    height: 36px;
    padding: 0 22px;
    border: none;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-contrast);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    transition:
      background 0.15s ease,
      transform 0.1s ease;
  }
  .primary:hover {
    background: var(--accent-hover);
  }
  .primary:active {
    transform: translateY(1px);
  }
  .secondary {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin-top: 10px;
  }
  .ghost {
    height: 32px;
    padding: 0 16px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .ghost:hover {
    background: var(--hover);
  }
  .drag {
    margin-top: 10px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .recent {
    width: 100%;
    max-width: 520px;
  }
  h2 {
    margin: 0 0 8px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .none {
    margin: 0;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  li {
    position: relative;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    padding: 8px 40px 8px 12px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      background 0.15s ease,
      border-color 0.15s ease;
  }
  .item:hover {
    background: var(--surface-2);
    border-color: var(--border-strong);
  }
  .name {
    font-weight: 600;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .path {
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .remove {
    position: absolute;
    top: 50%;
    right: 8px;
    width: 24px;
    height: 24px;
    transform: translateY(-50%);
    border: none;
    border-radius: 4px;
    background: transparent;
    color: var(--text-muted);
    font-size: calc(16px * var(--ui-scale, 1));
    line-height: 1;
    cursor: pointer;
    opacity: 0;
    transition:
      opacity 0.15s ease,
      background 0.15s ease;
  }
  li:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  .remove:hover {
    background: var(--hover);
    color: var(--text);
  }
</style>
