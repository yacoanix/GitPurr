<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { getCommitDetail } from "#lib/api/diff.ts";
  import { hostingDefaultBranch } from "#lib/api/pullrequests.ts";
  import { createPr } from "#lib/stores/prdialogs.svelte.ts";
  import { getPullRequests } from "#lib/stores/pullrequests.svelte.ts";
  import {
    createReady,
    isPushed,
    nounKey,
    pickTarget,
    suggestTitle,
    targetOptions,
  } from "#lib/stores/pullrequests.ts";
  import { repos } from "#lib/stores/repos.svelte.ts";
  import { openSettings } from "#lib/stores/settings.svelte.ts";

  interface Props {
    path: string;
    /** Branch to start from; the current branch when omitted. */
    source: string | null;
    onclose: () => void;
  }

  let { path, source: initialSource, onclose }: Props = $props();

  const tab = $derived(repos.tabs.find((tb) => tb.id === path) ?? null);
  const hosting = $derived(getPullRequests(path).hosting);
  const noun = $derived(hosting ? t(nounKey(hosting.provider)) : t("pr.noun.pull"));
  const locals = $derived(tab?.refs?.local ?? []);

  let source = $state(untrack(() => initialSource ?? tab?.info.head ?? locals[0]?.name ?? ""));
  let target = $state("");
  let title = $state("");
  let body = $state("");
  let draft = $state(false);
  let pushFirst = $state(true);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let errorKind = $state<string | null>(null);
  let titleTouched = false;
  let targetTouched = false;
  let providerDefault: string | null = null;
  let titleInput = $state<HTMLInputElement>();

  const branch = $derived(locals.find((b) => b.name === source));
  const pushed = $derived(isPushed(hosting, branch));
  const targets = $derived(
    hosting ? targetOptions(tab?.refs?.remotes ?? [], hosting.remote, source) : [],
  );
  const ready = $derived(createReady({ source, target, title, busy }));

  onMount(() => {
    titleInput?.focus();
    void hostingDefaultBranch(path)
      .then((name) => {
        providerDefault = name;
        if (!targetTouched) target = pickTarget(targets, providerDefault);
      })
      .catch(() => {});
  });

  // Target follows the source: it may not be the same branch.
  $effect(() => {
    const options = targets;
    if (!targetTouched || !options.includes(untrack(() => target))) {
      target = pickTarget(options, providerDefault);
    }
  });

  // Title follows the last commit of the source branch until the user types one.
  $effect(() => {
    const name = source;
    const sha = untrack(() => locals.find((b) => b.name === name)?.sha);
    if (titleTouched) return;
    title = suggestTitle(null, name);
    if (!sha) return;
    let stale = false;
    getCommitDetail(path, sha)
      .then((detail) => {
        if (!stale && !titleTouched) title = suggestTitle(detail.summary, name);
      })
      .catch(() => {});
    return () => {
      stale = true;
    };
  });

  async function submit(): Promise<void> {
    if (!ready) return;
    busy = true;
    error = null;
    errorKind = null;
    const result = await createPr(
      path,
      { source, target, title: title.trim(), body, draft },
      !pushed && pushFirst,
      hosting?.remote ?? null,
    );
    busy = false;
    if (result.ok) {
      onclose();
    } else {
      error = result.message || null;
      errorKind = result.kind;
    }
  }

  function connect(): void {
    onclose();
    openSettings("integrations");
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      if (!busy) onclose();
    } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => !busy && onclose()}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="create-pr-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="create-pr-title">{t("pr.create", { noun })}</h3>

    <div class="row">
      <label class="field">
        <span>{t("pr.source")}</span>
        <select bind:value={source} disabled={busy}>
          {#each locals as b (b.name)}
            <option value={b.name}>{b.name}</option>
          {/each}
        </select>
      </label>
      <span class="arrow" aria-hidden="true">→</span>
      <label class="field">
        <span>{t("pr.target")}</span>
        <select
          bind:value={target}
          disabled={busy}
          onchange={() => {
            targetTouched = true;
          }}
        >
          {#each targets as name (name)}
            <option value={name}>{name}</option>
          {:else}
            <option value="">{t("pr.noTargets")}</option>
          {/each}
        </select>
      </label>
    </div>

    <label class="field">
      <span>{t("pr.titleField")}</span>
      <input
        bind:this={titleInput}
        bind:value={title}
        disabled={busy}
        spellcheck="false"
        autocomplete="off"
        oninput={() => {
          titleTouched = true;
        }}
      />
    </label>

    <label class="field">
      <span>{t("pr.description")}</span>
      <textarea bind:value={body} rows="6" disabled={busy}></textarea>
    </label>

    <label class="check">
      <input type="checkbox" bind:checked={draft} disabled={busy} />
      {t("pr.asDraft")}
    </label>

    {#if !pushed && source}
      <label class="check">
        <input type="checkbox" bind:checked={pushFirst} disabled={busy} />
        {t("pr.pushFirst", { branch: source })}
      </label>
      {#if !pushFirst}<p class="note">{t("pr.notPushedWarning")}</p>{/if}
    {/if}

    {#if error}<p class="failure" role="alert">{error}</p>{/if}
    {#if errorKind === "noAccount"}
      <button class="link" onclick={connect}>{t("pr.connect")}</button>
    {/if}

    <div class="actions">
      <button class="btn" disabled={busy} onclick={onclose}>{t("dialog.cancel")}</button>
      <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
        {busy ? t("pr.creating") : t("pr.createConfirm")}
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
    width: min(520px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 12px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }
  .row .field {
    flex: 1;
    min-width: 0;
  }
  .arrow {
    padding-bottom: 14px;
    color: var(--text-muted);
  }
  .field {
    display: block;
    margin-bottom: 10px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .field > span {
    display: block;
    margin-bottom: 4px;
  }
  input:not([type="checkbox"]),
  select,
  textarea {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  textarea {
    resize: vertical;
  }
  input:focus,
  select:focus,
  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .note {
    margin: 0 0 6px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .failure {
    margin: 10px 0 4px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-deleted);
    overflow-wrap: anywhere;
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    text-decoration: underline;
    cursor: pointer;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 14px;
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
