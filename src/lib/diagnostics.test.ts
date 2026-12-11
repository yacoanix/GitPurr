import { describe, expect, it, vi } from "vitest";
import { createForwarder, describeError } from "./diagnostics";

describe("describeError", () => {
  it("handles errors, strings and plain objects", () => {
    expect(describeError(new Error("boom"))).toContain("boom");
    expect(describeError("text")).toBe("text");
    expect(describeError({ kind: "git" })).toBe('{"kind":"git"}');
    expect(describeError(undefined)).toBe("undefined");
  });

  it("truncates very long messages", () => {
    const text = describeError("x".repeat(5000));
    expect(text.length).toBeLessThan(2100);
    expect(text.endsWith("[truncated]")).toBe(true);
  });
});

describe("createForwarder", () => {
  it("sends a repeated message only a few times", () => {
    const send = vi.fn().mockResolvedValue(undefined);
    const forward = createForwarder(send);
    for (let i = 0; i < 50; i++) forward("error", "loop");
    forward("error", "other");
    expect(send).toHaveBeenCalledTimes(4);
  });

  it("swallows a failing backend", () => {
    const forward = createForwarder(() => Promise.reject(new Error("no backend")));
    expect(() => forward("error", "x")).not.toThrow();
  });
});
