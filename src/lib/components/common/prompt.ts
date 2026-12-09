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
}

export interface PromptResult {
  value: string;
  secondary: string;
}
