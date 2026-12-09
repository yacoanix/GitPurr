<script lang="ts">
  import { t } from "$lib/i18n";

  interface Props {
    message: string | null;
    ondismiss: () => void;
    timeout?: number;
    /** `info` is a success notice, `error` (default) a failure. */
    tone?: "error" | "info";
  }
  let { message, ondismiss, timeout = 7000, tone = "error" }: Props = $props();

  $effect(() => {
    if (!message) return;
    const id = setTimeout(ondismiss, timeout);
    return () => clearTimeout(id);
  });
</script>

{#if message}
  <div class="toast" class:info={tone === "info"} role={tone === "info" ? "status" : "alert"}>
    <span class="dot" aria-hidden="true"></span>
    <span class="text">{message}</span>
    <button
      class="close"
      onclick={ondismiss}
      aria-label={t("error.dismiss")}
      title={t("error.dismiss")}
    >
      ×
    </button>
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    right: 16px;
    bottom: 40px;
    z-index: 100;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    max-width: 420px;
    padding: 10px 10px 10px 14px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    border-left: 3px solid var(--lane-2);
    border-radius: 8px;
    box-shadow: var(--shadow);
    font-size: calc(13px * var(--ui-scale, 1));
    animation: slide-in 0.18s ease-out;
  }
  .toast.info {
    border-left-color: var(--lane-4);
  }
  .toast.info .dot {
    background: var(--lane-4);
  }
  .dot {
    flex-shrink: 0;
    width: 8px;
    height: 8px;
    margin-top: 5px;
    border-radius: 50%;
    background: var(--lane-2);
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .close {
    flex-shrink: 0;
    width: 22px;
    height: 22px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: var(--text-muted);
    font-size: calc(16px * var(--ui-scale, 1));
    line-height: 1;
    cursor: pointer;
    transition: background 0.15s ease;
  }
  .close:hover {
    background: var(--hover);
    color: var(--text);
  }
  @keyframes slide-in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
