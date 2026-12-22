<script lang="ts">
  import type { Account } from "#lib/api/integrations.ts";
  import Avatar from "#lib/components/common/Avatar.svelte";

  let { account, size = 32 }: { account: Account; size?: number } = $props();
  let failed = $state(false);
</script>

{#if account.avatarUrl && !failed}
  <img
    src={account.avatarUrl}
    alt=""
    width={size}
    height={size}
    referrerpolicy="no-referrer"
    onerror={() => (failed = true)}
  />
{:else}
  <Avatar name={account.displayName} email={account.username} {size} />
{/if}

<style>
  img {
    flex-shrink: 0;
    border-radius: 50%;
    object-fit: cover;
    background: var(--surface-3);
  }
</style>
