// Formatting helpers (`docs/UI.md` §10).

const KIB = 1024;
const MIB = KIB * 1024;
const GIB = MIB * 1024;
const TIB = GIB * 1024;

export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "0 B";
  if (n < KIB) return `${Math.round(n)} B`;
  if (n < MIB) return `${(n / KIB).toFixed(1)} KB`;
  if (n < GIB) return `${(n / MIB).toFixed(1)} MB`;
  if (n < TIB) return `${(n / GIB).toFixed(1)} GB`;
  return `${(n / TIB).toFixed(1)} TB`;
}

export function formatSpeed(bytesPerSecond: number): string {
  return `${formatBytes(bytesPerSecond)}/s`;
}

/** `m:ss` under one hour, `h:mm:ss` above, `--:--` when unknown. */
export function formatEta(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return "--:--";
  if (!Number.isFinite(seconds) || seconds < 0) return "--:--";
  const total = Math.round(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const ss = String(secs).padStart(2, "0");
  if (hours > 0) {
    const mm = String(minutes).padStart(2, "0");
    return `${hours}:${mm}:${ss}`;
  }
  return `${minutes}:${ss}`;
}

export function formatTime(ts: number, lang: string): string {
  try {
    return new Date(ts).toLocaleTimeString(lang, {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    const d = new Date(ts);
    return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  }
}

/** Middle ellipsis that keeps the extension: `playa-en-…-2026.jpg`. */
export function formatName(name: string, max = 32): string {
  if (name.length <= max) return name;
  const dot = name.lastIndexOf(".");
  const hasExt = dot > 0 && name.length - dot <= 8;
  const ext = hasExt ? name.slice(dot) : "";
  const stem = hasExt ? name.slice(0, dot) : name;
  const budget = max - ext.length - 1; // 1 char for the ellipsis
  if (budget <= 2) return `${name.slice(0, Math.max(0, max - 1))}…`;
  const left = Math.ceil(budget / 2);
  const right = budget - left;
  const head = stem.slice(0, left);
  const tail = right > 0 ? stem.slice(stem.length - right) : "";
  return `${head}…${tail}${ext}`;
}
