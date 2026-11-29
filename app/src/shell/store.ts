// Shell state: theme, workspace mode and panel sizes. The project, its
// selection and generated output live in the project store
// (project/store.ts).

import { create } from "zustand";
import { LAYOUT_KEY, THEME_KEY, clampLayout, parseLayout, parseTheme, type Layout, type Theme } from "./prefs";

export type Mode = "model" | "setup" | "simulate";

interface ShellState {
  theme: Theme;
  mode: Mode;
  layout: Layout;
  setTheme(t: Theme): void;
  setMode(m: Mode): void;
  /** Change panel sizes (clamped to the window) and save them. */
  setLayout(l: Partial<Layout>): void;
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
}));
