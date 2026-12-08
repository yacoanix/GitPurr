<script lang="ts">
  import { i18n, t } from "$lib/i18n";
  import { formatAbsolute } from "$lib/components/graph/format";
  import { getGraph } from "$lib/stores/graph.svelte";
  import { activeTab } from "$lib/stores/repos.svelte";

  const tab = $derived(activeTab());
  const commit = $derived(tab ? getGraph(tab.id).selectedCommit : null);

  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function copySha(): Promise<void> {
    if (!commit) return;
    try {
      await navigator.clipboard.writeText(commit.sha);
    } catch {
      return;
    }
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), 1500);
  }
</script>

<aside class="detail">
  <h2>{t("detail.title")}</h2>
  {#if commit}
    <p class="summary">{commit.summary}</p>
    {#if commit.isMerge}<span class="tag">{t("detail.merge")}</span>{/if}
    {#if commit.isStash}<span class="tag">{t("detail.stash")}</span>{/if}

    <dl>
      <dt>{t("detail.sha")}</dt>
      <dd class="sha">
        <code>{commit.sha}</code>
        <button class="copy" onclick={copySha}>
          {copied ? t("detail.copied") : t("detail.copy")}
        </button>
      </dd>
      <dt>{t("detail.author")}</dt>
      <dd>{commit.authorName}</dd>
      <dt>{t("detail.email")}</dt>
      <dd>{commit.authorEmail}</dd>
      <dt>{t("detail.date")}</dt>
      <dd>{formatAbsolute(commit.authorTime, i18n.locale)}</dd>
      <dt>{t("detail.parents")}</dt>
      <dd class="parents">
        {#each commit.parents as parent (parent)}
          <code>{parent.slice(0, 7)}</code>
        {:else}
          <span class="faint">{t("detail.noParents")}</span>
        {/each}
      </dd>
    </dl>
  {:else}
    <p class="hint">{t("detail.empty")}</p>
  {/if}
</aside>

<style>
  .detail {
    width: 320px;
    flex-shrink: 0;
    padding: 14px;
    overflow-y: auto;
    background: var(--surface-1);
    border-left: 1px solid var(--border);
  }
  h2 {
    margin: 0 0 10px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-faint);
  }
  .summary {
    margin: 0 0 8px;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .tag {
    display: inline-block;
    margin-bottom: 8px;
    padding: 1px 8px;
    border-radius: 8px;
    background: var(--surface-3);
    color: var(--accent-2);
    font-size: 11px;
  }
  dl {
    margin: 6px 0 0;
  }
  dt {
    margin-top: 10px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-faint);
  }
  dd {
    margin: 2px 0 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  code {
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: 12px;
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
    font-size: 12px;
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
  .faint {
    color: var(--text-faint);
  }
</style>
