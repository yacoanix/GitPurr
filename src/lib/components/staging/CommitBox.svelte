<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { getRepoCommit } from "#lib/stores/commit.svelte.ts";
  import { getRepoStatus } from "#lib/stores/status.svelte.ts";
  import { getRepoIdentity } from "#lib/stores/identity.svelte.ts";
  import { SUMMARY_WARN_LENGTH, summaryLength, summaryState } from "./commit";
  import AiGenerate from "./AiGenerate.svelte";

  let { path }: { path: string } = $props();

  const status = $derived(getRepoStatus(path));
  const draft = $derived(getRepoCommit(path));
  const stagedCount = $derived(status.staged.length);
  const enabled = $derived(draft.canCommit(stagedCount));
  const state = $derived(summaryState(draft.summary));
  const length = $derived(summaryLength(draft.summary));
  const account = $derived(getRepoIdentity(path));

  const label = $derived(
    draft.amend
      ? t("commit.amendButton")
      : stagedCount === 1
        ? t("commit.button.one")
        : t("commit.button", { count: stagedCount }),
  );

  onMount(() => {
    void draft.loadIdentity();
    void account.refresh();
  });

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void draft.submit();
    }
  }
</script>

<form
  class="box"
  onsubmit={(e) => {
    e.preventDefault();
    void draft.submit();
  }}
>
  <div class="summary-row">
    <input
      class="summary"
      type="text"
      placeholder={t("commit.summary")}
      aria-label={t("commit.summary")}
      value={draft.summary}
      oninput={(e) => draft.setSummary(e.currentTarget.value)}
      onkeydown={onKeydown}
      disabled={draft.busy}
    />
    <span
      class="counter"
      class:warn={state === "warn"}
      title={t("commit.counterHint", { max: SUMMARY_WARN_LENGTH })}
    >
      {length}
    </span>
  </div>
  <textarea
    class="body"
    rows="4"
    placeholder={t("commit.description")}
    aria-label={t("commit.description")}
    value={draft.body}
    oninput={(e) => draft.setBody(e.currentTarget.value)}
    onkeydown={onKeydown}
    disabled={draft.busy}></textarea>

  <AiGenerate {path} />

  <label class="amend">
    <input
      type="checkbox"
      checked={draft.amend}
      disabled={draft.busy}
      onchange={(e) => void draft.setAmend(e.currentTarget.checked)}
    />
    {t("commit.amend")}
  </label>

  {#if account.mismatch && account.status?.expected && draft.hasIdentity && draft.identity}
    <p
      class="author warn"
      data-testid="identity-mismatch"
      title={t("identity.commit.hint", {
        account: account.status.accountLabel ?? "",
        email: account.status.expected.email,
      })}
    >
      {t("commit.as", { name: draft.identity.name ?? "", email: draft.identity.email ?? "" })}
      <button
        type="button"
        class="fix"
        disabled={account.busy || draft.busy}
        onclick={() => void account.apply()}
      >
        {t("identity.commit.fix", { email: account.status.expected.email })}
      </button>
    </p>
  {:else if draft.hasIdentity && draft.identity}
    <p class="author">
      {t("commit.as", { name: draft.identity.name ?? "", email: draft.identity.email ?? "" })}
    </p>
  {:else if draft.identity}
    <p class="author warn" role="alert">{t("commit.noIdentity")}</p>
  {/if}

  {#if draft.error}
    <div class="error" role="alert">
      <div class="error-head">
        <strong>{t("commit.failed")}</strong>
        <button
          type="button"
          class="dismiss"
          aria-label={t("error.dismiss")}
          title={t("error.dismiss")}
          onclick={() => (draft.error = null)}
        >
          ×
        </button>
      </div>
      <pre>{draft.error}</pre>
    </div>
  {/if}

  <button class="commit" type="submit" disabled={!enabled}>
    {draft.busy ? t("commit.committing") : label}
  </button>
</form>

<style>
  .box {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px 12px;
    border-top: 1px solid var(--border);
    background: var(--surface-1);
  }
  .summary-row {
    position: relative;
  }
  .summary,
  .body {
    width: 100%;
    padding: 7px 10px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .summary {
    padding-right: 42px;
  }
  .body {
    resize: vertical;
    min-height: 64px;
    max-height: 240px;
    line-height: 1.4;
  }
  .summary:focus,
  .body:focus {
    outline: none;
    border-color: var(--accent);
  }
  .counter {
    position: absolute;
    top: 50%;
    right: 10px;
    transform: translateY(-50%);
    font-size: calc(11px * var(--ui-scale, 1));
    font-variant-numeric: tabular-nums;
    color: var(--text-faint);
    pointer-events: none;
  }
  .counter.warn {
    color: var(--status-modified);
    font-weight: 700;
  }
  .amend {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: calc(12.5px * var(--ui-scale, 1));
    color: var(--text-muted);
    cursor: pointer;
  }
  .amend input {
    accent-color: var(--accent);
  }
  .author {
    margin: 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
    overflow-wrap: anywhere;
  }
  .author.warn {
    color: var(--status-modified);
  }
  .fix {
    margin-left: 4px;
    padding: 0 6px;
    border: 1px solid var(--status-modified);
    border-radius: 4px;
    background: transparent;
    color: var(--status-modified);
    font: inherit;
    cursor: pointer;
  }
  .fix:hover:not(:disabled) {
    background: color-mix(in srgb, var(--status-modified) 16%, transparent);
  }
  .fix:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .error {
    padding: 8px 10px;
    border: 1px solid var(--status-deleted);
    border-radius: 6px;
    background: var(--diff-del-bg);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  .error-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--diff-del-fg);
  }
  .error pre {
    margin: 6px 0 0;
    max-height: 160px;
    overflow: auto;
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(11.5px * var(--ui-scale, 1));
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .dismiss {
    width: 20px;
    height: 20px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    font-size: calc(16px * var(--ui-scale, 1));
    line-height: 1;
    cursor: pointer;
  }
  .dismiss:hover {
    background: var(--hover);
  }
  .commit {
    padding: 8px 14px;
    border: none;
    border-radius: 6px;
    background: var(--accent);
    color: var(--accent-contrast);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    font-weight: 600;
    cursor: pointer;
  }
  .commit:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .commit:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
