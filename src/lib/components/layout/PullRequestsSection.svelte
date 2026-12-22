<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import UserAvatar from "#lib/components/common/UserAvatar.svelte";
  import SidebarSection from "./SidebarSection.svelte";
  import { accounts } from "#lib/stores/accounts.svelte.ts";
  import { openCreatePr, openPrDetail } from "#lib/stores/prdialogs.svelte.ts";
  import { getPullRequests } from "#lib/stores/pullrequests.svelte.ts";
  import { nounKey, prErrorKey, sectionKey } from "#lib/stores/pullrequests.ts";
  import { openSettings } from "#lib/stores/settings.svelte.ts";

  let { path }: { path: string } = $props();

  const store = $derived(getPullRequests(path));
  const hosting = $derived(store.hosting);
  const loading = $derived(store.status === "loading");

  $effect(() => {
    void store.ensureLoaded();
  });

  // Connecting an account in the settings makes a blocked list loadable.
  $effect(() => {
    void accounts.list.length;
    untrack(() => {
      if (store.status === "noAccount" || store.status === "error") void store.refresh();
    });
  });

  const errorText = $derived.by(() => {
    const key = prErrorKey(store.errorKind);
    return key ? t(key) : store.errorMessage;
  });
</script>

{#if hosting}
  <SidebarSection
    title={t(sectionKey(hosting.provider))}
    count={store.prs.length}
    addLabel={t("pr.create", { noun: t(nounKey(hosting.provider)) })}
    onadd={store.status === "ready" ? () => openCreatePr(path) : undefined}
  >
    {#snippet actions()}
      <button
        class="refresh"
        class:spin={loading}
        title={t("pr.refresh")}
        aria-label={t("pr.refresh")}
        disabled={loading}
        onclick={() => void store.refresh()}
      >
        ↻
      </button>
    {/snippet}
    {#if store.status === "noAccount"}
      <p class="note">{t("pr.noAccount", { host: hosting.host })}</p>
      <button class="cta" onclick={() => openSettings("integrations")}>
        {t("pr.connect")}
      </button>
    {:else if store.status === "error"}
      <p class="note failure">{errorText}</p>
      <button class="cta" onclick={() => void store.refresh()}>{t("graph.retry")}</button>
      {#if !hosting.accountId}
        <button class="cta" onclick={() => openSettings("integrations")}>
          {t("pr.connect")}
        </button>
      {/if}
    {:else}
      {#each store.prs as pr (pr.number)}
        <button
          class="pr"
          title={`#${pr.number} ${pr.title}\n${pr.sourceBranch} → ${pr.targetBranch}`}
          onclick={() => openPrDetail(path, pr)}
        >
          <span class="avatar">
            <UserAvatar
              name={pr.author?.displayName ?? "?"}
              seed={pr.author?.username ?? String(pr.number)}
              url={pr.author?.avatarUrl ?? null}
              size={16}
            />
          </span>
          <span class="text">
            <span class="line">
              <span class="num">#{pr.number}</span>
              <span class="title">{pr.title}</span>
              {#if pr.draft}<span class="badge">{t("pr.draft")}</span>{/if}
            </span>
            <span class="branches">{pr.sourceBranch} → {pr.targetBranch}</span>
          </span>
        </button>
      {:else}
        {#if !loading}<p class="note">{t("pr.empty")}</p>{/if}
      {/each}
    {/if}
  </SidebarSection>
{/if}

<style>
  .refresh {
    flex-shrink: 0;
    width: 22px;
    height: 22px;
    margin-right: 2px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 5px;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: calc(14px * var(--ui-scale, 1));
    line-height: 1;
    cursor: pointer;
  }
  .refresh:hover:not(:disabled) {
    background: var(--hover);
    border-color: var(--border-strong);
    color: var(--text);
  }
  .refresh:disabled {
    cursor: default;
  }
  .refresh.spin {
    animation: pr-spin 0.9s linear infinite;
  }
  @keyframes pr-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .note {
    margin: 0;
    padding: 4px 14px 4px 32px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
    overflow-wrap: anywhere;
  }
  .note.failure {
    color: var(--status-deleted);
  }
  .cta {
    margin: 4px 14px 6px 32px;
    padding: 4px 10px;
    border: 1px solid var(--accent);
    border-radius: 6px;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .cta:hover {
    background: var(--hover);
  }
  .pr {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 12px 4px 22px;
    border: none;
    border-left: 2px solid transparent;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .pr:hover {
    background: var(--hover);
  }
  .avatar {
    display: inline-flex;
    flex-shrink: 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .num {
    flex-shrink: 0;
    color: var(--text-muted);
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    flex-shrink: 0;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--surface-3);
    color: var(--text-muted);
    font-size: calc(10px * var(--ui-scale, 1));
    line-height: 16px;
  }
  .branches {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
</style>
