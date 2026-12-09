<script lang="ts">
  import type { ProviderId } from "$lib/api/integrations";

  let { provider, size = 28 }: { provider: ProviderId; size?: number } = $props();

  /** Simple monochrome marks: a rounded badge with a letter per provider. */
  const MARKS: Record<ProviderId, string> = { github: "G", gitlab: "L", bitbucket: "B" };
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 28 28"
  role="img"
  aria-hidden="true"
  focusable="false"
>
  <rect
    x="1"
    y="1"
    width="26"
    height="26"
    rx="7"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
  />
  <text
    x="14"
    y="19.5"
    text-anchor="middle"
    font-size="15"
    font-weight="700"
    font-family="system-ui, sans-serif"
    fill="currentColor"
  >
    {MARKS[provider]}
  </text>
</svg>

<style>
  .icon {
    flex-shrink: 0;
    color: var(--accent);
  }
</style>
