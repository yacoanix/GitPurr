<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import type { Account, ProviderId } from "#lib/api/integrations.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { openExternal } from "#lib/api/system.ts";
  import {
    accounts,
    disconnectAccount,
    loadAccounts,
    makeDefault,
    toggleUseForGit,
  } from "#lib/stores/accounts.svelte.ts";
  import { errorKind } from "#lib/components/common/clone.ts";
  import {
    PROVIDERS,
    REVOKE_URLS,
    accountsOf,
    integrationErrorKey,
  } from "#lib/stores/integrations.ts";
  import AccountAvatar from "./AccountAvatar.svelte";
  import ConfirmDialog from "#lib/components/common/ConfirmDialog.svelte";
  import AccountIdentityEditor from "./AccountIdentityEditor.svelte";
  import ConnectAccountDialog from "./ConnectAccountDialog.svelte";
  import ProviderIcon from "./ProviderIcon.svelte";

  let connecting = $state<ProviderId | null>(null);
  let removing = $state<Account | null>(null);
  let editingIdentity = $state<string | null>(null);
  let error = $state<string | null>(null);

  onMount(() => {
    loadAccounts().catch((e) => (error = errorMessage(e)));
  });

  async function run(action: () => Promise<void>): Promise<void> {
    error = null;
    try {
      await action();
    } catch (e) {
      // Plain words for known kinds (a locked keychain); the same button reruns the action.
      const key = integrationErrorKey(errorKind(e));
      error = key ? t(key) : errorMessage(e);
    }
  }

  const revokeUrl = $derived(
    removing && removing.authKind === "oauth" ? (REVOKE_URLS[removing.provider] ?? null) : null,
  );

  async function openRevokePage(url: string): Promise<void> {
    try {
      await openExternal(url);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function confirmRemove(): Promise<void> {
    const account = removing;
    removing = null;
    if (account) await run(() => disconnectAccount(account.id));
  }
</script>

<p class="intro">{t("integrations.intro")}</p>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#each PROVIDERS as provider (provider)}
  {@const list = accountsOf(accounts.list, provider)}
  <section class="card">
    <header>
      <ProviderIcon {provider} />
      <h4>{t(`integrations.provider.${provider}`)}</h4>
      <button class="btn" onclick={() => (connecting = provider)}>
        {t("integrations.connect")}
      </button>
    </header>
    {#if list.length === 0}
      <p class="empty">{t("integrations.none")}</p>
    {/if}
    {#each list as account (account.id)}
      {@const sameHost = list.filter((a) => a.host === account.host).length > 1}
      <div class="account">
        <AccountAvatar {account} />
        <div class="who">
          <span class="name">
            <span class="label">{account.displayName}</span>
            {#if account.isDefault && sameHost}
              <span class="badge">{t("integrations.default")}</span>
            {/if}
          </span>
          <span class="meta">@{account.username} · {account.host}</span>
          <span class="meta">
            {account.authKind === "oauth"
              ? t("integrations.authKind.oauth", {
                  provider: t(`integrations.provider.${account.provider}`),
                })
              : t("integrations.authKind.token")}
          </span>
          <span class="meta identity" data-testid="account-identity">
            {#if account.commitIdentity}
              {t("identity.account.line", {
                name: account.commitIdentity.name,
                email: account.commitIdentity.email,
              })}
            {:else}
              {t("identity.account.none")}
            {/if}
            <button
              class="link"
              type="button"
              onclick={() => (editingIdentity = editingIdentity === account.id ? null : account.id)}
            >
              {account.commitIdentity ? t("identity.account.edit") : t("identity.account.setup")}
            </button>
          </span>
          {#if account.needsReauth}
            <span class="meta reauth">{t("integrations.reauth.needed")}</span>
          {/if}
        </div>
        {#if account.needsReauth}
          <button class="btn small" onclick={() => (connecting = account.provider)}>
            {t("integrations.reauth.action")}
          </button>
        {/if}
        <label class="toggle">
          <input
            type="checkbox"
            checked={account.useForGit}
            onchange={(e) => void run(() => toggleUseForGit(account.id, e.currentTarget.checked))}
          />
          <span>{t("integrations.useForGit")}</span>
        </label>
        {#if sameHost && !account.isDefault}
          <button class="btn small" onclick={() => void run(() => makeDefault(account.id))}>
            {t("integrations.makeDefault")}
          </button>
        {/if}
        <button class="btn small danger" onclick={() => (removing = account)}>
          {t("integrations.remove")}
        </button>
      </div>
      {#if editingIdentity === account.id}
        <AccountIdentityEditor {account} onclose={() => (editingIdentity = null)} />
      {/if}
    {/each}
  </section>
{/each}

<p class="hint">{t("integrations.hint")}</p>

{#if connecting}
  <ConnectAccountDialog provider={connecting} onclose={() => (connecting = null)} />
{/if}

<ConfirmDialog
  open={removing !== null}
  title={t("integrations.remove.title")}
  message={t("integrations.remove.message", {
    name: removing ? `@${removing.username} (${removing.host})` : "",
  })}
  confirmLabel={t("integrations.remove")}
  danger
  {extra}
  onconfirm={() => void confirmRemove()}
  oncancel={() => (removing = null)}
/>

{#snippet extra()}
  {#if removing && revokeUrl}
    <p class="revoke">
      {t("integrations.remove.oauthNote", {
        provider: t(`integrations.provider.${removing.provider}`),
      })}
      <button class="link" type="button" onclick={() => void openRevokePage(revokeUrl)}>
        {t("integrations.remove.revokeLink")}
      </button>
    </p>
  {/if}
{/snippet}

<style>
  .intro,
  .hint {
    margin: 0 0 10px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .hint {
    margin-top: 12px;
  }
  .error {
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--status-deleted);
  }
  .card {
    margin-bottom: 12px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface-1);
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  h4 {
    flex: 1;
    margin: 0;
    font-size: calc(14px * var(--ui-scale, 1));
  }
  .empty {
    margin: 8px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .account {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0 0;
    margin-top: 8px;
    border-top: 1px solid var(--border);
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-weight: 600;
  }
  .name .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .badge {
    flex-shrink: 0;
    padding: 1px 6px;
    line-height: 1.4;
    border: 1px solid var(--accent);
    border-radius: 8px;
    color: var(--accent);
    font-size: calc(10px * var(--ui-scale, 1));
    font-weight: 600;
    text-transform: uppercase;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
    cursor: pointer;
  }
  .toggle input {
    accent-color: var(--accent);
  }
  .btn {
    flex-shrink: 0;
    padding: 5px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover {
    background: var(--hover);
  }
  .identity {
    overflow: visible;
    white-space: normal;
  }
  .identity .link {
    margin-left: 4px;
  }
  .reauth {
    color: var(--status-deleted);
  }
  .revoke {
    margin: 0 0 12px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .btn.small {
    padding: 3px 8px;
  }
  .btn.danger:hover {
    border-color: var(--status-deleted);
    color: var(--status-deleted);
  }
</style>
