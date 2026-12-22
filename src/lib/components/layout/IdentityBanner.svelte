<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "#lib/i18n/index.ts";
  import { formatIdentity } from "#lib/stores/identity.ts";
  import { getRepoIdentity } from "#lib/stores/identity.svelte.ts";

  let { path }: { path: string } = $props();

  const identity = $derived(getRepoIdentity(path));
  const status = $derived(identity.status);

  onMount(() => {
    void identity.refresh();
    const onFocus = () => void identity.refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });
</script>

{#if identity.ambiguous && status}
  <div class="banner" role="status" data-testid="identity-ambiguous">
    <span class="icon" aria-hidden="true">?</span>
    <div class="text">
      <strong>{t("identity.ambiguous.title")}</strong>
      <span class="sub">{identity.error ?? t("identity.ambiguous.hint")}</span>
    </div>
    <div class="buttons">
      {#each status.candidates as c (c.accountId)}
        <button
          class="btn primary"
          disabled={identity.busy}
          title={c.label}
          onclick={() => void identity.chooseAccount(c.accountId)}
        >
          @{c.username}
        </button>
      {/each}
      <button class="btn" disabled={identity.busy} onclick={() => identity.ignore()}>
        {t("identity.banner.ignore")}
      </button>
    </div>
  </div>
{:else if identity.mismatch && status?.expected}
  <div class="banner" role="status" data-testid="identity-banner">
    <span class="icon" aria-hidden="true">@</span>
    <div class="text">
      <strong>
        {t("identity.banner.title", {
          account: status.accountLabel ?? "",
          email: status.effective.email ?? t("identity.banner.noEmail"),
        })}
      </strong>
      <span class="sub">
        {identity.error ??
          t("identity.banner.hint", {
            identity: formatIdentity(status.expected.name, status.expected.email),
          })}
      </span>
    </div>
    <div class="buttons">
      <button class="btn primary" disabled={identity.busy} onclick={() => void identity.apply()}>
        {t("identity.banner.use", { email: status.expected.email })}
      </button>
      <button class="btn" disabled={identity.busy} onclick={() => identity.ignore()}>
        {t("identity.banner.ignore")}
      </button>
    </div>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 14px;
    border-bottom: 1px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, var(--surface-1));
  }
  .icon {
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-contrast);
    font-weight: 700;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: calc(13px * var(--ui-scale, 1));
  }
  .text strong {
    overflow-wrap: anywhere;
  }
  .sub {
    overflow-wrap: anywhere;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }
  .btn {
    padding: 4px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: calc(12.5px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--surface-3);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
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
</style>
