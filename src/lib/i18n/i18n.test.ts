import { describe, expect, it } from "vitest";
import en from "./en.json";
import es from "./es.json";
import { detectLocale, translate } from "./core";
import { setLocale, t } from "./index";

describe("i18n", () => {
  it("keeps en.json and es.json keys identical", () => {
    expect(Object.keys(es).sort()).toEqual(Object.keys(en).sort());
  });

  it("detects locale from the browser language", () => {
    expect(detectLocale("es-ES")).toBe("es");
    expect(detectLocale("es")).toBe("es");
    expect(detectLocale("en-US")).toBe("en");
    expect(detectLocale("fr")).toBe("en");
    expect(detectLocale(undefined)).toBe("en");
  });

  it("falls back to the key when a translation is missing", () => {
    expect(translate("es", "does.not.exist")).toBe("does.not.exist");
  });

  it("interpolates params", () => {
    expect(translate("en", "status.version", { version: "1.2.3" })).toBe("Version 1.2.3");
  });

  it("t() follows setLocale", () => {
    setLocale("es");
    expect(t("main.empty.title")).toBe(es["main.empty.title"]);
    setLocale("en");
    expect(t("main.empty.title")).toBe(en["main.empty.title"]);
  });
});
