import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Button, Field, Lockup, Seg, StatusBadge, Tabs } from "../ui/components";
import { gcodeLines } from "../ui/GcodeView";
import { CHROME, LAYOUT_DEFAULT, LIMITS, clampLayout, parseLayout, parseTheme } from "./prefs";
import { postBlocked } from "./store";

const SRC = fileURLToPath(new URL("..", import.meta.url));
const APP = join(SRC, "..");

function files(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) files(p, out);
    else out.push(p);
  }
  return out;
}

describe("theme rules", () => {
  // Plan step 1: "a grep finds no hard-coded hex colours outside theme/stonesender/".
  it("has no hard-coded hex colours outside theme/stonesender", () => {
    const stonesender = join(SRC, "theme", "stonesender");
    const checked = [...files(SRC).filter((f) => !f.startsWith(stonesender)), join(APP, "index.html")].filter((f) =>
      /\.(css|ts|tsx|html)$/.test(f),
    );
    const hits: string[] = [];
    for (const f of checked) {
      readFileSync(f, "utf8")
        .split("\n")
        .forEach((line, i) => {
          if (/#[0-9a-fA-F]{3}(?:[0-9a-fA-F]{1,5})?\b(?![-\w])/.test(line.replace(/#(?:sec|sim|view|dock|root|toast|file|stock)-?[\w-]*/g, "")) || /\b0x[0-9a-fA-F]{6}\b/.test(line))
            hits.push(`${relative(APP, f)}:${i + 1}: ${line.trim()}`);
        });
    }
    expect(checked.length).toBeGreaterThan(10);
    expect(hits).toEqual([]);
  });

  it("puts click handlers only on real buttons and inputs", () => {
    const hits: string[] = [];
    for (const f of files(SRC).filter((f) => f.endsWith(".tsx")))
      for (const m of readFileSync(f, "utf8").matchAll(/<(div|span|li|ul|section|header|main|p|a)\b[^>]*\bonClick=/g))
        hits.push(`${relative(APP, f)}: <${m[1]} onClick>`);
    expect(hits).toEqual([]);
  });
});

describe("components", () => {
  it("Button is a real button with the design system classes", () => {
    expect(renderToStaticMarkup(<Button>Import model…</Button>)).toBe('<button type="button" class="ss-btn">Import model…</button>');
    expect(renderToStaticMarkup(<Button primary disabled>Post…</Button>)).toBe(
      '<button type="button" class="ss-btn ss-btn-primary" disabled="">Post…</button>',
    );
  });

  it("StatusBadge always carries a word", () => {
    expect(renderToStaticMarkup(<StatusBadge status="alarm">Error</StatusBadge>)).toBe(
      '<span class="ss-status ss-status-alarm">Error</span>',
    );
    expect(renderToStaticMarkup(<StatusBadge status="idle">Idle</StatusBadge>)).toBe('<span class="ss-status">Idle</span>');
  });

  it("Seg marks the pressed option", () => {
    const html = renderToStaticMarkup(
      <Seg
        label="Workspace"
        value="setup"
        onChange={() => {}}
        options={[
          { value: "model", label: "Model" },
          { value: "setup", label: "Setup" },
        ]}
      />,
    );
    expect(html).toContain('role="group" aria-label="Workspace"');
    expect(html).toContain('aria-pressed="false">Model</button>');
    expect(html).toContain('aria-pressed="true">Setup</button>');
  });

  it("Tabs follow the ARIA tabs pattern", () => {
    const html = renderToStaticMarkup(
      <Tabs
        id="t"
        label="Dock"
        value="b"
        onChange={() => {}}
        tabs={[
          { value: "a", label: "A" },
          { value: "b", label: "B" },
        ]}
      />,
    );
    expect(html).toContain('role="tablist"');
    expect(html).toContain('id="t-b" type="button" role="tab" aria-selected="true" aria-controls="t-panel" tabindex="0"');
    expect(html).toContain('id="t-a" type="button" role="tab" aria-selected="false" aria-controls="t-panel" tabindex="-1"');
  });

  it("Field labels its input and shows its unit and error", () => {
    const html = renderToStaticMarkup(
      <Field id="d" label="Depth" unit="mm" value="-1" onChange={() => {}} error="Enter a depth above 0 mm." />,
    );
    expect(html).toContain('<label for="d">Depth</label>');
    expect(html).toContain('aria-invalid="true" aria-describedby="d-err"');
    expect(html).toContain('<span class="ss-field-unit">mm</span>');
    expect(html).toContain('id="d-err">Enter a depth above 0 mm.</span>');
  });

  it("the lockup reads StonePath with Path as brand text", () => {
    const html = renderToStaticMarkup(<Lockup />);
    expect(html).toContain("Stone<b>Path</b>");
    expect(html).toContain('aria-hidden="true"');
  });

  it("G-code lines drop only the empty tail", () => {
    expect(gcodeLines("G21\r\nG90\n")).toEqual(["G21", "G90"]);
    expect(gcodeLines("G21\n\nM2")).toEqual(["G21", "", "M2"]);
    expect(gcodeLines("")).toEqual([]);
  });
});

describe("preferences", () => {
  it("theme defaults to dark", () => {
    expect(parseTheme(null)).toBe("dark");
    expect(parseTheme("light")).toBe("light");
    expect(parseTheme("blue")).toBe("dark");
  });

  it("layout falls back to the defaults and clamps", () => {
    const win = { w: 1600, h: 1000 };
    expect(parseLayout(null, win)).toEqual(LAYOUT_DEFAULT);
    expect(parseLayout("not json", win)).toEqual(LAYOUT_DEFAULT);
    expect(parseLayout(JSON.stringify({ left: 10, right: 9999, dock: 5, dockOpen: false }), win)).toEqual({
      left: LIMITS.left.min,
      right: LIMITS.right.max,
      dock: LIMITS.dock.min,
      dockOpen: false,
    });
  });

  it("leaves the viewport its minimum at 1280 × 800", () => {
    const win = { w: 1280, h: 800 };
    const l = clampLayout({ left: 560, right: 520, dock: 560 }, win);
    expect(win.w - CHROME.w - l.left - l.right).toBeGreaterThanOrEqual(LIMITS.centre.minW);
    expect(l.right).toBe(LIMITS.right.min);
    expect(win.h - CHROME.h - l.dock).toBeGreaterThanOrEqual(LIMITS.centre.minH);
    // The defaults fit as they are.
    expect(clampLayout(LAYOUT_DEFAULT, win)).toEqual(LAYOUT_DEFAULT);
  });
});

describe("Post", () => {
  const out = { gcode: "G21\n", issues: [], stale: false, generated: true };
  it("says why it can't run", () => {
    expect(postBlocked({ ...out, generated: false, gcode: null })).toMatch(/Generate/);
    expect(postBlocked({ ...out, stale: true })).toMatch(/generate again/);
    expect(postBlocked({ ...out, gcode: null })).toMatch(/errors/);
    expect(postBlocked(out)).toBeNull();
  });
});
