import { createContext, useContext } from "react";

import type { ErrorCode } from "../types";
import { en } from "./en";
import { es } from "./es";

export type Lang = "en" | "es";

export const dictionaries: Record<Lang, Record<string, string>> = { en, es };

/** The active language; provided by the app root. */
export const LangContext = createContext<Lang>("en");

export function detectLang(): Lang {
  try {
    const stored = localStorage.getItem("myshared.lang");
    if (stored === "en" || stored === "es") return stored;
  } catch {
    // localStorage can be unavailable; fall through to the browser language.
  }
  const nav = typeof navigator !== "undefined" ? navigator.language : "en";
  return nav.toLowerCase().startsWith("es") ? "es" : "en";
}

export function translate(
  lang: Lang,
  key: string,
  vars?: Record<string, string | number>,
): string {
  const dict = dictionaries[lang] ?? en;
  const template = dict[key] ?? en[key];
  if (template === undefined) {
    console.warn(`[i18n] missing key: ${key}`);
    return key;
  }
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : match,
  );
}

export function useT() {
  const lang = useContext(LangContext);
  return (key: string, vars?: Record<string, string | number>) => translate(lang, key, vars);
}

/** Maps every core `ErrorCode` to its translation key (`docs/UI.md` §9). */
export function errorKey(code: ErrorCode): string {
  const map: Record<ErrorCode, string> = {
    BadTicket: "error.badTicket",
    UnsupportedVersion: "error.version",
    ConnectFailed: "error.connect",
    BadSecret: "error.badSecret",
    RoomFull: "error.roomFull",
    BadNickname: "error.badNickname",
    Timeout: "error.timeout",
    RateLimited: "error.rateLimited",
    TextTooLong: "error.textTooLong",
    FileEmpty: "error.fileEmpty",
    IsDirectory: "error.isDirectory",
    FileTooLarge: "error.fileTooLarge",
    FileGone: "error.fileGone",
    FileChanged: "error.fileChanged",
    Corrupted: "error.corrupted",
    Disk: "error.disk",
    NotInRoom: "error.notInRoom",
    Protocol: "error.protocol",
    Internal: "error.internal",
  };
  return map[code];
}

export const ERROR_CODES: ErrorCode[] = [
  "BadTicket",
  "UnsupportedVersion",
  "ConnectFailed",
  "BadSecret",
  "RoomFull",
  "BadNickname",
  "Timeout",
  "RateLimited",
  "TextTooLong",
  "FileEmpty",
  "IsDirectory",
  "FileTooLarge",
  "FileGone",
  "FileChanged",
  "Corrupted",
  "Disk",
  "NotInRoom",
  "Protocol",
  "Internal",
];
