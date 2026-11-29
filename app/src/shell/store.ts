// Shell state: theme, workspace mode, panel sizes, and what the shell shows
// from the project (name, unsaved changes, generated output, the Post action).
// The project itself still lives in legacy.ts until step 2 moves it here.

import { create } from "zustand";
import type { Issue } from "../model";
import { LAYOUT_KEY, THEME_KEY, clampLayout, parseLayout, parseTheme, type Layout, type Theme } from "./prefs";

export type Mode = "model" | "setup" | "simulate";

export interface Output {
  gcode: string | null;
  issues: Issue[];
  /** The project changed since it was generated. */
  stale: boolean;
  generated: boolean;
}

interface ShellState {
  theme: Theme;
  mode: Mode;
  layout: Layout;
  projectName: string;
  dirty: boolean;
  output: Output;
  post: (() => void) | null;
  setTheme(t: Theme): void;
  setMode(m: Mode): void;
  /** Change panel sizes (clamped to the window) and save them. */
  setLayout(l: Partial<Layout>): void;
  setProject(name: string, dirty: boolean): void;
  setOutput(o: Output): void;
  setPost(fn: () => void): void;
}

const store = (): Storage | null => (typeof localStorage === "undefined" ? null : localStorage);
const win = () =>
  typeof window === "undefined" ? { w: 1280, h: 800 } : { w: window.innerWidth, h: window.innerHeight };

export function applyTheme(t: Theme) {
  if (typeof document !== "undefined") document.documentElement.dataset.theme = t;
}

export const useShell = create<ShellState>((set, get) => ({
  theme: parseTheme(store()?.getItem(THEME_KEY) ?? null),
  mode: "setup",
  layout: parseLayout(store()?.getItem(LAYOUT_KEY) ?? null, win()),
  projectName: "Untitled",
  dirty: false,
  output: { gcode: null, issues: [], stale: false, generated: false },
  post: null,
  setTheme(theme) {
    applyTheme(theme);
    store()?.setItem(THEME_KEY, theme);
    set({ theme });
  },
  setMode: (mode) => set({ mode }),
  setLayout(l) {
    const layout = clampLayout({ ...get().layout, ...l }, win());
    store()?.setItem(LAYOUT_KEY, JSON.stringify(layout));
    set({ layout });
  },
  setProject: (projectName, dirty) => set({ projectName, dirty }),
  setOutput: (output) => set({ output }),
  setPost: (post) => set({ post }),
}));

/** Why Post is unavailable, or null when it can run. */
export function postBlocked(o: Output): string | null {
  if (!o.generated) return "Generate toolpaths first";
  if (o.stale) return "The project changed: generate again first";
  if (!o.gcode) return "Fix the errors in Messages first";
  return null;
}
