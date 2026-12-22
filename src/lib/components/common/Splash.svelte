<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import logo from "#lib/assets/logo.svg";

  interface Props {
    /** True once the app is ready: the splash fades out. */
    leaving?: boolean;
  }
  let { leaving = false }: Props = $props();
</script>

<!-- Mirrors the static splash of app.html so the handoff between the two is seamless. -->
<div class="splash" class:leaving role="status" aria-label={t("splash.loading")}>
  <img src={logo} alt="" />
  <p class="name">{t("app.name")}</p>
  <div class="bar"></div>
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
    gap: 14px;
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
    width: 128px;
    height: 128px;
    margin-bottom: 4px;
    filter: drop-shadow(0 0 28px color-mix(in srgb, var(--accent) 30%, transparent));
    animation: breathe 2.2s ease-in-out infinite;
  }
  .name {
    font-size: 20px;
    font-weight: 500;
    letter-spacing: 0.01em;
    color: var(--text);
  }
  .bar {
    position: relative;
    width: 140px;
    height: 3px;
    margin-top: 8px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--border-strong);
  }
  .bar::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: 40%;
    border-radius: 3px;
    background: linear-gradient(90deg, transparent, var(--accent), transparent);
    animation: slide 1.4s ease-in-out infinite;
  }
  p {
    margin: 0;
  }
  @keyframes breathe {
    50% {
      transform: scale(1.05);
      opacity: 0.88;
    }
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(350%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    img {
      animation: none;
    }
    .bar::after {
      animation-duration: 4s;
    }
  }
</style>
