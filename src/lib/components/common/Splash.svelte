<script lang="ts">
  import { t } from "$lib/i18n";
  import logo from "$lib/assets/logo.svg";

  interface Props {
    /** True once the app is ready: the splash fades out. */
    leaving?: boolean;
  }
  let { leaving = false }: Props = $props();
</script>

<!-- Mirrors the static splash of app.html so the handoff between the two is seamless. -->
<div class="splash" class:leaving role="status" aria-label={t("splash.loading")}>
  <img src={logo} alt="" />
  <div class="ring"></div>
  <p>{t("splash.loading")}</p>
</div>

<style>
  .splash {
    position: fixed;
    inset: 0;
    z-index: 9999;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 20px;
    background: var(--bg);
    color: var(--text-muted);
    font-size: 14px;
    transition: opacity 0.2s ease;
  }
  .splash.leaving {
    opacity: 0;
    pointer-events: none;
  }
  img {
    width: 112px;
    height: 112px;
    animation: breathe 2.2s ease-in-out infinite;
  }
  .ring {
    width: 22px;
    height: 22px;
    box-sizing: border-box;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  p {
    margin: 0;
  }
  @keyframes breathe {
    50% {
      transform: scale(1.06);
      opacity: 0.85;
    }
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    img {
      animation: none;
    }
    .ring {
      animation-duration: 2.4s;
    }
  }
</style>
