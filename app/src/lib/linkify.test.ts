import { describe, expect, it } from "vitest";

import { linkify } from "./linkify";

describe("linkify", () => {
  it("returns one text part for plain text", () => {
    expect(linkify("hola mundo")).toEqual([{ t: "text", v: "hola mundo" }]);
  });

  it("detects one link between text", () => {
    expect(linkify("mira https://example.com ya")).toEqual([
      { t: "text", v: "mira " },
      { t: "link", v: "https://example.com" },
      { t: "text", v: " ya" },
    ]);
  });

  it("keeps a trailing period out of the link", () => {
    expect(linkify("https://example.com/a.")).toEqual([
      { t: "link", v: "https://example.com/a" },
      { t: "text", v: "." },
    ]);
  });

  it("detects two links", () => {
    const parts = linkify("http://a.io y http://b.io");
    expect(parts.filter((p) => p.t === "link").map((p) => p.v)).toEqual([
      "http://a.io",
      "http://b.io",
    ]);
  });

  it("does not link www.x.com without a scheme", () => {
    expect(linkify("www.x.com")).toEqual([{ t: "text", v: "www.x.com" }]);
  });

  it("strips closing parentheses", () => {
    expect(linkify("(https://example.com/x)")).toEqual([
      { t: "text", v: "(" },
      { t: "link", v: "https://example.com/x" },
      { t: "text", v: ")" },
    ]);
  });
});
