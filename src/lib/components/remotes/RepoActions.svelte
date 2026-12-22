<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { openRepo } from "#lib/stores/repos.svelte.ts";
  import {
    browser,
    cancelRowClone,
    cloneRepo,
    localPathOf,
  } from "#lib/stores/repobrowser.svelte.ts";
  import { rowId, type BrowsedRepo } from "#lib/stores/repobrowser.ts";
  import { cloneToFolder, copyCloneUrl, openInBrowser } from "#lib/stores/repoactions.ts";

  interface Props {
    repo: BrowsedRepo;
    /** Compact buttons for list rows. */
    compact?: boolean;
  }
  let { repo, compact = false }: Props = $props();

  const local = $derived(localPathOf(repo));
  const job = $derived(browser.cloning[rowId(repo)]);
</script>

<div class="actions" class:compact>
  {#if job}
    <span class="busy" role="status">
      {t("remotes.cloning")}{job.percent !== null ? ` ${job.percent}%` : ""}
    </span>
    <button class="btn" onclick={() => void cancelRowClone(repo)}>
      {t("remotes.cancelClone")}
    </button>
  {:else}
    {#if local}
      <button class="btn primary" title={local} onclick={() => void openRepo(local)}>
        {t("remotes.open")}
      </button>
    {:else}
      <button class="btn primary" onclick={() => void cloneRepo(repo)}>{t("remotes.clone")}</button>
      <button class="btn" onclick={() => void cloneToFolder(repo)}>{t("remotes.cloneTo")}</button>
    {/if}
    {#if !compact}
      <button class="btn" onclick={() => openInBrowser(repo)}>{t("remotes.openInBrowser")}</button>
      <button class="btn" onclick={() => void copyCloneUrl(repo, "https")}>
        {t("remotes.copyHttps")}
      </button>
      {#if repo.cloneSsh}
        <button class="btn" onclick={() => void copyCloneUrl(repo, "ssh")}>
          {t("remotes.copySsh")}
        </button>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .btn {
    padding: 4px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
    white-space: nowrap;
  }
  .btn:hover {
    background: var(--hover);
  }
  .btn.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.primary:hover {
    background: var(--accent-hover);
  }
  .busy {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
</style>
