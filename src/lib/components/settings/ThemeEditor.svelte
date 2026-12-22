<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { prefs } from "#lib/stores/prefs.svelte.ts";
  import { setThemeChoice } from "#lib/stores/settings.svelte.ts";
  import { notify } from "#lib/stores/ops.svelte.ts";
  import { updateCustomTheme } from "#lib/themes/theme.svelte.ts";
  import {
    COLOR_FIELDS,
    defaultCustom,
    exportCustomTheme,
    importCustomTheme,
    normalizeHex,
    type ColorField,
    type CustomTheme,
    type ThemeBase,
  } from "#lib/themes/custom.ts";
  import SettingsRow from "./SettingsRow.svelte";

  const custom = $derived(prefs.customTheme);
  let json = $state("");
  let error = $state<string | null>(null);

  /** Editing a color switches to the custom theme so the app shows a live preview. */
  function commit(next: CustomTheme): void {
    if (prefs.theme !== "custom") setThemeChoice("custom");
    updateCustomTheme(next);
  }

  function setField(field: ColorField, value: string): void {
    const hex = normalizeHex(value);
    if (hex) commit({ ...custom, [field]: hex });
  }

  function setLane(index: number, value: string): void {
    const hex = normalizeHex(value);
    if (!hex) return;
    const lanes = [...custom.lanes];
    lanes[index] = hex;
    commit({ ...custom, lanes });
  }

  function setBase(base: ThemeBase): void {
    commit(defaultCustom(base));
  }

  function reset(): void {
    error = null;
    commit(defaultCustom(custom.base));
  }

  function doExport(): void {
    error = null;
    json = exportCustomTheme(custom);
    void navigator.clipboard?.writeText(json).then(
      () => notify(t("menu.copied")),
      () => {},
    );
  }

  function doImport(): void {
    const result = importCustomTheme(json);
    if (!result.ok) {
      error = t(`settings.theme.import.${result.error}`);
      return;
    }
    error = null;
    commit(result.theme);
    notify(t("settings.theme.imported"));
  }
</script>

<p class="note">{t("settings.theme.note")}</p>

<SettingsRow label={t("settings.theme.base")}>
  <select value={custom.base} onchange={(e) => setBase(e.currentTarget.value as ThemeBase)}>
    <option value="dark">{t("theme.dark")}</option>
    <option value="light">{t("theme.light")}</option>
  </select>
</SettingsRow>

{#each COLOR_FIELDS as field (field)}
  <SettingsRow label={t(`settings.theme.color.${field}`)}>
    <input
      class="swatch"
      type="color"
      value={custom[field]}
      aria-label={t(`settings.theme.color.${field}`)}
      oninput={(e) => setField(field, e.currentTarget.value)}
    />
    <code>{custom[field]}</code>
  </SettingsRow>
{/each}

<SettingsRow label={t("settings.theme.lanes")} hint={t("settings.theme.lanes.hint")}>
  <div class="lanes">
    {#each custom.lanes as color, i (i)}
      <input
        class="swatch"
        type="color"
        value={color}
        aria-label={t("settings.theme.lane", { n: i + 1 })}
        title={color}
        oninput={(e) => setLane(i, e.currentTarget.value)}
      />
    {/each}
  </div>
</SettingsRow>

<div class="actions">
  <button class="btn" onclick={reset}>{t("settings.theme.reset")}</button>
  <button class="btn" onclick={doExport}>{t("settings.theme.export")}</button>
  <button class="btn" onclick={doImport} disabled={json.trim() === ""}>
    {t("settings.theme.import")}
  </button>
</div>
<textarea
  bind:value={json}
  rows="8"
  spellcheck="false"
  aria-label={t("settings.theme.json")}
  placeholder={t("settings.theme.json.placeholder")}></textarea>
{#if error}<p class="error" role="alert">{error}</p>{/if}

<style>
  .note {
    margin: 0 0 6px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-faint);
  }
  .swatch {
    width: 36px;
    height: 26px;
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: 5px;
    background: transparent;
    cursor: pointer;
  }
  code {
    min-width: 66px;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
  .lanes {
    display: grid;
    grid-template-columns: repeat(8, auto);
    gap: 4px;
  }
  .lanes .swatch {
    width: 26px;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin: 14px 0 8px;
  }
  .btn {
    padding: 5px 12px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: calc(13px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    background: var(--hover);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  textarea {
    width: 100%;
    padding: 8px;
    border: 1px solid var(--border-strong);
    border-radius: 6px;
    background: var(--surface-1);
    color: var(--text);
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: calc(12px * var(--ui-scale, 1));
    resize: vertical;
  }
  textarea:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .error {
    margin: 6px 0 0;
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--diff-del-fg);
  }
</style>
