import { describe, expect, it } from "vitest";
import { installKey, visibleInstalls } from "./installs";

const install = (path: string) => ({ path, version: "0.15.0", mode: "allUsers" as const });

describe("visibleInstalls", () => {
  it("hides dismissed folders regardless of case and separators", () => {
    const found = [install("C:\\Program Files\\GitPurr"), install("D:\\Apps\\GitPurr")];
    expect(visibleInstalls(found, ["c:/program files/gitpurr/"])).toEqual([found[1]]);
  });

  it("keeps everything when nothing was dismissed", () => {
    const found = [install("C:\\Program Files\\GitPurr")];
    expect(visibleInstalls(found, [])).toEqual(found);
  });
});

describe("installKey", () => {
  it("normalizes separators, trailing slash and case", () => {
    expect(installKey("D:/Program Files/GitPurr\\")).toBe("d:\\program files\\gitpurr");
  });
});
