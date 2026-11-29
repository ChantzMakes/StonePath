import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { tokensCss, type Tokens } from "./tokens";

const dir = new URL("./stonesender/", import.meta.url);
const tokens: Tokens = JSON.parse(readFileSync(new URL("tokens.json", dir), "utf8"));
const css = readFileSync(new URL("tokens.css", dir), "utf8");

describe("design tokens", () => {
  it("tokens.css is generated from tokens.json (run `npm run tokens` if not)", () => {
    expect(css).toBe(tokensCss(tokens));
  });

  it("has every colour in both themes, dark first and default", () => {
    expect(tokens.color.themes.map((t) => t.id)).toEqual(["dark", "light"]);
    for (const c of tokens.color.tokens) {
      expect(c.value.dark, c.name).toMatch(/^#[0-9A-F]{6}$/i);
      expect(c.value.light, c.name).toMatch(/^#[0-9A-F]{6}$/i);
    }
    const surface = tokens.color.tokens.find((c) => c.name === "surface")!.value;
    expect(css).toContain(`:root,\n[data-theme="dark"] {\n  --surface: ${surface.dark};`);
    expect(css).toContain(`[data-theme="light"] {\n  --surface: ${surface.light};`);
  });

  it("names the variables the components use", () => {
    const bundle = readFileSync(new URL("components/bundle.css", dir), "utf8");
    const used = new Set([...bundle.matchAll(/var\((--[a-z0-9-]+)\)/g)].map((m) => m[1]));
    const defined = new Set([...css.matchAll(/(--[a-z0-9-]+):/g)].map((m) => m[1]));
    expect([...used].filter((v) => !defined.has(v))).toEqual([]);
  });
});
