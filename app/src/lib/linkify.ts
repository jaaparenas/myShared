// URL detection for message text (`docs/UI.md` §10).

export type Part = { t: "text"; v: string } | { t: "link"; v: string };

const URL_RE = /https?:\/\/[^\s<>]+/gi;
const TRAILING = ".,;:!?)";

export function linkify(text: string): Part[] {
  const parts: Part[] = [];
  let last = 0;
  for (const match of text.matchAll(URL_RE)) {
    const start = match.index ?? 0;
    let url = match[0];
    while (url.length > 0 && TRAILING.includes(url[url.length - 1])) {
      url = url.slice(0, -1);
    }
    if (url.length === 0) continue;
    if (start > last) parts.push({ t: "text", v: text.slice(last, start) });
    parts.push({ t: "link", v: url });
    last = start + url.length;
  }
  if (last < text.length) parts.push({ t: "text", v: text.slice(last) });
  if (parts.length === 0) parts.push({ t: "text", v: text });
  return parts;
}
