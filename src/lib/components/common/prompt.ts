import type { ValueValidator } from "./validation";

/** Describes a small input dialog (see `PromptDialog.svelte`). */
export interface PromptConfig {
  title: string;
  /** Label of the main field. */
  label: string;
  confirmLabel: string;
  initial?: string;
  placeholder?: string;
  /** Explanatory text under the title. */
  hint?: string;
  /** Debounced validation of the main value. */
  validate?: ValueValidator;
  /** Pick one of these values from a list instead of typing. */
  options?: string[];
  /** Optional multi-line second field (e.g. the message of an annotated tag). */
  secondaryLabel?: string;
  /** Initial text of the second field. */
  secondaryInitial?: string;
  /** Render the second field as a single-line input instead of a textarea. */
  secondarySingleLine?: boolean;
  /** The second field must not be empty. */
  secondaryRequired?: boolean;
  /** The main value may be left empty (e.g. an optional message). */
  allowEmpty?: boolean;
  /** Checkboxes shown under the fields. */
  toggles?: PromptToggle[];
}

/** One checkbox of a prompt dialog. */
export interface PromptToggle {
  id: string;
  label: string;
  initial?: boolean;
  /** Checking this toggle unchecks these ones (they are mutually exclusive). */
  excludes?: string[];
}

export interface PromptResult {
  value: string;
  secondary: string;
  /** State of every toggle by id (only set when the dialog had toggles). */
  toggles?: Record<string, boolean>;
}

/** Toggle states after `id` was switched to `checked`, honoring `excludes` in both directions. */
export function setToggle(
  toggles: readonly PromptToggle[],
  state: Record<string, boolean>,
  id: string,
  checked: boolean,
): Record<string, boolean> {
  const next = { ...state, [id]: checked };
  if (!checked) return next;
  for (const other of toggles) {
    const conflict =
      toggles.find((x) => x.id === id)?.excludes?.includes(other.id) ||
      other.excludes?.includes(id);
    if (conflict) next[other.id] = false;
  }
  return next;
}
