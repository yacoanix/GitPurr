<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "#lib/i18n/index.ts";

  interface Props {
    label: string;
    title?: string;
    icon: Snippet;
    /** Counter text next to the label (e.g. `↓3`); hidden when empty. */
    badge?: string;
    badgeTone?: "ahead" | "behind" | "neutral";
    busy?: boolean;
    disabled?: boolean;
    /** Show the dropdown arrow; `onmenu` receives the button box to anchor the menu. */
    onmenu?: (anchor: DOMRect) => void;
    onclick: () => void;
    onhover?: () => void;
  }

  let {
    label,
    title,
    icon,
    badge = "",
    badgeTone = "neutral",
    busy = false,
    disabled = false,
    onmenu,
    onclick,
    onhover,
  }: Props = $props();

  let root = $state<HTMLDivElement>();

  function openMenu(): void {
    if (root) onmenu?.(root.getBoundingClientRect());
  }
</script>

<div class="split" class:has-menu={onmenu !== undefined} bind:this={root}>
  <button class="main" {disabled} {title} onpointerenter={onhover} {onclick}>
    {#if busy}
      <span class="spinner" role="status" aria-label={t("ops.running")}></span>
    {:else}
      <span class="icon" aria-hidden="true">{@render icon()}</span>
    {/if}
    <span class="label">{label}</span>
    {#if badge}
      <span class="badge {badgeTone}">{badge}</span>
    {/if}
  </button>
  {#if onmenu}
    <button
      class="arrow"
      {disabled}
      aria-haspopup="menu"
      aria-label={t("toolbar.moreOptions", { name: label })}
      title={t("toolbar.moreOptions", { name: label })}
      onclick={openMenu}
    >
      <svg viewBox="0 0 10 10" width="9" height="9" aria-hidden="true">
        <path d="M2 3.5 5 7l3-3.5" fill="none" stroke="currentColor" stroke-width="1.5" />
      </svg>
    </button>
  {/if}
</div>

<style>
  .split {
    display: flex;
    height: var(--ctl-h, 30px);
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface-2);
    transition:
      background 0.15s ease,
      border-color 0.15s ease;
  }
  .split:hover {
    border-color: var(--border-strong);
  }
  button {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 100%;
    border: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: var(--surface-3);
  }
  button:disabled {
    color: var(--text-faint);
    cursor: not-allowed;
    opacity: 0.7;
  }
  .main {
    padding: 0 calc(var(--ctl-h, 30px) * 0.4);
    border-radius: 5px 0 0 5px;
  }
  .split:not(.has-menu) .main {
    border-radius: 5px;
  }
  .arrow {
    width: calc(var(--ctl-h, 30px) * 0.7);
    justify-content: center;
    padding: 0;
    border-left: 1px solid var(--border);
    border-radius: 0 5px 5px 0;
    color: var(--text-muted);
  }
  .icon {
    display: inline-flex;
    width: 15px;
    height: 15px;
  }
  .icon :global(svg) {
    width: 15px;
    height: 15px;
  }
  .badge {
    padding: 0 5px;
    border-radius: 8px;
    background: var(--surface-3);
    font-size: calc(10px * var(--ui-scale, 1));
    font-weight: 600;
    line-height: 16px;
  }
  .badge.ahead {
    color: var(--lane-4);
  }
  .badge.behind {
    color: var(--lane-3);
  }
  .spinner {
    width: 14px;
    height: 14px;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
