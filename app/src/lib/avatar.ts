// Avatar colours and initials (`docs/UI.md` §2).

export const AVATAR_COLORS = [
  "#7c5cff",
  "#22d3ee",
  "#f97316",
  "#10b981",
  "#ec4899",
  "#eab308",
  "#3b82f6",
  "#ef4444",
] as const;

export function avatarColor(memberId: number): string {
  const index = ((memberId % AVATAR_COLORS.length) + AVATAR_COLORS.length) % AVATAR_COLORS.length;
  return AVATAR_COLORS[index];
}

import { graphemes } from "./graphemes";

export function initial(nickname: string): string {
  const trimmed = nickname.trim();
  if (!trimmed) return "?";
  const first = graphemes(trimmed)[0];
  return (first ?? "?").toUpperCase();
}
