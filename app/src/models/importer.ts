// Importing models (M2 plan, step 3): pick a file, ask for units when the
// format has none (STL, OBJ; the last choice is remembered), read it off the
// UI thread with its stage shown, then add it to the project as one
// undoable command. Opening a project reloads its models from their paths.

import { backend, type ModelImportStatus, type ModelSource, type ModelUnits } from "../backend";
import type { ModelRef, Project } from "../model";
import { addModel } from "../project/commands";
import { useProject } from "../project/store";
import { ask } from "../ui/Dialog";
import { attempt, errText, toast } from "../ui/toast";
import { decodeMesh, type ModelMesh } from "./mesh";
import { useModels, type ModelEntry } from "./store";

const UNITS_KEY = "stonepath.modelUnits";
/** How often the import is asked how it is getting on, ms. */
const POLL_MS = 60;

const prefs = (): Storage | null => (typeof localStorage === "undefined" ? null : localStorage);

export function lastUnits(): ModelUnits {
  return prefs()?.getItem(UNITS_KEY) === "inch" ? "inch" : "mm";
}

/** Formats that don't record their units. */
export const needsUnits = (name: string) => /\.(stl|obj)$/i.test(name);

const nameOf = (s: ModelSource) => ("path" in s ? (s.path.split(/[\\/]/).pop() ?? s.path) : s.name);

/** Ask which units a unitless file is in; null if cancelled. */
async function askUnits(name: string): Promise<ModelUnits | null> {
  const last = lastUnits();
  const other: ModelUnits = last === "mm" ? "inch" : "mm";
  const label = (u: ModelUnits) => (u === "mm" ? "Millimetres" : "Inches");
  const u = await ask<ModelUnits>({
    title: `Units of ${name}`,
    body: "This file doesn't record its units. Choose the units it was exported in.",
    actions: [
      { label: label(last), value: last, primary: true },
      { label: label(other), value: other },
    ],
  });
  if (u) prefs()?.setItem(UNITS_KEY, u);
  return u ?? null;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Run an import to the end; `stage` hears each stage. */
export async function runImport(
  source: ModelSource,
  units: ModelUnits,
  stage: (s: string) => void = () => {},
): Promise<{ status: ModelImportStatus; mesh: ModelMesh }> {
  const b = await backend();
  const id = await b.modelImportStart(source, units);
  for (;;) {
    const s = await b.modelImportStatus(id);
    if (s.state === "failed") throw new Error(s.error ?? "The import failed");
    if (s.state === "done") return { status: s, mesh: decodeMesh(await b.modelMesh(id)) };
    stage(s.stage);
    await sleep(POLL_MS);
  }
}

/** File ▸ Import model…: returns the new model's id, or null. */
export async function importModel(): Promise<number | null> {
  const m = useModels.getState();
  if (m.importing) return null;
  const b = await backend();
  const source = await b.pickModel();
  if (!source) return null;
  const name = nameOf(source);
  let units: ModelUnits = "mm";
  if (needsUnits(name)) {
    const u = await askUnits(name);
    if (!u) return null;
    units = u;
  }
  m.setImporting({ name, stage: "Reading the file" });
  try {
    const { status, mesh } = await runImport(source, units, (stage) => m.setImporting({ name, stage }));
    const info = status.info!;
    const ref: Omit<ModelRef, "id"> = {
      name: info.name,
      path: status.path,
      hash: info.hash,
      kind: info.kind,
      units: info.units,
      units_assumed: info.units_assumed,
      bbox: info.bbox,
      visible: true,
    };
    const p = useProject.getState().project;
    const id = (p.models ?? []).reduce((x, r) => Math.max(x, r.id), 0) + 1;
    // The mesh first, so the view has it when the model appears.
    useModels.getState().set(id, { state: "ready", path: status.path, mesh, hash: info.hash });
    const ok = attempt(() =>
      useProject.getState().exec(`Import ${info.name}`, (q) => addModel(q, ref).project, { kind: "model", id }),
    );
    if (!ok) {
      useModels.getState().drop(id);
      return null;
    }
    const size = (k: "x" | "y" | "z") => Math.round((info.bbox.max[k] - info.bbox.min[k]) * 1000) / 1000;
    toast(`Imported ${info.name}: ${size("x")} × ${size("y")} × ${size("z")} mm, ${info.face_count} faces`);
    return id;
  } catch (e) {
    toast(`${name}: ${errText(e)}`, "error");
    return null;
  } finally {
    useModels.getState().setImporting(null);
  }
}

/** Load every model of a project that is not loaded yet (after opening it). */
export async function loadModels(p: Project) {
  const store = useModels.getState();
  for (const ref of p.models ?? []) {
    // Loaded (or loading, or failed) from this file already.
    if (store.entries[ref.id]?.path === ref.path) continue;
    void loadOne(ref);
  }
}

async function loadOne(ref: ModelRef) {
  const set = (e: ModelEntry) => useModels.getState().set(ref.id, e);
  const path = ref.path;
  set({ state: "loading", path, stage: "Reading the file" });
  const units: ModelUnits = ref.units === "inch" ? "inch" : "mm";
  try {
    const { status, mesh } = await runImport({ path }, units, (stage) => set({ state: "loading", path, stage }));
    set({ state: "ready", path, mesh, hash: status.info!.hash });
    if (status.info!.hash !== ref.hash)
      toast(`${ref.name} has changed since it was imported. Check the setups that use it.`, "error");
  } catch (e) {
    set({ state: "failed", path, error: errText(e) });
  }
}

/** Start following the project store: a newly opened project's models load. */
export function installModelLoading() {
  let last: Project | null = null;
  useProject.subscribe((s) => {
    if (s.project === last) return;
    last = s.project;
    void loadModels(s.project);
  });
  void loadModels(useProject.getState().project);
}

/** Model ▸ Replace model…: read another file for model `id` (a new export
 *  of the part, or the file moved), place the setups that machine it the
 *  same way up and find every operation's selections on it again. Nothing
 *  regenerates; changed operations show Needs regenerating, and ones whose
 *  selection is gone show Error with what to do. */
export async function replaceModelFile(id: number): Promise<boolean> {
  const m = useModels.getState();
  if (m.importing) return false;
  const old = useProject.getState().project.models?.find((x) => x.id === id);
  if (!old) return false;
  const b = await backend();
  const source = await b.pickModel();
  if (!source) return false;
  const name = nameOf(source);
  let units: ModelUnits = old.units === "inch" ? "inch" : "mm";
  if (needsUnits(name)) {
    const u = await askUnits(name);
    if (!u) return false;
    units = u;
  }
  m.setImporting({ name, stage: "Reading the file" });
  const before = useModels.getState().entries[id];
  try {
    const { status, mesh } = await runImport(source, units, (stage) => m.setImporting({ name, stage }));
    const info = status.info!;
    // The new mesh first, so the view and the project agree after the edit.
    useModels.getState().set(id, { state: "ready", path: status.path, mesh, hash: info.hash });
    const { applyReplacement } = await import("../project/modelgeom");
    const r = await applyReplacement(id, {
      model: {
        name: info.name,
        path: status.path,
        hash: info.hash,
        kind: info.kind,
        units: info.units,
        units_assumed: info.units_assumed,
        bbox: info.bbox,
      },
      hash: info.hash,
      positions: mesh.positions,
    });
    toast(
      r.missing
        ? `Replaced ${old.name} with ${info.name}: ${r.missing} of ${r.refs} selection(s) not found. Those operations show Error.`
        : `Replaced ${old.name} with ${info.name}${r.refs ? `: all ${r.refs} selection(s) found` : ""}. Regenerate when ready.`,
      r.missing ? "error" : "info",
    );
    return true;
  } catch (e) {
    if (before) useModels.getState().set(id, before);
    else useModels.getState().drop(id);
    toast(`${name}: ${errText(e)}`, "error");
    return false;
  } finally {
    useModels.getState().setImporting(null);
  }
}
