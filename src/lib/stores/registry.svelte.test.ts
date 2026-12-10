import { describe, expect, it } from "vitest";
import { getOrCreate } from "./registry.svelte";

describe("getOrCreate", () => {
  it("creates each entry once", () => {
    const map = new Map<string, object>();
    let made = 0;
    const make = () => ({ id: ++made });
    const a = getOrCreate(map, "a", make);
    expect(getOrCreate(map, "a", make)).toBe(a);
    expect(getOrCreate(map, "b", make)).not.toBe(a);
    expect(made).toBe(2);
  });
});
