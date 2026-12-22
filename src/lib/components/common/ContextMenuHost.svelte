<script lang="ts">
  import ContextMenu from "./ContextMenu.svelte";
  import { closeMenu, menuState } from "#lib/stores/menu.svelte.ts";
</script>

{#if menuState.current}
  {@const menu = menuState.current}
  <ContextMenu
    items={menu.items}
    x={menu.x}
    y={menu.y}
    onselect={menu.onselect}
    onclose={closeMenu}
  />
{/if}
