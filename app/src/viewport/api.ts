// Commands for the viewport from outside it (the simulation, Messages, the
// toolbar). The Viewport fills these in when it mounts; until then they do
// nothing.

import type { CellRect, P3, SimInfo, Tool } from "../model";

export type StandardView = "top" | "bottom" | "front" | "back" | "left" | "right" | "iso";

export const viewApi = {
  /** Frame everything shown (F). */
  fit: () => {},
  view: (_v: StandardView) => {},
  /** Centre on toolpath vertices [first, last], close enough to see them. */
  frameVerts: (_first: number, _last: number) => {},
  /** Show simulated stock (flat) for `info`, or remove it. */
  setSim: (_info: SimInfo | null) => {},
  /** New heights for a rectangle of simulation cells, row by row. */
  applyPatch: (_rect: CellRect, _z: Float32Array) => {},
  /** Colour the simulated stock by a comparison with the model (sim − model
   *  per cell), or by height again. A later patch ends the comparison. */
  setCompare: (_delta: Float32Array | null) => {},
  /** The tool at tip position `pos`, or hidden. */
  setToolMarker: (_pos: P3 | null, _tool: Tool | null) => {},
  /** Draw a new frame (after imperative changes). */
  redraw: () => {},
  /** Called by the viewport when the camera turns, with the view rotation
   *  (world to camera, column-major 4×4). */
  cameraChanged: (rot: number[]) => {
    viewApi.rotation = rot;
    for (const f of cameraListeners) f(rot);
  },
  rotation: null as number[] | null,
  /** Where a point (setup coordinates) is on screen, in client pixels. */
  toClient: (_p: P3): { x: number; y: number } | null => null,
  onCamera(f: (rot: number[]) => void): () => void {
    cameraListeners.add(f);
    if (viewApi.rotation) f(viewApi.rotation);
    return () => cameraListeners.delete(f);
  },
};

const cameraListeners = new Set<(rot: number[]) => void>();
