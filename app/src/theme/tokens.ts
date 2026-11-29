// Builds stonesender/tokens.css from stonesender/tokens.json, as the design
// system's README asks: one CSS custom property per token, named after it
// (--surface, --brand, --space-4, --radius-md, --font-mono…), colours switched
// by data-theme="dark|light" on <html>, Dark the default.
//
// tokens.css is generated, never edited: run `npm run tokens` after updating
// tokens.json. A test checks the two agree.

interface ColorToken {
  name: string;
  value: Record<string, string>;
}
interface NamedValue {
  name: string;
  value: string;
}
interface TypeStyle {
  name: string;
  fontSize: string;
  lineHeight: string;
  fontWeight: number;
}
export interface Tokens {
  name: string;
  version: number;
  color: { themes: { id: string; name: string }[]; tokens: ColorToken[] };
  type: {
    families: Record<string, string>;
    groups: { name: string; family: string; styles: TypeStyle[] }[];
  };
  spacing: { tokens: NamedValue[] };
  radius: { tokens: NamedValue[] };
  size: { tokens: NamedValue[] };
}

export function tokensCss(t: Tokens): string {
  const out: string[] = [
    `/* Generated from tokens.json (${t.name} v${t.version}) by src/theme/tokens.ts.`,
    "   Do not edit: change tokens.json and run `npm run tokens`. */",
    "",
  ];
  const block = (selector: string, lines: string[]) => out.push(`${selector} {`, ...lines.map((l) => `  ${l}`), "}", "");

  const shared: string[] = [];
  for (const [k, v] of Object.entries(t.type.families)) shared.push(`--font-${k}: ${v};`);
  for (const g of t.type.groups)
    for (const s of g.styles)
      shared.push(
        `--type-${s.name}-size: ${s.fontSize};`,
        `--type-${s.name}-line: ${s.lineHeight};`,
        `--type-${s.name}-weight: ${s.fontWeight};`,
      );
  for (const group of [t.spacing, t.radius, t.size]) for (const s of group.tokens) shared.push(`--${s.name}: ${s.value};`);
  block(":root", shared);

  // The first theme is the default: it also applies with no data-theme.
  t.color.themes.forEach((theme, i) => {
    const sel = i === 0 ? `:root,\n[data-theme="${theme.id}"]` : `[data-theme="${theme.id}"]`;
    const lines = t.color.tokens.map((c) => `--${c.name}: ${c.value[theme.id]};`);
    lines.push(`color-scheme: ${theme.id === "light" ? "light" : "dark"};`);
    block(sel, lines);
  });
  return out.join("\n");
}
