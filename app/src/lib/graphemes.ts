// Minimal typing for `Intl.Segmenter` (ES2022) without bumping the TS lib.
// Used by `emoji.ts` and `avatar.ts` for grapheme clusters.

export interface SegmentData {
  segment: string;
}

interface SegmenterLike {
  segment(input: string): Iterable<SegmentData>;
}

type SegmenterCtor = new (
  locales?: string | string[],
  options?: { granularity?: "grapheme" | "word" | "sentence" },
) => SegmenterLike;

const ctor = (Intl as unknown as { Segmenter?: SegmenterCtor }).Segmenter;

export function graphemes(text: string): string[] {
  if (ctor) {
    const segmenter = new ctor(undefined, { granularity: "grapheme" });
    return Array.from(segmenter.segment(text), (s) => s.segment);
  }
  return Array.from(text);
}
