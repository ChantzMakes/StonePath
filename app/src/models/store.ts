// Loaded model meshes, by model id. The project keeps only a reference to
// each model file (path and hash, model.ts ModelRef); its triangles live
// here, outside the project and the undo stack, loaded on import and again
// when a project opens.

import { create } from "zustand";
import type { ModelMesh } from "./mesh";

/** `path`: the file the entry was read from. */
export type ModelEntry =
  | { state: "loading"; path: string; stage: string }
  | { state: "ready"; path: string; mesh: ModelMesh; hash: string }
  | { state: "failed"; path: string; error: string };

/** An import the user started (shown as progress in the app bar). */
export interface ImportJob {
  name: string;
  stage: string;
}

interface ModelsState {
  entries: Record<number, ModelEntry>;
  importing: ImportJob | null;
  set(id: number, e: ModelEntry): void;
  drop(id: number): void;
  clear(): void;
  setImporting(j: ImportJob | null): void;
}

export const useModels = create<ModelsState>((set, get) => ({
  entries: {},
  importing: null,
  set: (id, e) => set({ entries: { ...get().entries, [id]: e } }),
  drop(id) {
    const entries = { ...get().entries };
    delete entries[id];
    set({ entries });
  },
  clear: () => set({ entries: {} }),
  setImporting: (importing) => set({ importing }),
}));

/** The loaded mesh of a model, if it is ready. */
export function meshOf(id: number): ModelMesh | null {
  const e = useModels.getState().entries[id];
  return e?.state === "ready" ? e.mesh : null;
}
