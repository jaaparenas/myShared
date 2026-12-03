// Emoji helpers (`docs/UI.md` §10).

import { graphemes } from "./graphemes";

const PICTOGRAPHIC = /\p{Extended_Pictographic}/u;
const EMOJI_MODIFIER = /\p{Emoji_Modifier}/u;
const KEYCAP = /\u20e3/u;
const REGIONAL = /[\u{1F1E6}-\u{1F1FF}]/u;

function isEmojiGrapheme(g: string): boolean {
  if (PICTOGRAPHIC.test(g)) return true;
  if (EMOJI_MODIFIER.test(g)) return true;
  if (KEYCAP.test(g)) return true;
  return REGIONAL.test(g);
}

/**
 * Number of emoji if the trimmed text contains only emoji (and whitespace),
 * otherwise 0.
 */
export function isOnlyEmoji(text: string): number {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  let count = 0;
  for (const g of graphemes(trimmed)) {
    if (/^\s+$/.test(g)) continue;
    if (!isEmojiGrapheme(g)) return 0;
    count += 1;
  }
  return count;
}
