<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { createAccountRepo, type NewRemoteRepo } from "#lib/api/integrations.ts";
  import { accounts, loadAccounts } from "#lib/stores/accounts.svelte.ts";
  import { CREATE_SCOPES, accountOptionLabel, repoCloneUrl } from "#lib/stores/integrations.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { pushBranch } from "#lib/stores/network.svelte.ts";
  import { getRepoOps, notify } from "#lib/stores/ops.svelte.ts";
  import { closeRemoteRepo, type RemoteRepoRequest } from "#lib/stores/repodialogs.svelte.ts";
  import {
    browser,
    cloneRepo,
    failureText,
    forgetAccount,
    load,
    loadNamespaces,
  } from "#lib/stores/repobrowser.svelte.ts";
  import {
    createErrorKey,
    namespaceLabel,
    newRepoReady,
    suggestRepoName,
    toBrowsed,
    type BrowsedRepo,
  } from "#lib/stores/repobrowser.ts";
  import { repos } from "#lib/stores/repos.svelte.ts";

  let { request }: { request: RemoteRepoRequest } = $props();

  // The request only seeds the form; it does not change while the dialog is open.
  // svelte-ignore state_referenced_locally
  const publish = request.mode === "publish";
  // svelte-ignore state_referenced_locally
  const publishPath = request.mode === "publish" ? request.path : "";

  let accountId = $state("");
  /** Slug of the chosen namespace, empty for the user's own space. */
  let namespaceSlug = $state("");
  // svelte-ignore state_referenced_locally
  let name = $state(request.mode === "publish" ? suggestRepoName(request.name) : "");
  let description = $state("");
  let isPrivate = $state(true);
  let readme = $state(!publish);
  let projectKey = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let created = $state<BrowsedRepo | null>(null);
  let nameInput = $state<HTMLInputElement>();

  const account = $derived(accounts.list.find((a) => a.id === accountId));
  const provider = $derived(account?.provider ?? "github");
  const namespaces = $derived(browser.namespaces[accountId] ?? []);
  const ready = $derived(
    !!account && !busy && newRepoReady({ name, namespaceSlug: namespaceSlug || null, provider }),
  );

  onMount(async () => {
    if (!accounts.loaded) {
      try {
        await loadAccounts();
      } catch (e) {
        error = failureText(e);
      }
    }
    const preferred = browser.selection.accountId;
    const first =
      accounts.list.find((a) => a.id === preferred) ??
      accounts.list.find((a) => a.isDefault) ??
      accounts.list[0];
    if (first) await chooseAccount(first.id);
    nameInput?.focus();
  });

  async function chooseAccount(id: string): Promise<void> {
    accountId = id;
    namespaceSlug = "";
    await loadNamespaces(id);
    // Bitbucket has no personal space: start on the first workspace.
    const chosen = accounts.list.find((a) => a.id === id);
    if (chosen?.provider === "bitbucket") namespaceSlug = browser.namespaces[id]?.[0]?.slug ?? "";
  }

  function failure(e: unknown): string {
    const key = createErrorKey(e);
    return key ? t(key, { scopes: CREATE_SCOPES[provider] }) : failureText(e);
  }

  async function submit(): Promise<void> {
    if (!ready || !account) return;
    const ns = namespaces.find((n) => n.slug === namespaceSlug);
    const body: NewRemoteRepo = {
      name: name.trim(),
      description: description.trim() || null,
      private: isPrivate,
      initReadme: provider !== "bitbucket" && !publish && readme,
      namespace: ns ? { id: ns.id, slug: ns.slug } : null,
      projectKey: provider === "bitbucket" && projectKey.trim() ? projectKey.trim() : null,
    };
    busy = true;
    error = null;
    try {
      const repo = await createAccountRepo(account.id, body);
      forgetAccount(account.id);
      const row = toBrowsed(account, [repo])[0];
      if (publish) {
        await publishTo(row);
      } else {
        created = row;
        if (repos.browserOpen) void load();
      }
    } catch (e) {
      error = failure(e);
    } finally {
      busy = false;
    }
  }

  /** Adds the new repository as `origin` and pushes the current branch with its upstream. */
  async function publishTo(row: BrowsedRepo): Promise<void> {
    const added = await getRepoOps(publishPath).addRemote(
      "origin",
      repoCloneUrl(row, prefs.cloneProtocol),
    );
    if (!added.ok) {
      closeRemoteRepo();
      return;
    }
    closeRemoteRepo();
    const pushed = await pushBranch(publishPath, { remote: "origin", setUpstream: true });
    if (pushed.ok) notify(t("remotes.new.published", { name: row.fullName }));
  }

  async function cloneNow(): Promise<void> {
    const row = created;
    closeRemoteRepo();
    if (row) await cloneRepo(row);
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && !busy) {
      event.preventDefault();
      event.stopPropagation();
      closeRemoteRepo();
    } else if (
      event.key === "Enter" &&
      !created &&
      !(event.target instanceof HTMLButtonElement) &&
      !(event.target instanceof HTMLSelectElement)
    ) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => !busy && closeRemoteRepo()}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="remote-new-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="remote-new-title">
      {publish ? t("remotes.publish.title") : t("remotes.new.title")}
    </h3>

    {#if created}
      <p class="ok" role="status">{t("remotes.new.created", { name: created.fullName })}</p>
      <div class="actions">
        <button class="btn" onclick={closeRemoteRepo}>{t("remotes.new.done")}</button>
        <button class="btn primary" onclick={() => void cloneNow()}>
          {t("remotes.new.cloneNow")}
        </button>
      </div>
    {:else if accounts.loaded && accounts.list.length === 0}
      <p class="status">{t("remotes.new.noAccounts")}</p>
      <div class="actions">
        <button class="btn" onclick={closeRemoteRepo}>{t("dialog.cancel")}</button>
      </div>
    {:else}
      {#if publish}<p class="status">{t("remotes.new.publish.hint")}</p>{/if}

      <label class="field">
        <span>{t("remotes.new.account")}</span>
        <select
          value={accountId}
          onchange={(e) => void chooseAccount(e.currentTarget.value)}
          disabled={busy}
        >
          {#each accounts.list as option (option.id)}
            <option value={option.id}>{accountOptionLabel(option)}</option>
          {/each}
        </select>
      </label>

      <label class="field">
        <span>{t("remotes.new.namespace")}</span>
        <select bind:value={namespaceSlug} disabled={busy || !account}>
          {#if provider !== "bitbucket"}
            <option value="">
              {t("remotes.new.namespace.user", { name: account?.username ?? "" })}
            </option>
          {/if}
          {#each namespaces as ns (ns.slug)}
            <option value={ns.slug}>{namespaceLabel(ns)}</option>
          {/each}
        </select>
      </label>
      {#if provider === "bitbucket"}<p class="status">{t("remotes.new.bitbucket")}</p>{/if}

      <label class="field">
        <span>{t("remotes.new.name")}</span>
        <input
          bind:this={nameInput}
          bind:value={name}
          disabled={busy}
          spellcheck="false"
          autocomplete="off"
        />
      </label>

      <label class="field">
        <span>{t("remotes.new.description")}</span>
        <input bind:value={description} disabled={busy} autocomplete="off" />
      </label>

      {#if provider === "bitbucket"}
        <label class="field">
          <span>{t("remotes.new.project")}</span>
          <input bind:value={projectKey} disabled={busy} spellcheck="false" autocomplete="off" />
        </label>
      {/if}

      <label class="check">
        <input type="checkbox" bind:checked={isPrivate} disabled={busy} />
        <span>{t("remotes.new.private")}</span>
      </label>
      <p class="status">{t("remotes.new.private.hint")}</p>

      {#if !publish && provider !== "bitbucket"}
        <label class="check">
          <input type="checkbox" bind:checked={readme} disabled={busy} />
          <span>{t("remotes.new.readme")}</span>
        </label>
      {/if}

      {#if error}<p class="failure" role="alert">{error}</p>{/if}

      <div class="actions">
        <button class="btn" disabled={busy} onclick={closeRemoteRepo}>{t("dialog.cancel")}</button>
        <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
          {#if busy}
            {publish ? t("remotes.new.publishing") : t("remotes.new.creating")}
          {:else}
            {publish ? t("remotes.new.publish") : t("remotes.new.create")}
          {/if}
        </button>
      </div>
    {/if}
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
    width: min(480px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    padding: 18px 20px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface-2);
    box-shadow: var(--shadow);
  }
  h3 {
    margin: 0 0 10px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .field {
    display: block;
    margin-bottom: 8px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .field > span {
    display: block;
    margin-bottom: 4px;
  }
  input:not([type="checkbox"]),
  select {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  input:focus,
  select:focus {
    outline: none;
    border-color: var(--accent);
  }
  input:disabled,
  select:disabled {
    opacity: 0.6;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .check input {
    accent-color: var(--accent);
  }
  .status {
    margin: 2px 0 8px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
    overflow-wrap: anywhere;
  }
  .ok {
    margin: 4px 0 0;
    font-size: calc(13px * var(--ui-scale, 1));
    color: var(--status-added);
  }
  .failure {
    margin: 8px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-deleted);
    overflow-wrap: anywhere;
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
