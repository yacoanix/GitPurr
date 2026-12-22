<script lang="ts">
  import { i18n, t } from "#lib/i18n/index.ts";
  import type { PullRequest } from "#lib/api/pullrequests.ts";
  import UserAvatar from "./UserAvatar.svelte";
  import { formatDate } from "#lib/components/graph/format.ts";
  import { checkoutPr, copyLink, openInBrowser } from "#lib/stores/prdialogs.svelte.ts";
  import { getRepoOps } from "#lib/stores/ops.svelte.ts";
  import { getPullRequests } from "#lib/stores/pullrequests.svelte.ts";
  import { isoToUnix, nounKey } from "#lib/stores/pullrequests.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";

  interface Props {
    path: string;
    pr: PullRequest;
    onclose: () => void;
  }

  let { path, pr, onclose }: Props = $props();

  const hosting = $derived(getPullRequests(path).hosting);
  const noun = $derived(hosting ? t(nounKey(hosting.provider)) : t("pr.noun.pull"));
  const ops = $derived(getRepoOps(path));
  const created = $derived(isoToUnix(pr.createdAt));
  const updated = $derived(isoToUnix(pr.updatedAt));

  function when(unix: number | null): string {
    return unix === null ? "" : formatDate(unix, Date.now(), i18n.locale, t, prefs.dateFormat);
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onclose}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="pr-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <header>
      <span class="state {pr.state}">{t(`pr.state.${pr.state}`)}</span>
      {#if pr.draft}<span class="state draft">{t("pr.draft")}</span>{/if}
      <span class="num">{noun} #{pr.number}</span>
    </header>
    <h3 id="pr-title">{pr.title}</h3>

    <div class="meta">
      {#if pr.author}
        <span class="author">
          <UserAvatar
            name={pr.author.displayName}
            seed={pr.author.username}
            url={pr.author.avatarUrl}
            size={20}
          />
          {pr.author.displayName}
        </span>
      {/if}
      {#if created !== null}<span>{t("pr.opened", { when: when(created) })}</span>{/if}
      {#if updated !== null && updated !== created}
        <span>{t("pr.updated", { when: when(updated) })}</span>
      {/if}
    </div>

    <p class="branches">
      <code>{pr.sourceBranch}</code>
      <span aria-hidden="true">→</span>
      <code>{pr.targetBranch}</code>
      {#if !pr.sameRepo && pr.sourceRepo}
        <span class="fork">{t("pr.fromFork", { repo: pr.sourceRepo })}</span>
      {/if}
    </p>

    <div class="body" class:empty={!pr.body}>
      {pr.body ?? t("pr.noDescription")}
    </div>

    <div class="actions">
      <button class="btn" onclick={() => void copyLink(pr.webUrl)}>{t("pr.copyLink")}</button>
      <button class="btn" onclick={() => void openInBrowser(pr.webUrl)}>
        {t("pr.openBrowser")}
      </button>
      <span class="spacer"></span>
      <button class="btn" onclick={onclose}>{t("pr.close")}</button>
      <button
        class="btn primary"
        disabled={ops.locked || pr.state !== "open"}
        title={pr.state !== "open" ? t("pr.checkout.closed") : undefined}
        onclick={() => void checkoutPr(path, pr)}
      >
        {t("pr.checkout")}
      </button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    animation: gp-fade-in 0.12s ease-out;
    position: fixed;
    inset: 0;
    z-index: 200;
    display: grid;
    place-items: center;
    background: rgba(5, 3, 15, 0.55);
  }
  .dialog {
    animation: gp-dialog-in 0.12s ease-out;
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    display: flex;
    flex-direction: column;
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .num {
    color: var(--text-muted);
  }
  .state {
    padding: 1px 8px;
    border-radius: 10px;
    border: 1px solid currentColor;
    font-weight: 600;
    text-transform: capitalize;
  }
  .state.open {
    color: var(--status-added);
  }
  .state.merged {
    color: var(--accent);
  }
  .state.closed {
    color: var(--status-deleted);
  }
  .state.draft {
    color: var(--text-muted);
  }
  h3 {
    margin: 8px 0;
    font-size: calc(16px * var(--ui-scale, 1));
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 14px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .author {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
  }
  .branches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 10px 0;
    font-size: calc(12px * var(--ui-scale, 1));
  }
  code {
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--surface-3);
    font-family: var(--diff-font, ui-monospace, "Cascadia Mono", Consolas, monospace);
    overflow-wrap: anywhere;
  }
  .fork {
    color: var(--text-faint);
  }
  .body {
    min-height: 60px;
    max-height: 260px;
    overflow-y: auto;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-1);
    font-size: calc(13px * var(--ui-scale, 1));
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .body.empty {
    color: var(--text-faint);
    font-style: italic;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 14px;
  }
  .spacer {
    flex: 1;
  }
  .btn {
    padding: 6px 14px;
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
  .btn.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
  .btn.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
