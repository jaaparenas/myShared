import { describe, expect, it } from "vitest";

import { CATEGORIES, EMOJI, EMOJI_LANGS, searchEmoji } from "./emoji";

describe("emoji data", () => {
  it("has at least 300 entries", () => {
    expect(EMOJI.length).toBeGreaterThanOrEqual(300);
  });

  it("has at least 30 per category", () => {
    for (const category of CATEGORIES) {
      const count = EMOJI.filter((entry) => entry.c === category).length;
      expect(count, `category ${category}`).toBeGreaterThanOrEqual(30);
    }
  });

  it("has no duplicate emoji", () => {
    const seen = new Set<string>();
    for (const entry of EMOJI) {
      expect(seen.has(entry.e), `duplicate ${entry.e}`).toBe(false);
      seen.add(entry.e);
    }
  });

  it("gives every entry at least one English and one Spanish keyword", () => {
    for (const entry of EMOJI_LANGS) {
      expect(entry.en.filter(Boolean).length, `en ${entry.e}`).toBeGreaterThanOrEqual(1);
      expect(entry.es.filter(Boolean).length, `es ${entry.e}`).toBeGreaterThanOrEqual(1);
    }
  });

  it("keeps the merged keyword list in sync", () => {
    expect(EMOJI).toHaveLength(EMOJI_LANGS.length);
    for (let i = 0; i < EMOJI.length; i += 1) {
      expect(EMOJI[i].e).toBe(EMOJI_LANGS[i].e);
      expect(EMOJI[i].k).toEqual([...EMOJI_LANGS[i].en, ...EMOJI_LANGS[i].es]);
    }
  });

  it("searches without accents or case", () => {
    const es = searchEmoji("CORAZON", "es").map((entry) => entry.e);
    expect(es).toContain("❤️");
    const en = searchEmoji("laugh", "en").map((entry) => entry.e);
    expect(en.length).toBeGreaterThan(0);
    expect(searchEmoji("", "en")).toHaveLength(EMOJI.length);
  });
});
