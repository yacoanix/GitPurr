export const UI_FONT_MIN = 12;
export const UI_FONT_MAX = 16;
export const UI_FONT_DEFAULT = 14;

/** Clamps a UI font size to the supported range (whole pixels). */
export function clampUiFontSize(size: number): number {
  if (!Number.isFinite(size)) return UI_FONT_DEFAULT;
  return Math.round(Math.min(UI_FONT_MAX, Math.max(UI_FONT_MIN, size)));
}

export interface DiffFont {
  id: string;
  label: string;
  stack: string;
}

export const DIFF_FONTS: readonly DiffFont[] = [
  {
    id: "default",
    label: "Default",
    stack: '"JetBrains Mono", "Cascadia Code", Consolas, "Ubuntu Mono", monospace',
  },
  {
    id: "cascadia",
    label: "Cascadia Code",
    stack: '"Cascadia Code", "Cascadia Mono", Consolas, monospace',
  },
  { id: "consolas", label: "Consolas", stack: "Consolas, monospace" },
  { id: "jetbrains", label: "JetBrains Mono", stack: '"JetBrains Mono", monospace' },
  { id: "fira", label: "Fira Code", stack: '"Fira Code", monospace' },
  { id: "source", label: "Source Code Pro", stack: '"Source Code Pro", monospace' },
  { id: "dejavu", label: "DejaVu Sans Mono", stack: '"DejaVu Sans Mono", monospace' },
  { id: "ubuntu", label: "Ubuntu Mono", stack: '"Ubuntu Mono", monospace' },
  { id: "menlo", label: "Menlo / Monaco", stack: 'Menlo, Monaco, "Courier New", monospace' },
  { id: "system", label: "System monospace", stack: "ui-monospace, monospace" },
];

export type DiffFontId = string;

export function isDiffFont(id: unknown): id is DiffFontId {
  return typeof id === "string" && DIFF_FONTS.some((f) => f.id === id);
}

/** CSS font stack of a font id (the default stack for unknown ids). */
export function diffFontStack(id: string): string {
  return (DIFF_FONTS.find((f) => f.id === id) ?? DIFF_FONTS[0]).stack;
}
