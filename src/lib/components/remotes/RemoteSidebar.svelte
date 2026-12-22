<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import type { Account, RepoScope } from "#lib/api/integrations.ts";
  import { accounts } from "#lib/stores/accounts.svelte.ts";
  import { PROVIDERS, accountsOf } from "#lib/stores/integrations.ts";
  import { browser, loadNamespaces, select } from "#lib/stores/repobrowser.svelte.ts";
  import { ALL_ACCOUNTS, sameSelection, supportsStarred } from "#lib/stores/repobrowser.ts";
  import AccountAvatar from "#lib/components/settings/AccountAvatar.svelte";
  import ProviderIcon from "#lib/components/settings/ProviderIcon.svelte";
  import Avatar from "#lib/components/common/Avatar.svelte";

  interface Props {
    onconnect: () => void;
    onmanage: () => void;
  }
  let { onconnect, onmanage }: Props = $props();

  /** Accounts whose namespaces are showing. */
  let expanded = $state<Record<string, boolean>>({});

  function isSelected(accountId: string, scope: RepoScope): boolean {
    return sameSelection(browser.selection, { accountId, scope });
  }

  function pick(accountId: string, scope: RepoScope): void {
    select({ accountId, scope });
  }

  function open(account: Account): void {
    expanded[account.id] = true;
    void loadNamespaces(account.id);
  }

  function toggle(account: Account): void {
    if (expanded[account.id]) expanded[account.id] = false;
    else open(account);
  }

  function pickAccount(account: Account): void {
    open(account);
    pick(account.id, { kind: "all" });
  }

  // The account of the current selection is always expanded.
  $effect(() => {
    const id = browser.selection.accountId;
    const account = accounts.list.find((a) => a.id === id);
    if (account && expanded[id] === undefined) open(account);
  });
</script>

<nav class="side" aria-label={t("remotes.accounts")}>
  <h2>{t("remotes.accounts")}</h2>
  <button
    class="entry all"
    class:active={isSelected(ALL_ACCOUNTS, { kind: "all" })}
    onclick={() => pick(ALL_ACCOUNTS, { kind: "all" })}
  >
    <span class="label">{t("remotes.all")}</span>
    <span class="count">{accounts.list.length}</span>
  </button>

  {#each PROVIDERS as provider (provider)}
    {@const list = accountsOf(accounts.list, provider)}
    {#if list.length > 0}
      <h3 class="provider">
        <ProviderIcon {provider} size={14} />
        {t(`integrations.provider.${provider}`)}
        <span class="count">{list.length}</span>
      </h3>
    {/if}
    {#each list as account (account.id)}
      {@const isOpen = !!expanded[account.id]}
      <div class="account">
        <div class="head">
          <button
            class="chevron"
            class:open={isOpen}
            aria-expanded={isOpen}
            aria-label={account.displayName}
            onclick={() => toggle(account)}
          >
            ▸
          </button>
          <button
            class="entry"
            class:active={isSelected(account.id, { kind: "all" })}
            title={`${account.displayName} (@${account.username}) · ${account.host}`}
            onclick={() => pickAccount(account)}
          >
            <AccountAvatar {account} size={26} />
            <span class="who">
              <span class="label">{account.displayName}</span>
              <span class="host">{account.host}</span>
            </span>
          </button>
        </div>
        {#if isOpen}
          <div class="children">
            <button
              class="entry sub"
              class:active={isSelected(account.id, { kind: "mine" })}
              onclick={() => pick(account.id, { kind: "mine" })}
            >
              <span class="label">{t("remotes.scope.mine")}</span>
            </button>
            {#each browser.namespaces[account.id] ?? [] as ns (ns.slug)}
              <button
                class="entry sub"
                class:active={isSelected(account.id, { kind: "namespace", slug: ns.slug })}
                title={ns.slug}
                onclick={() => pick(account.id, { kind: "namespace", slug: ns.slug })}
              >
                {#if ns.avatarUrl}
                  <img
                    src={ns.avatarUrl}
                    alt=""
                    width="16"
                    height="16"
                    referrerpolicy="no-referrer"
                  />
                {:else}
                  <Avatar name={ns.name} email={ns.slug} size={16} />
                {/if}
                <span class="label">{ns.name}</span>
              </button>
            {/each}
            {#if supportsStarred(provider)}
              <button
                class="entry sub"
                class:active={isSelected(account.id, { kind: "starred" })}
                onclick={() => pick(account.id, { kind: "starred" })}
              >
                <span class="label">{t("remotes.scope.starred")}</span>
              </button>
            {/if}
            {#if browser.namespaceErrors[account.id]}
              <p class="note" role="alert">{browser.namespaceErrors[account.id]}</p>
            {/if}
          </div>
        {/if}
      </div>
    {/each}
  {/each}

  <div class="foot">
    <button class="btn" onclick={onconnect}>{t("remotes.connect")}</button>
    <button class="link" onclick={onmanage}>{t("remotes.manage")}</button>
  </div>
</nav>

<style>
  .side {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 250px;
    flex-shrink: 0;
    padding: 12px 8px;
    overflow-y: auto;
    border-right: 1px solid var(--border);
    background: var(--surface-1);
  }
  h2 {
    margin: 0 8px 6px;
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .provider {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 14px 0 4px;
    padding: 10px 8px 0;
    border-top: 1px solid var(--border);
    font-size: calc(11px * var(--ui-scale, 1));
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-muted);
  }
  .account {
    margin-top: 2px;
  }
  .account + .account {
    margin-top: 4px;
  }
  .head {
    display: flex;
    align-items: center;
  }
  .chevron {
    width: 22px;
    height: 28px;
    border-radius: 4px;
    flex-shrink: 0;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--text-muted);
    font-size: calc(14px * var(--ui-scale, 1));
    cursor: pointer;
    transition: transform 0.12s ease;
  }
  .chevron:hover {
    background: var(--hover);
    color: var(--text);
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  .entry {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 8px;
    border: none;
    border-left: 2px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    text-align: left;
    cursor: pointer;
  }
  /* A direct child of the column: it must not stretch to fill the height. */
  .entry.all {
    flex: none;
    padding: 8px;
    font-weight: 600;
  }
  .head .entry {
    padding: 6px 8px;
  }
  .head .label {
    font-weight: 600;
  }
  .entry:hover {
    background: var(--hover);
  }
  .entry.active {
    border-left-color: var(--accent);
    background: var(--surface-3);
  }
  .entry.sub {
    width: 100%;
    color: var(--text-muted);
  }
  .entry.sub.active {
    color: var(--text);
  }
  .children {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 2px 0 4px 22px;
    padding-left: 6px;
    border-left: 1px solid var(--border);
  }
  .who {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .host {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .count {
    margin-left: auto;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  img {
    flex-shrink: 0;
    border-radius: 50%;
    object-fit: cover;
    background: var(--surface-3);
  }
  .note {
    margin: 2px 8px;
    font-size: calc(11px * var(--ui-scale, 1));
    color: var(--status-deleted);
  }
  .foot {
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-top: 12px;
    padding: 12px 8px 0;
  }
  .btn {
    padding: 5px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover {
    background: var(--hover);
  }
  .link {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
</style>
