<script lang="ts">
  import Avatar from "./Avatar.svelte";

  interface Props {
    name: string;
    /** Seeds the fallback color. */
    seed: string;
    url: string | null;
    size?: number;
  }

  let { name, seed, url, size = 18 }: Props = $props();
  let failed = $state(false);
</script>

{#if url && !failed}
  <img
    src={url}
    alt=""
    width={size}
    height={size}
    referrerpolicy="no-referrer"
    onerror={() => (failed = true)}
  />
{:else}
  <Avatar {name} email={seed} {size} />
{/if}

<style>
  img {
    flex-shrink: 0;
    border-radius: 50%;
    object-fit: cover;
    background: var(--surface-3);
  }
</style>
