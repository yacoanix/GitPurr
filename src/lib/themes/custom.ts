/** The user-editable "Custom" theme: a few base colors on top of the dark or light theme. */
export type ThemeBase = "dark" | "light";

export const LANE_COUNT = 8;

export interface CustomTheme {
  base: ThemeBase;
  accent: string;
  accent2: string;
  background: string;
  surface: string;
  text: string;
  /** Exactly `LANE_COUNT` colors. */
  lanes: string[];
}

/** Editable single-color fields (the lanes are edited separately). */
export type ColorField = "accent" | "accent2" | "background" | "surface" | "text";
export const COLOR_FIELDS: readonly ColorField[] = [
  "accent",
  "accent2",
  "background",
  "surface",
  "text",
];

const DEFAULTS: Record<ThemeBase, CustomTheme> = {
  dark: {
    base: "dark",
    accent: "#00d8ff",
    accent2: "#c47dff",
    background: "#121024",
    surface: "#181631",
    text: "#f4f3fb",
    lanes: ["#00d8ff", "#c47dff", "#ff5d9e", "#ffb454", "#3ddc97", "#ff7a45", "#5b8cff", "#2fe0c0"],
  },
  light: {
    base: "light",
    accent: "#0099cc",
    accent2: "#9b51e0",
    background: "#f5f4fb",
    surface: "#ffffff",
    text: "#121024",
    lanes: ["#0099cc", "#9b51e0", "#e0307a", "#d98200", "#12a366", "#e8561a", "#3b63e0", "#0fa89a"],
  },
};

/** A fresh copy of the default colors of a base theme. */
export function defaultCustom(base: ThemeBase): CustomTheme {
  const d = DEFAULTS[base];
  return { ...d, lanes: [...d.lanes] };
}

/** `#rgb` / `#rrggbb` (any case) to lowercase `#rrggbb`; `null` when invalid. */
export function normalizeHex(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(value.trim());
  if (!m) return null;
  const hex = m[1].toLowerCase();
  const full = hex.length === 3 ? [...hex].map((c) => c + c).join("") : hex;
  return `#${full}`;
}

function toBase(value: unknown): ThemeBase | null {
  return value === "dark" || value === "light" ? value : null;
}

/** Builds a theme from untrusted data, repairing invalid colors with the base defaults. */
export function sanitizeCustom(input: unknown): CustomTheme {
  const s = input && typeof input === "object" ? (input as Record<string, unknown>) : {};
  const theme = defaultCustom(toBase(s.base) ?? "dark");
  for (const field of COLOR_FIELDS) theme[field] = normalizeHex(s[field]) ?? theme[field];
  if (Array.isArray(s.lanes)) {
    theme.lanes = theme.lanes.map(
      (fallback, i) => normalizeHex((s.lanes as unknown[])[i]) ?? fallback,
    );
  }
  return theme;
}

export type ImportError = "json" | "shape" | "color";
export type ImportResult = { ok: true; theme: CustomTheme } | { ok: false; error: ImportError };

/** Strictly validates pasted JSON; missing colors fall back to the base defaults. */
export function importCustomTheme(text: string): ImportResult {
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    return { ok: false, error: "json" };
  }
  if (!data || typeof data !== "object" || Array.isArray(data)) {
    return { ok: false, error: "shape" };
  }
  const s = data as Record<string, unknown>;
  const base = toBase(s.base);
  if (!base) return { ok: false, error: "shape" };
  const theme = defaultCustom(base);
  for (const field of COLOR_FIELDS) {
    if (s[field] === undefined) continue;
    const hex = normalizeHex(s[field]);
    if (!hex) return { ok: false, error: "color" };
    theme[field] = hex;
  }
  if (s.lanes !== undefined) {
    if (!Array.isArray(s.lanes) || s.lanes.length !== LANE_COUNT) {
      return { ok: false, error: "shape" };
    }
    const lanes = s.lanes.map(normalizeHex);
    if (lanes.some((l) => l === null)) return { ok: false, error: "color" };
    theme.lanes = lanes as string[];
  }
  return { ok: true, theme };
}

export function exportCustomTheme(theme: CustomTheme): string {
  return JSON.stringify({ format: "gitpurr-theme", ...theme }, null, 2);
}

function channel(hex: string, from: number): number {
  const v = parseInt(hex.slice(from, from + 2), 16) / 255;
  return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
}

/** Readable foreground (near-black or white) for text drawn on `hex`. */
export function contrastColor(hex: string): string {
  const h = normalizeHex(hex) ?? "#000000";
  const luminance = 0.2126 * channel(h, 1) + 0.7152 * channel(h, 3) + 0.0722 * channel(h, 5);
  return luminance > 0.4 ? "#121024" : "#ffffff";
}

const mix = (a: string, pct: number, b: string) => `color-mix(in srgb, ${a} ${pct}%, ${b})`;

/**
 * CSS variables to set on `<html>` for a custom theme. Only the groups the user changed
 * from the base defaults are emitted; related shades are derived from them.
 */
export function customVars(theme: CustomTheme): Record<string, string> {
  const d = DEFAULTS[theme.base];
  const vars: Record<string, string> = {};
  if (theme.accent !== d.accent) {
    vars["--accent"] = theme.accent;
    vars["--accent-hover"] = mix(theme.accent, 80, "white");
    vars["--accent-contrast"] = contrastColor(theme.accent);
  }
  if (theme.accent2 !== d.accent2) {
    vars["--accent-2"] = theme.accent2;
    vars["--accent-2-hover"] = mix(theme.accent2, 80, "white");
  }
  if (theme.background !== d.background) vars["--bg"] = theme.background;
  if (theme.surface !== d.surface) {
    vars["--surface-1"] = theme.surface;
    vars["--surface-2"] = mix(theme.surface, 92, theme.text);
    vars["--surface-3"] = mix(theme.surface, 85, theme.text);
    vars["--border"] = mix(theme.surface, 82, theme.text);
    vars["--border-strong"] = mix(theme.surface, 68, theme.text);
  }
  if (theme.text !== d.text) {
    vars["--text"] = theme.text;
    vars["--text-muted"] = mix(theme.text, 68, theme.background);
    vars["--text-faint"] = mix(theme.text, 55, theme.background);
    vars["--hover"] = mix(theme.text, 8, "transparent");
  }
  theme.lanes.forEach((color, i) => {
    if (color !== d.lanes[i]) vars[`--lane-${i}`] = color;
  });
  return vars;
}
