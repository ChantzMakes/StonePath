// Window preferences kept between sessions: theme and panel sizes. Stored in
// the webview's localStorage, which the desktop app keeps per user. Pure
// helpers here; the store does the reading and writing.

export type Theme = "dark" | "light";

export const THEME_KEY = "stonepath.theme";
export const LAYOUT_KEY = "stonepath.layout";

/** Dark unless Light was chosen (the design system's default). */
export function parseTheme(raw: string | null): Theme {
  return raw === "light" ? "light" : "dark";
}

export interface Layout {
  /** Panel widths and dock height, px. */
  left: number;
  right: number;
  dock: number;
  dockOpen: boolean;
}

export const LAYOUT_DEFAULT: Layout = { left: 320, right: 340, dock: 220, dockOpen: true };

/** Allowed sizes, px. */
export const LIMITS = {
  left: { min: 260, max: 560 },
  right: { min: 280, max: 520 },
  dock: { min: 120, max: 560 },
  /** The viewport keeps at least this much width and height. */
  centre: { minW: 400, minH: 240 },
} as const;

/** Fixed space around the side panels and above the dock: padding and the
 *  three resize gaps (space-6 each), the app bar and the dock's tab row. */
export const CHROME = { w: 4 * 24, h: 56 + 24 + 24 + 48 };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const num = (v: unknown, d: number) => (typeof v === "number" && Number.isFinite(v) ? v : d);

/** Sizes within their limits, leaving the viewport its minimum in a window
 *  of `win` px (the right panel gives way first, then the left). */
export function clampLayout(l: Partial<Layout>, win: { w: number; h: number }): Layout {
  let left = clamp(num(l.left, LAYOUT_DEFAULT.left), LIMITS.left.min, LIMITS.left.max);
  let right = clamp(num(l.right, LAYOUT_DEFAULT.right), LIMITS.right.min, LIMITS.right.max);
  const spare = win.w - CHROME.w - LIMITS.centre.minW;
  let over = left + right - spare;
  if (over > 0) {
    const r = Math.min(over, right - LIMITS.right.min);
    right -= r;
    over -= r;
    left -= Math.min(over, left - LIMITS.left.min);
  }
  const dockMax = Math.max(LIMITS.dock.min, Math.min(LIMITS.dock.max, win.h - CHROME.h - LIMITS.centre.minH));
  const dock = clamp(num(l.dock, LAYOUT_DEFAULT.dock), LIMITS.dock.min, dockMax);
  const dockOpen = typeof l.dockOpen === "boolean" ? l.dockOpen : LAYOUT_DEFAULT.dockOpen;
  return { left, right, dock, dockOpen };
}

/** Saved layout, or the default if missing or unreadable. */
export function parseLayout(raw: string | null, win: { w: number; h: number }): Layout {
  let v: unknown = null;
  try {
    v = raw ? JSON.parse(raw) : null;
  } catch {
    v = null;
  }
  return clampLayout(v && typeof v === "object" ? (v as Partial<Layout>) : {}, win);
}
