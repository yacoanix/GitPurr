<script lang="ts">
  import Loading from "#lib/components/common/Loading.svelte";
  import { onDestroy, onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { t, type MessageKey } from "#lib/i18n/index.ts";
  import { cancelClone, type CloneOptions } from "#lib/api/clone.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { closeClone } from "#lib/stores/repodialogs.svelte.ts";
  import { openRepo } from "#lib/stores/repos.svelte.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { newCloneId, runClone } from "./clonejob";
  import {
    CLONE_PARENT_KEY,
    cloneErrorMessage,
    cloneProblems,
    deriveFolderName,
    errorKind,
    joinPath,
    loadParent,
    parseCloneUrl,
    parseDepth,
    saveParent,
  } from "./clone";
  import { listAccountRepos, type RepoSummary } from "#lib/api/integrations.ts";
  import { accounts, loadAccounts } from "#lib/stores/accounts.svelte.ts";
  import {
    REPO_SEARCH_DELAY_MS,
    accountOptionLabel,
    integrationErrorKey,
    mergeRepos,
    repoCloneUrl,
    type CloneProtocol,
  } from "#lib/stores/integrations.ts";

  type Mode = "url" | "account";
  let mode = $state<Mode>("url");
  let accountId = $state("");
  let search = $state("");
  let repos = $state<RepoSummary[]>([]);
  let repoPage = $state(1);
  let hasMore = $state(false);
  let listing = $state(false);
  let listError = $state<string | null>(null);
  /** The listing failed on the keychain: nothing else in the dialog reruns it. */
  let listRetry = $state(false);
  let picked = $state<RepoSummary | null>(null);
  let protocol = $state<CloneProtocol>(prefs.cloneProtocol);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let listRequest = 0;

  let url = $state("");
  let parent = $state(loadParent(CLONE_PARENT_KEY, globalThis.localStorage));
  let name = $state("");
  let nameTouched = false;
  let branch = $state("");
  let depth = $state("");
  let recurse = $state(false);
  let running = $state(false);
  let percent = $state<number | null>(null);
  let phase = $state<string | null>(null);
  let error = $state<string | null>(null);
  let urlInput = $state<HTMLInputElement>();
  let jobId = "";

  const problems = $derived(cloneProblems({ url, parent, name, depth }));
  const ready = $derived(problems.length === 0 && !running);
  const urlBad = $derived(url.trim() !== "" && parseCloneUrl(url) === null);
  const target = $derived(parent.trim() !== "" && name.trim() !== "" ? joinPath(parent, name) : "");

  function setMode(next: Mode): void {
    if (running || next === mode) return;
    mode = next;
    error = null;
    if (next === "account") {
      if (!accounts.loaded) {
        loadAccounts()
          .then(selectFirstAccount)
          .catch((e) => (listError = errorMessage(e)));
      } else {
        selectFirstAccount();
      }
      applyPicked();
    } else {
      url = "";
      name = "";
      nameTouched = false;
      queueMicrotask(() => urlInput?.focus());
    }
  }

  function selectFirstAccount(): void {
    if (accountId === "" && accounts.list.length > 0) {
      accountId = (accounts.list.find((a) => a.isDefault) ?? accounts.list[0]).id;
      void fetchRepos(true);
    }
  }

  async function fetchRepos(reset: boolean): Promise<void> {
    if (accountId === "") return;
    const request = ++listRequest;
    listing = true;
    listError = null;
    listRetry = false;
    if (reset) {
      repos = [];
      repoPage = 1;
      hasMore = false;
    }
    try {
      const page = await listAccountRepos(
        accountId,
        search.trim() || null,
        reset ? 1 : repoPage + 1,
      );
      if (request !== listRequest) return;
      repos = reset ? page.repos : mergeRepos(repos, page.repos);
      repoPage = page.page;
      hasMore = page.hasMore;
    } catch (e) {
      if (request !== listRequest) return;
      const key = integrationErrorKey(errorKind(e));
      listError = key ? t(key) : errorMessage(e);
      listRetry = errorKind(e) === "secretStorage";
    } finally {
      if (request === listRequest) listing = false;
    }
  }

  function onSearch(): void {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => void fetchRepos(true), REPO_SEARCH_DELAY_MS);
  }

  function onAccount(): void {
    picked = null;
    applyPicked();
    void fetchRepos(true);
  }

  function setProtocol(next: CloneProtocol): void {
    protocol = next;
    applyPicked();
  }

  function pickRepo(repo: RepoSummary): void {
    picked = repo;
    if (protocol === "ssh" && !repo.cloneSsh) protocol = "https";
    applyPicked();
    if (!nameTouched) name = deriveFolderName(repo.name);
  }

  /** Mirrors the picked repository and protocol into the shared URL field. */
  function applyPicked(): void {
    url = picked ? repoCloneUrl(picked, protocol) : "";
  }

  onMount(() => urlInput?.focus());
  onDestroy(() => clearTimeout(searchTimer));

  function onUrl(): void {
    if (!nameTouched) name = deriveFolderName(url);
  }

  async function browse(): Promise<void> {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") parent = picked;
  }

  async function submit(): Promise<void> {
    if (!ready) return;
    const depthValue = parseDepth(depth);
    const options: CloneOptions = {
      url: url.trim(),
      parent: parent.trim(),
      name: name.trim(),
      branch: branch.trim() || null,
      depth: depthValue === "invalid" ? null : depthValue,
      recurseSubmodules: recurse,
    };
    jobId = newCloneId();
    running = true;
    percent = null;
    phase = null;
    error = null;
    try {
      const path = await runClone(jobId, options, (p, pct) => {
        phase = p;
        percent = pct;
      });
      saveParent(CLONE_PARENT_KEY, options.parent, globalThis.localStorage);
      closeClone();
      await openRepo(path);
    } catch (e) {
      // A cancelled clone just returns to the form.
      if (errorKind(e) !== "cancelled") error = cloneErrorMessage(errorKind(e), errorMessage(e));
    } finally {
      running = false;
    }
  }

  async function cancel(): Promise<void> {
    if (running) {
      try {
        await cancelClone(jobId);
      } catch {
        // The clone promise reports the outcome.
      }
      return;
    }
    closeClone();
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void cancel();
    } else if (
      event.key === "Enter" &&
      !(event.target instanceof HTMLButtonElement) &&
      !(event.target instanceof HTMLSelectElement) &&
      !(event.target instanceof HTMLInputElement && event.target.type === "search")
    ) {
      event.preventDefault();
      void submit();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={() => !running && closeClone()}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="clone-title"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <h3 id="clone-title">{t("clone.title")}</h3>

    <div class="tabs" role="tablist">
      <button
        class="tab"
        role="tab"
        aria-selected={mode === "url"}
        class:active={mode === "url"}
        onclick={() => setMode("url")}
      >
        {t("clone.mode.url")}
      </button>
      <button
        class="tab"
        role="tab"
        aria-selected={mode === "account"}
        class:active={mode === "account"}
        onclick={() => setMode("account")}
      >
        {t("clone.mode.account")}
      </button>
    </div>

    {#if mode === "url"}
      <label class="field">
        <span>{t("clone.url")}</span>
        <input
          bind:this={urlInput}
          bind:value={url}
          oninput={onUrl}
          class:invalid={urlBad}
          disabled={running}
          placeholder="https://github.com/user/repo.git"
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <p class="status" class:error={urlBad}>
        {urlBad ? t("clone.url.invalid") : t("clone.url.hint")}
      </p>
    {:else if accounts.loaded && accounts.list.length === 0}
      <p class="status">{t("clone.account.none")}</p>
    {:else}
      <label class="field">
        <span>{t("clone.account")}</span>
        <select bind:value={accountId} onchange={onAccount} disabled={running}>
          {#each accounts.list as account (account.id)}
            <option value={account.id}>{accountOptionLabel(account)}</option>
          {/each}
        </select>
      </label>
      <input
        class="search"
        type="search"
        bind:value={search}
        oninput={onSearch}
        disabled={running}
        placeholder={t("clone.account.search")}
        aria-label={t("clone.account.search")}
        spellcheck="false"
        autocomplete="off"
      />
      <ul class="repos" aria-label={t("clone.account.repos")}>
        {#each repos as repo (repo.fullName)}
          <li>
            <button
              class="repo"
              class:selected={picked?.fullName === repo.fullName}
              disabled={running}
              onclick={() => pickRepo(repo)}
            >
              <span class="repo-name">
                {repo.fullName}
                {#if repo.private}<span class="badge">{t("clone.account.private")}</span>{/if}
              </span>
              {#if repo.description}<span class="repo-desc">{repo.description}</span>{/if}
            </button>
          </li>
        {/each}
        {#if listing}
          <li class="repo-note"><Loading text={t("status.loading")} /></li>
        {:else if repos.length === 0 && !listError}
          <li class="repo-note">{t("clone.account.empty")}</li>
        {/if}
        {#if hasMore && !listing}
          <li>
            <button class="repo more" onclick={() => void fetchRepos(false)}>
              {t("clone.account.more")}
            </button>
          </li>
        {/if}
      </ul>
      {#if listError}<p class="failure" role="alert">{listError}</p>{/if}
      {#if listRetry}
        <button class="btn retry" type="button" onclick={() => void fetchRepos(true)}>
          {t("error.retry")}
        </button>
      {/if}
      {#if picked}
        <div class="protocol" role="radiogroup" aria-label={t("clone.account.protocol")}>
          <label>
            <input
              type="radio"
              value="https"
              bind:group={protocol}
              onchange={() => setProtocol("https")}
              disabled={running}
            />
            HTTPS
          </label>
          <label>
            <input
              type="radio"
              value="ssh"
              bind:group={protocol}
              onchange={() => setProtocol("ssh")}
              disabled={running || !picked.cloneSsh}
            />
            SSH
          </label>
        </div>
        <p class="status">{url}</p>
      {/if}
    {/if}

    <label class="field">
      <span>{t("clone.parent")}</span>
      <div class="row">
        <input bind:value={parent} disabled={running} spellcheck="false" autocomplete="off" />
        <button class="btn" type="button" disabled={running} onclick={() => void browse()}>
          {t("worktree.browse")}
        </button>
      </div>
    </label>

    <label class="field">
      <span>{t("clone.name")}</span>
      <input
        bind:value={name}
        oninput={() => (nameTouched = true)}
        disabled={running}
        spellcheck="false"
        autocomplete="off"
      />
    </label>
    {#if target}<p class="status">{t("clone.target", { path: target })}</p>{/if}

    <div class="grid">
      <label class="field">
        <span>{t("clone.branch")}</span>
        <input
          bind:value={branch}
          disabled={running}
          placeholder={t("clone.branch.placeholder")}
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <label class="field">
        <span>{t("clone.depth")}</span>
        <input
          bind:value={depth}
          class:invalid={problems.includes("depth")}
          disabled={running}
          placeholder={t("clone.depth.placeholder")}
          inputmode="numeric"
          autocomplete="off"
        />
      </label>
    </div>

    <label class="check">
      <input type="checkbox" bind:checked={recurse} disabled={running} />
      <span>{t("clone.recurse")}</span>
    </label>

    {#if running}
      <div class="progress" aria-live="polite">
        <div
          class="bar"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={percent ?? undefined}
        >
          <div
            class="fill"
            class:indeterminate={percent === null}
            style:width={percent === null ? undefined : `${percent}%`}
          ></div>
        </div>
        <span class="phase">
          {phase ? t(`progress.${phase}` as MessageKey) : t("clone.starting")}
          {percent !== null ? `· ${percent}%` : ""}
        </span>
      </div>
    {/if}
    {#if error}<p class="failure" role="alert">{error}</p>{/if}
    <p class="note">
      {mode === "account" && protocol === "https"
        ? t("clone.credentials.account")
        : t("clone.credentials")}
    </p>

    <div class="actions">
      <button class="btn" onclick={() => void cancel()}>
        {running ? t("clone.cancel") : t("dialog.cancel")}
      </button>
      <button class="btn primary" disabled={!ready} onclick={() => void submit()}>
        {t("clone.confirm")}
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
    margin: 0 0 10px;
    font-size: calc(15px * var(--ui-scale, 1));
  }
  .field {
    display: block;
    margin-bottom: 4px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .field > span {
    display: block;
    margin-bottom: 4px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .tabs {
    display: flex;
    gap: 4px;
    margin-bottom: 10px;
    border-bottom: 1px solid var(--border);
  }
  .tab {
    padding: 6px 12px;
    border: none;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .tab:hover {
    color: var(--text);
  }
  .tab.active {
    border-bottom-color: var(--accent);
    color: var(--text);
  }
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
  .search {
    margin-top: 6px;
  }
  .repos {
    max-height: 190px;
    margin: 6px 0 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface-1);
  }
  .repo {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    padding: 6px 9px;
    border: none;
    border-left: 2px solid transparent;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    text-align: left;
    cursor: pointer;
  }
  .repo:hover:not(:disabled) {
    background: var(--hover);
  }
  .repo.selected {
    border-left-color: var(--accent);
    background: var(--surface-3);
  }
  .repo.more {
    color: var(--accent);
    text-align: center;
  }
  .repo-name {
    font-weight: 600;
  }
  .repo-desc,
  .repo-note {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .repo-note {
    padding: 8px 9px;
  }
  .badge {
    margin-left: 6px;
    padding: 0 6px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    color: var(--text-muted);
    font-size: calc(10px * var(--ui-scale, 1));
    font-weight: 500;
  }
  .protocol {
    display: flex;
    gap: 16px;
    margin-top: 8px;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .protocol label {
    display: flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
  }
  .protocol input {
    width: auto;
    accent-color: var(--accent);
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
    margin-top: 6px;
  }
  input:not([type="checkbox"]):not([type="radio"]) {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
  input.invalid {
    border-color: var(--status-deleted);
  }
  input:disabled {
    opacity: 0.6;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .status {
    min-height: 16px;
    margin: 2px 0 6px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
    overflow-wrap: anywhere;
  }
  .status.error,
  .failure {
    color: var(--status-deleted);
  }
  .failure {
    margin: 8px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    overflow-wrap: anywhere;
  }
  .retry {
    margin-top: 6px;
  }
  .note {
    margin: 10px 0 0;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .progress {
    margin-top: 12px;
  }
  .bar {
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--border);
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.15s ease;
  }
  .fill.indeterminate {
    width: 30%;
    animation: clone-slide 1.1s ease-in-out infinite;
  }
  @keyframes clone-slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  .phase {
    display: block;
    margin-top: 4px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 14px;
  }
  .btn {
    flex-shrink: 0;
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
