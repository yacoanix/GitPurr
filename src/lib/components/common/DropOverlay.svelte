<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { t } from "#lib/i18n/index.ts";
  import { openRepo } from "#lib/stores/repos.svelte.ts";

  let dragging = $state(false);

  onMount(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent(async (event) => {
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          dragging = true;
        } else if (payload.type === "leave") {
          dragging = false;
        } else if (payload.type === "drop") {
          dragging = false;
          for (const path of payload.paths) await openRepo(path);
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // Not running inside Tauri (e.g. plain browser): drag & drop is unavailable.
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });
</script>

{#if dragging}
  <div class="overlay" aria-hidden="true">
    <div class="box">{t("welcome.drop")}</div>
  </div>
{/if}

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 90;
    display: flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in srgb, var(--bg) 80%, transparent);
    pointer-events: none;
  }
  .box {
    padding: 48px 64px;
    border: 2px dashed var(--accent);
    border-radius: 16px;
    background: var(--surface-1);
    color: var(--accent);
    font-size: calc(18px * var(--ui-scale, 1));
    font-weight: 600;
    box-shadow: var(--shadow);
  }
</style>
