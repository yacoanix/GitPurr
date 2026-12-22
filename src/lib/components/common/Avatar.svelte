<script lang="ts">
  import { avatarIndex, initials } from "#lib/components/graph/draw.ts";

  let { name, email, size = 28 }: { name: string; email: string; size?: number } = $props();
</script>

<span
  class="avatar"
  style:width="{size}px"
  style:height="{size}px"
  style:font-size="{Math.round(size * 0.4)}px"
  style:background="var(--avatar-{avatarIndex(email)})"
  aria-hidden="true"
>
  {initials(name)}
</span>

<style>
  .avatar {
    flex-shrink: 0;
    display: inline-grid;
    place-items: center;
    border-radius: 50%;
    color: #ffffff;
    font-weight: 700;
    line-height: 1;
    user-select: none;
  }
</style>
