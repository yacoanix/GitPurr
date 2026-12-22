<script lang="ts">
  import { t } from "#lib/i18n/index.ts";
  import { ROW_HEIGHT_OPTIONS } from "#lib/components/graph/constants.ts";
  import { effectiveRowHeight } from "#lib/components/graph/rowheight.svelte.ts";
  import {
    DATE_FORMATS,
    DIFF_MODES,
    THEME_CHOICES,
    prefs,
    type DateFormat,
    type DiffMode,
    type ThemeChoice,
  } from "#lib/stores/prefs.svelte.ts";
  import {
    openSettings,
    setDateFormat,
    setDensity,
    setDiffFont,
    setDiffIgnoreWhitespace,
    setDiffMode,
    setGraphRowHeight,
    setShowAvatars,
    setShowSha,
    setThemeChoice,
    setUiFontSize,
  } from "#lib/stores/settings.svelte.ts";
  import {
    type Density,
    DENSITIES,
    DIFF_FONTS,
    UI_FONT_MAX,
    UI_FONT_MIN,
    diffFontStack,
  } from "#lib/themes/appearance.ts";
  import SettingsRow from "./SettingsRow.svelte";

  const ROW_KEYS = Object.keys(ROW_HEIGHT_OPTIONS) as (keyof typeof ROW_HEIGHT_OPTIONS)[];
</script>

<SettingsRow label={t("settings.theme")}>
  <select
    value={prefs.theme}
    onchange={(e) => setThemeChoice(e.currentTarget.value as ThemeChoice)}
  >
    {#each THEME_CHOICES as option (option)}
      <option value={option}>{t(`theme.${option}`)}</option>
    {/each}
  </select>
  {#if prefs.theme === "custom"}
    <button class="link" onclick={() => openSettings("theme")}>{t("settings.theme.edit")}</button>
  {/if}
</SettingsRow>

<SettingsRow label={t("settings.density")} hint={t("settings.density.hint")}>
  <select value={prefs.density} onchange={(e) => setDensity(e.currentTarget.value as Density)}>
    {#each DENSITIES as option (option)}
      <option value={option}>{t(`settings.density.${option}`)}</option>
    {/each}
  </select>
</SettingsRow>

<SettingsRow label={t("settings.fontSize")} hint={t("settings.fontSize.hint")}>
  <input
    type="range"
    min={UI_FONT_MIN}
    max={UI_FONT_MAX}
    step="1"
    value={prefs.uiFontSize}
    oninput={(e) => setUiFontSize(Number(e.currentTarget.value))}
  />
  <span class="value">{prefs.uiFontSize}px</span>
</SettingsRow>

<SettingsRow label={t("settings.rowHeight")}>
  <select
    value={prefs.rowHeight}
    onchange={(e) => setGraphRowHeight(Number(e.currentTarget.value))}
  >
    {#each ROW_KEYS as key (key)}
      <option value={ROW_HEIGHT_OPTIONS[key]}>
        {t(`settings.rowHeight.${key}`)} ({effectiveRowHeight(
          ROW_HEIGHT_OPTIONS[key],
          prefs.density,
        )}px)
      </option>
    {/each}
  </select>
</SettingsRow>

<SettingsRow label={t("settings.dateFormat")}>
  <select
    value={prefs.dateFormat}
    onchange={(e) => setDateFormat(e.currentTarget.value as DateFormat)}
  >
    {#each DATE_FORMATS as option (option)}
      <option value={option}>{t(`settings.dateFormat.${option}`)}</option>
    {/each}
  </select>
</SettingsRow>

<SettingsRow label={t("settings.showAvatars")} hint={t("settings.showAvatars.hint")}>
  <input
    type="checkbox"
    checked={prefs.showAvatars}
    onchange={(e) => setShowAvatars(e.currentTarget.checked)}
  />
</SettingsRow>

<SettingsRow label={t("settings.showSha")}>
  <input
    type="checkbox"
    checked={prefs.showSha}
    onchange={(e) => setShowSha(e.currentTarget.checked)}
  />
</SettingsRow>

<SettingsRow label={t("settings.diffFont")}>
  <select value={prefs.diffFont} onchange={(e) => setDiffFont(e.currentTarget.value)}>
    {#each DIFF_FONTS as font (font.id)}
      <option value={font.id}>
        {font.id === "default" ? t("settings.diffFont.default") : font.label}
      </option>
    {/each}
  </select>
</SettingsRow>
<p class="preview" style:font-family={diffFontStack(prefs.diffFont)}>
  const answer = 42; // {t("settings.diffFont.preview")}
</p>

<SettingsRow label={t("settings.diffMode")} hint={t("settings.diffMode.hint")}>
  <select value={prefs.diffMode} onchange={(e) => setDiffMode(e.currentTarget.value as DiffMode)}>
    {#each DIFF_MODES as option (option)}
      <option value={option}>{t(`diff.${option}`)}</option>
    {/each}
  </select>
</SettingsRow>

<SettingsRow
  label={t("settings.diffIgnoreWhitespace")}
  hint={t("settings.diffIgnoreWhitespace.hint")}
>
  <input
    type="checkbox"
    checked={prefs.diffIgnoreWhitespace}
    onchange={(e) => setDiffIgnoreWhitespace(e.currentTarget.checked)}
  />
</SettingsRow>

<style>
  .value {
    min-width: 36px;
    text-align: right;
    color: var(--text-muted);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: calc(12px * var(--ui-scale, 1));
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .preview {
    margin: 10px 0 0;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface-1);
    font-size: calc(12px * var(--ui-scale, 1));
    color: var(--text-muted);
  }
</style>
