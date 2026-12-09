export type ValidationStatus = "idle" | "checking" | "valid" | "invalid";

export interface ValidationState {
  status: ValidationStatus;
  /** Reason shown under the field when invalid; `null` for a silent failure (empty value). */
  message: string | null;
}

export const VALIDATION_DELAY_MS = 250;

export const IDLE_VALIDATION: ValidationState = { status: "idle", message: null };

/** Returns `null` when `value` is acceptable, otherwise the reason it is not. */
export type ValueValidator = (value: string) => Promise<string | null>;

export interface DebouncedValidator {
  /** Validates `value` after the debounce delay; stale results are dropped. */
  input(value: string): void;
  cancel(): void;
}

/**
 * Debounced async validation. Empty values are invalid right away (no call);
 * every newer input supersedes older pending or in-flight checks.
 */
export function createValidator(
  validate: ValueValidator,
  onchange: (state: ValidationState) => void,
  delay = VALIDATION_DELAY_MS,
): DebouncedValidator {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;
  return {
    input(value) {
      clearTimeout(timer);
      const id = ++seq;
      if (value.trim() === "") {
        onchange({ status: "invalid", message: null });
        return;
      }
      onchange({ status: "checking", message: null });
      timer = setTimeout(() => {
        validate(value)
          .then((message) => {
            if (id !== seq) return;
            onchange(
              message === null
                ? { status: "valid", message: null }
                : { status: "invalid", message },
            );
          })
          .catch((e: unknown) => {
            if (id !== seq) return;
            onchange({ status: "invalid", message: e instanceof Error ? e.message : String(e) });
          });
      }, delay);
    },
    cancel() {
      clearTimeout(timer);
      seq++;
    },
  };
}
