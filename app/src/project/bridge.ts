// Actions the M2–M7 panels (legacy.ts) still own, callable from the React
// UI. legacy.ts fills these in when it starts; until then they do nothing.

import type { ActiveMove } from "./store";

export const legacy = {
  importDxf: () => {},
  openLibrary: () => {},
  /** Store a project tool and its feeds in the tool library. */
  toLibrary: (_toolId: number) => {},
  startSim: () => {},
  view: (_kind: "top" | "iso") => {},
  /** Frame a move in the view. */
  frameMove: (_m: ActiveMove) => {},
  /** A click on a drawing profile in the view; `additive` toggles it. */
  pickProfile: (_id: number, _additive: boolean) => {},
};
