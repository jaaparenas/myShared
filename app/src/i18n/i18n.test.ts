import { describe, expect, it } from "vitest";

import { ERROR_CODES, dictionaries, errorKey, translate } from "./index";

describe("i18n dictionaries", () => {
  it("en and es have identical key sets", () => {
    const enKeys = Object.keys(dictionaries.en).sort();
    const esKeys = Object.keys(dictionaries.es).sort();
    expect(esKeys).toEqual(enKeys);
  });

  it("every ErrorCode has an error.* key in both languages", () => {
    for (const code of ERROR_CODES) {
      const key = errorKey(code);
      expect(key.startsWith("error.")).toBe(true);
      expect(dictionaries.en[key], `en ${key}`).toBeTruthy();
      expect(dictionaries.es[key], `es ${key}`).toBeTruthy();
    }
  });
});

describe("translate", () => {
  it("replaces placeholders", () => {
    expect(translate("en", "chat.title", { host: "Ana" })).toBe("Ana's room");
    expect(translate("es", "chat.title", { host: "Ana" })).toBe("Sala de Ana");
  });

  it("keeps unknown placeholders", () => {
    expect(translate("en", "chat.title", {})).toBe("{host}'s room");
  });

  it("returns the key for missing translations", () => {
    expect(translate("en", "does.not.exist")).toBe("does.not.exist");
  });
});
