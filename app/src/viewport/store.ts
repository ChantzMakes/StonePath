// Viewport state that is not part of the project: what clicks pick, the
// camera projection, which move kinds show, the drawing's outlines and what
// is under the pointer.

import { create } from "zustand";
import type { MoveKind, Outline, P3 } from "../model";
import type { ModelPick } from "../project/store";

/** What a click on a model picks (the viewport toolbar's selection filter). */
export type PickFilter = "faces" | "edges" | "loops" | "points";
export type Projection = "perspective" | "orthographic";

/** What the pointer is over. */
export type Hover =
  | { kind: "face"; model: number; ids: number[] }
  | { kind: "edge"; model: number; ids: number[] }
  | { kind: "point"; model: number; point: P3 }
  | { kind: "profile"; id: number };

/** A pick something is waiting for ("Pick top face", "Pick WCS point", an
 *  operation's geometry slot): the next click of that kind goes to `done`
 *  instead of the selection, and the view picks only that kind. */
export interface PickRequest {
  filter: PickFilter;
  /** Shown in the view while waiting. */
  prompt: string;
  /** Keep waiting after a pick (a geometry slot stays active until it is
   *  closed or Esc is pressed). */
  keep?: boolean;
  /** `p` is the first pick; `all` has every pick of the click (a chain of
   *  edges is several). Shift and Ctrl state for slots that add or remove. */
  done(p: ModelPick, all: ModelPick[], mods: { add: boolean; remove: boolean }): void;
  /** Called when the wait ends without `done` (Esc, another request). */
  cancelled?(): void;
}

interface ViewState {
  filter: PickFilter;
  projection: Projection;
  hiddenKinds: MoveKind[];
  /** Operations whose toolpaths are hidden (the eye in the tree). */
  hiddenOps: number[];
  /** Show every operation's toolpaths, not only the selected ones'. */
  showAllPaths: boolean;
  /** The drawing's profiles as polylines (backend `outlines`). */
  outlines: Outline[];
  hover: Hover | null;
  request: PickRequest | null;
  /** Filter in force before a request changed it. */
  filterBefore: PickFilter | null;
  setFilter(f: PickFilter): void;
  setProjection(p: Projection): void;
  setKindVisible(k: MoveKind, visible: boolean): void;
  setOpPathVisible(id: number, visible: boolean): void;
  setShowAllPaths(on: boolean): void;
  setOutlines(o: Outline[]): void;
  setHover(h: Hover | null): void;
  /** Wait for a pick (replacing any other wait), or stop waiting. */
  requestPick(r: PickRequest | null): void;
}

export const useView = create<ViewState>((set, get) => ({
  filter: "faces",
  projection: "perspective",
  hiddenKinds: [],
  hiddenOps: [],
  showAllPaths: false,
  outlines: [],
  hover: null,
  request: null,
  filterBefore: null,
  setFilter: (filter) => set({ filter }),
  setProjection: (projection) => set({ projection }),
  setKindVisible(k, visible) {
    const h = get().hiddenKinds.filter((x) => x !== k);
    set({ hiddenKinds: visible ? h : [...h, k] });
  },
  setOpPathVisible(id, visible) {
    const h = get().hiddenOps.filter((x) => x !== id);
    set({ hiddenOps: visible ? h : [...h, id] });
  },
  setShowAllPaths: (showAllPaths) => set({ showAllPaths }),
  setOutlines: (outlines) => set({ outlines }),
  setHover: (hover) => set({ hover }),
  requestPick(request) {
    const s = get();
    if (s.request && s.request !== request) s.request.cancelled?.();
    const before = s.request ? s.filterBefore : s.filter;
    if (request) set({ request, filterBefore: before, filter: request.filter });
    else set({ request: null, filterBefore: null, filter: before ?? s.filter });
  },
}));

export const FILTER_HINTS: Record<PickFilter, string> = {
  faces: "Click a face to select it. Shift+click adds, Ctrl+click removes, Esc clears.",
  edges: "Click an edge to select it. Shift+click adds, Ctrl+click removes, Esc clears.",
  loops: "Click an edge to select its whole chain. Shift+click adds, Ctrl+click removes, Esc clears.",
  points: "Click near a corner to pick it, or anywhere on a face to pick that point. Esc clears.",
};
