import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createValidator, VALIDATION_DELAY_MS, type ValidationState } from "./validation";

describe("createValidator", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  function setup(validate: (v: string) => Promise<string | null>) {
    const states: ValidationState[] = [];
    const validator = createValidator(validate, (s) => states.push(s));
    return { states, validator };
  }

  it("debounces: only the last value is validated", async () => {
    const validate = vi.fn(async () => null);
    const { states, validator } = setup(validate);
    validator.input("a");
    validator.input("ab");
    validator.input("abc");
    expect(validate).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(VALIDATION_DELAY_MS);
    expect(validate).toHaveBeenCalledTimes(1);
    expect(validate).toHaveBeenCalledWith("abc");
    expect(states.at(-1)).toEqual({ status: "valid", message: null });
    expect(states[0].status).toBe("checking");
  });

  it("reports the reason when invalid", async () => {
    const { states, validator } = setup(async () => "taken");
    validator.input("main");
    await vi.advanceTimersByTimeAsync(VALIDATION_DELAY_MS);
    expect(states.at(-1)).toEqual({ status: "invalid", message: "taken" });
  });

  it("treats empty input as silently invalid without calling the validator", () => {
    const validate = vi.fn(async () => null);
    const { states, validator } = setup(validate);
    validator.input("   ");
    expect(states).toEqual([{ status: "invalid", message: null }]);
    expect(validate).not.toHaveBeenCalled();
  });

  it("drops results of superseded checks", async () => {
    let release: (v: string | null) => void = () => {};
    const slow = new Promise<string | null>((r) => (release = r));
    const validate = vi.fn().mockReturnValueOnce(slow).mockResolvedValueOnce("second");
    const { states, validator } = setup(validate);
    validator.input("one");
    await vi.advanceTimersByTimeAsync(VALIDATION_DELAY_MS);
    validator.input("two");
    release(null); // the stale check answers "valid" after "two" was typed
    await vi.advanceTimersByTimeAsync(VALIDATION_DELAY_MS);
    expect(states.at(-1)).toEqual({ status: "invalid", message: "second" });
    expect(states.filter((s) => s.status === "valid")).toHaveLength(0);
  });

  it("cancel prevents pending validation", async () => {
    const validate = vi.fn(async () => null);
    const { validator } = setup(validate);
    validator.input("abc");
    validator.cancel();
    await vi.advanceTimersByTimeAsync(VALIDATION_DELAY_MS * 2);
    expect(validate).not.toHaveBeenCalled();
  });

  it("turns a failing validator into an invalid state", async () => {
    const { states, validator } = setup(async () => {
      throw new Error("boom");
    });
    validator.input("x");
    await vi.advanceTimersByTimeAsync(VALIDATION_DELAY_MS);
    expect(states.at(-1)).toEqual({ status: "invalid", message: "boom" });
  });
});
