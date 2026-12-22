<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { accountEmails, type Account, type AccountEmail } from "#lib/api/integrations.ts";
  import { errorMessage } from "#lib/api/repo.ts";
  import { identityValid } from "#lib/stores/firstrun.ts";
  import { saveAccountIdentity } from "#lib/stores/accounts.svelte.ts";

  let { account, onclose }: { account: Account; onclose: () => void } = $props();

  // The editor starts from the account as it is when opened; later changes do not overwrite typing.
  // svelte-ignore state_referenced_locally
  let name = $state(account.commitIdentity?.name ?? account.displayName);
  // svelte-ignore state_referenced_locally
  let email = $state(account.commitIdentity?.email ?? "");
  let candidates = $state<AccountEmail[]>([]);
  let error = $state<string | null>(null);
  let busy = $state(false);
  const listId = $derived(`identity-emails-${account.id}`);
  const canSave = $derived(identityValid(name, email) && !busy);

  onMount(async () => {
    try {
      candidates = await accountEmails(account.id);
      if (!email && candidates.length > 0) email = candidates[0].email;
    } catch {
      // The suggestions are optional: the address can still be typed.
    }
  });

  function tags(c: AccountEmail): string {
    const parts: string[] = [];
    if (c.primary) parts.push(t("identity.tag.primary"));
    if (c.noreply) parts.push(t("identity.tag.noreply"));
    if (!c.verified) parts.push(t("identity.tag.unverified"));
    return parts.join(", ");
  }

  async function save(): Promise<void> {
    busy = true;
    error = null;
    try {
      await saveAccountIdentity(account.id, { name: name.trim(), email: email.trim() });
      onclose();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<form
  class="editor"
  onsubmit={(e) => {
    e.preventDefault();
    if (canSave) void save();
  }}
>
  <label>
    <span>{t("identity.edit.name")}</span>
    <input type="text" bind:value={name} spellcheck="false" />
  </label>
  <label>
    <span>{t("identity.edit.email")}</span>
    <input
      type="text"
      bind:value={email}
      list={listId}
      placeholder={t("settings.git.identity.emailPh")}
      spellcheck="false"
    />
    <datalist id={listId}>
      {#each candidates as c (c.email)}
        <option value={c.email}>{tags(c)}</option>
      {/each}
    </datalist>
  </label>
  {#if candidates.length > 0}
    <div class="chips" aria-label={t("identity.edit.suggestions")}>
      {#each candidates as c (c.email)}
        <button
          type="button"
          class="chip"
          class:active={email.trim().toLowerCase() === c.email.toLowerCase()}
          onclick={() => (email = c.email)}
        >
          {c.email}
          {#if tags(c)}<span class="tag">{tags(c)}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="actions">
    <button type="button" class="btn" onclick={onclose}>{t("identity.edit.cancel")}</button>
    <button type="submit" class="btn primary" disabled={!canSave}>
      {t("identity.edit.save")}
    </button>
  </div>
</form>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 8px 0 0 42px;
    padding: 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface-2);
    font-size: calc(12px * var(--ui-scale, 1));
  }
  label {
    display: grid;
    grid-template-columns: 90px 1fr;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
  }
  input {
    box-sizing: border-box;
    min-width: 0;
    height: calc(26px * var(--ui-scale, 1));
    padding: 0 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    font: inherit;
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding-left: 98px;
  }
  .chip {
    padding: 2px 8px;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .chip:hover {
    background: var(--hover);
  }
  .chip.active {
    border-color: var(--accent);
    color: var(--accent);
  }
  .tag {
    margin-left: 4px;
    color: var(--text-faint);
  }
  .error {
    margin: 0;
    color: var(--status-deleted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
  .btn {
    padding: 4px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--hover);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .btn.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 600;
  }
</style>
