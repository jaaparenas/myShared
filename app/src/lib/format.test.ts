import { describe, expect, it } from "vitest";

import { formatBytes, formatEta, formatName, formatSpeed, formatTime } from "./format";

describe("formatBytes", () => {
  it("handles zero and bytes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1023)).toBe("1023 B");
  });

  it("switches to KB at 1024 with one decimal", () => {
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
  });

  it("handles MB, GB and TB", () => {
    expect(formatBytes(2.4 * 1024 * 1024)).toBe("2.4 MB");
    expect(formatBytes(1.2 * 1024 ** 3)).toBe("1.2 GB");
    expect(formatBytes(2 * 1024 ** 4)).toBe("2.0 TB");
  });

  it("is safe for odd input", () => {
    expect(formatBytes(-5)).toBe("0 B");
    expect(formatBytes(Number.NaN)).toBe("0 B");
  });
});

describe("formatSpeed", () => {
  it("appends per second", () => {
    expect(formatSpeed(1536)).toBe("1.5 KB/s");
  });
});

describe("formatEta", () => {
  it("formats minutes and seconds", () => {
    expect(formatEta(0)).toBe("0:00");
    expect(formatEta(9)).toBe("0:09");
    expect(formatEta(75)).toBe("1:15");
  });

  it("formats hours", () => {
    expect(formatEta(3600)).toBe("1:00:00");
    expect(formatEta(3725)).toBe("1:02:05");
  });

  it("shows --:-- when unknown", () => {
    expect(formatEta(null)).toBe("--:--");
    expect(formatEta(undefined)).toBe("--:--");
  });
});

describe("formatName", () => {
  it("keeps short names untouched", () => {
    expect(formatName("foto.jpg")).toBe("foto.jpg");
  });

  it("keeps the extension in the middle ellipsis", () => {
    const out = formatName("playa-en-cancun-enero-2026-vacaciones.jpg");
    expect(out.endsWith(".jpg")).toBe(true);
    expect(out).toContain("…");
    expect(out.length).toBeLessThanOrEqual(32);
  });

  it("respects a custom maximum", () => {
    expect(formatName("abcdefghijklmnop.txt", 12).length).toBeLessThanOrEqual(12);
  });
});

describe("formatTime", () => {
  it("returns a time string", () => {
    const out = formatTime(Date.UTC(2026, 0, 2, 10, 30), "en");
    expect(out).toMatch(/\d/);
  });
});
