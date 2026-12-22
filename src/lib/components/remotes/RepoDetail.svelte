<script lang="ts">
  import { t, i18n } from "#lib/i18n/index.ts";
  import { accounts } from "#lib/stores/accounts.svelte.ts";
  import { localPathOf } from "#lib/stores/repobrowser.svelte.ts";
  import { updatedLabel, type BrowsedRepo } from "#lib/stores/repobrowser.ts";
  import { openInBrowser } from "#lib/stores/repoactions.ts";
  import RepoActions from "./RepoActions.svelte";

  let { repo }: { repo: BrowsedRepo } = $props();

  const now = Date.now();
  const account = $derived(accounts.list.find((a) => a.id === repo.accountId));
  const local = $derived(localPathOf(repo));
</script>

<div class="detail">
  <h2>{repo.fullName}</h2>
  <RepoActions {repo} />

  <dl>
    <dt>{t("remotes.detail.description")}</dt>
    <dd>{repo.description ?? t("remotes.detail.noDescription")}</dd>

    {#if repo.topics.length > 0}
      <dt>{t("remotes.detail.topics")}</dt>
      <dd class="topics">
        {#each repo.topics as topic (topic)}<span class="topic">{topic}</span>{/each}
      </dd>
    {/if}

    {#if repo.defaultBranch}
      <dt>{t("remotes.detail.branch")}</dt>
      <dd>{repo.defaultBranch}</dd>
    {/if}

    <dt>{t("remotes.detail.visibility")}</dt>
    <dd>
      {repo.private ? t("remotes.private") : t("remotes.public")}
      {#if repo.fork}
        · {t("remotes.fork")}{/if}
      {#if repo.archived}
        · {t("remotes.archived")}{/if}
    </dd>

    {#if repo.language}
      <dt>{t("remotes.detail.language")}</dt>
      <dd>{repo.language}</dd>
    {/if}

    {#if repo.updatedAt}
      <dt>{t("remotes.detail.updated")}</dt>
      <dd>{updatedLabel(repo.updatedAt, now, i18n.locale, t)}</dd>
    {/if}

    {#if account}
      <dt>{t("remotes.detail.account")}</dt>
      <dd>{account.displayName} · {account.host}</dd>
    {/if}

    {#if local}
      <dt>{t("remotes.detail.local")}</dt>
      <dd class="path">{local}</dd>
    {/if}

    <dt>{t("remotes.detail.web")}</dt>
    <dd><button class="link" onclick={() => openInBrowser(repo)}>{repo.webUrl}</button></dd>
  </dl>
</div>

<style>
  h2 {
    margin: 0 0 10px;
    font-size: calc(14px * var(--ui-scale, 1));
    overflow-wrap: anywhere;
  }
  dl {
    margin: 14px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
  }
  dt {
    margin-top: 10px;
    font-size: calc(11px * var(--ui-scale, 1));
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  dd {
    margin: 2px 0 0;
    overflow-wrap: anywhere;
  }
  .path {
    color: var(--text-muted);
  }
  .topics {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .topic {
    padding: 1px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    color: var(--accent);
    font-size: calc(11px * var(--ui-scale, 1));
  }
  .link {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--accent);
    font: inherit;
    text-align: left;
    overflow-wrap: anywhere;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
