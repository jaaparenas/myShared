import { describe, expect, it } from "vitest";

import { isOnlyEmoji } from "./emoji";

describe("isOnlyEmoji", () => {
  it("counts single and repeated emoji", () => {
    expect(isOnlyEmoji("😂")).toBe(1);
    expect(isOnlyEmoji("😂😂😂")).toBe(3);
  });

  it("treats a skin tone as part of one emoji", () => {
    expect(isOnlyEmoji("👍🏽")).toBe(1);
  });

  it("treats a ZWJ family as one emoji", () => {
    expect(isOnlyEmoji("👨‍👩‍👧")).toBe(1);
  });

  it("rejects text and numbers", () => {
    expect(isOnlyEmoji("hola 😂")).toBe(0);
    expect(isOnlyEmoji("")).toBe(0);
    expect(isOnlyEmoji("1")).toBe(0);
  });

  it("ignores surrounding whitespace", () => {
    expect(isOnlyEmoji("  😂  ")).toBe(1);
  });
});
