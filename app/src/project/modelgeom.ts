// Operations on 3D model geometry (M2 plan, step 4; decision D54).
//
// An operation keeps its selections on a model as GeometryRefs (model.ts),
// one per kind: a pocket's floor faces, a contour's outline faces or edge
// chains, the silhouette or a section, a drill's holes. The backend derives
// each from the model (faces, loops, holes) and the core machines what was
// derived, so a project generates without the model file.
//
// - Geometry slots: what each operation type can take, and what the view
//   picks while a slot is active.
// - Chips: one per face, edge or hole of a selection ("Face 14 · Z −6.000 mm").
// - Find features: suggestions only; "Create operation" opens a new
//   operation form with the selection filled in and nothing else invented.
// - Replace model…: every selection on the model found again (by id checked
//   against its signature, else by signature); ones that can't be found make
//   their operation Error with what to do.

import { backend, type Feature, type ResolveItem } from "../backend";
import type { GeometryKind, GeometryRef, ModelRef, Operation, Project, Setup } from "../model";
import { useModels } from "../models/store";
import type { PickFilter } from "../viewport/store";
import { findOp, replaceModel, setModelRef } from "./commands";
import type { EditableType } from "./opkinds";
import { applyTransform, makePlacement } from "./placement";
import { useProject, type ModelPick } from "./store";

export type SlotKind = GeometryKind["type"];

/** A kind of model selection an operation type takes. */
export interface Slot {
  kind: SlotKind;
  /** Slot title on the Geometry tab. */
  label: string;
  /** What the view picks while the slot is active; none = taken whole. */
  filter?: PickFilter;
  /** Hint shown in the view while the slot is active. */
  prompt: string;
  /** What the selection is, for "… no longer found" messages. */
  what: string;
}

const FLOOR: Slot = {
  kind: "FaceArea",
  label: "Floor faces",
  filter: "faces",
  prompt: "Click the flat floor face to machine down to (Shift adds, Ctrl removes)",
  what: "Pocket floor",
};
const OUTLINE_FACES: Slot = {
  kind: "FaceOutline",
  label: "Outline faces",
  filter: "faces",
  prompt: "Click a flat face: its outer edge is the contour (Shift adds, Ctrl removes)",
  what: "Contour face",
};
const EDGES: Slot = {
  kind: "EdgeChain",
  label: "Edge chains",
  filter: "loops",
  prompt: "Click an edge to take its chain (Shift adds, Ctrl removes)",
  what: "Selected edges",
};
const HOLES: Slot = {
  kind: "Holes",
  label: "Holes",
  filter: "faces",
  prompt: "Click the wall of each hole (Shift adds, Ctrl removes)",
  what: "Hole",
};
const SILHOUETTE: Slot = { kind: "Silhouette", label: "Silhouette", prompt: "", what: "Outline" };
const SECTION: Slot = { kind: "Section", label: "Section", prompt: "", what: "Section" };

/** What an operation type can take from a model, in the order shown. */
export function slotsFor(type: Operation["type"]): Slot[] {
  switch (type) {
    case "Pocket2D":
    case "Adaptive2D":
      return [FLOOR, SECTION];
    case "Contour2D":
      return [OUTLINE_FACES, EDGES, SILHOUETTE, SECTION];
    case "Trace":
    case "Slot":
    case "Engrave":
    case "Chamfer2D":
      return [EDGES, OUTLINE_FACES];
    case "Drill":
    case "Bore":
      return [HOLES];
    default:
      return [];
  }
}

// ----------------------------------------------------------- the model ----

export interface SetupModel {
  setup: Setup;
  model: ModelRef;
  /** Hash of the loaded file (it may differ from the project's after the
   *  file changed): the backend keeps its analysis under this. */
  hash: string;
  transform: number[];
}

/** The model a setup machines, if it is placed and loaded. */
export function setupModel(p: Project, index: number): SetupModel | string {
  const setup = p.setups[index];
  const pl = setup?.placement;
  if (!pl) return "Place a model in this setup first (select the setup, then Model).";
  const model = p.models?.find((m) => m.id === pl.model_id);
  if (!model) return "The model this setup machines is gone.";
  const e = useModels.getState().entries[model.id];
  if (!e || e.state === "loading") return `${model.name} is still loading.`;
  if (e.state === "failed") return `${model.name} could not be loaded: ${e.error}`;
  return { setup, model, hash: e.hash, transform: pl.transform };
}

// --------------------------------------------------------------- chips ----

const minus = (v: number) => (v < 0 ? `−${(-v).toFixed(3)}` : v.toFixed(3));
const z = (v: number) => `Z ${minus(Math.abs(v) < 5e-4 ? 0 : v)} mm`;

export interface Chip {
  /** The face, edge or hole id; null for a selection taken whole. */
  id: number | null;
  label: string;
  /** Approximate (holes of a mesh). */
  approximate?: boolean;
}

/** One chip per face, edge or hole of a selection, in setup terms. */
export function chipsOf(r: GeometryRef, transform: number[]): Chip[] {
  const ids = r.ids ?? [];
  switch (r.kind.type) {
    case "FaceArea":
    case "FaceOutline":
      return ids.map((id, i) => {
        const c = r.signatures?.[i]?.centroid;
        return { id, label: c ? `Face ${id} · ${z(applyTransform(transform, c).z)}` : `Face ${id}` };
      });
    case "EdgeChain":
      return ids.map((id) => ({ id, label: `Edge ${id}` }));
    case "Holes":
      return (r.holes ?? []).map((h, i) => {
        const a = applyTransform(transform, h.start).z;
        const b = applyTransform(transform, {
          x: h.start.x + h.axis.x * h.length,
          y: h.start.y + h.axis.y * h.length,
          z: h.start.z + h.axis.z * h.length,
        }).z;
        const through = h.open_start && h.open_end;
        return {
          id: ids[i] ?? null,
          label: `Hole Ø${(2 * h.radius).toFixed(3)} · ${through ? "through" : "blind"} · ${z(Math.max(a, b))} to ${minus(Math.min(a, b))}`,
          approximate: h.approximate,
        };
      });
    case "Silhouette": {
      const n = r.loops?.length ?? 0;
      return [{ id: null, label: `Silhouette · ${n} outline${n === 1 ? "" : "s"}` }];
    }
    case "Section":
      return [{ id: null, label: `Section at ${z(r.kind.z)}` }];
  }
}

// ------------------------------------------------------------- editing ----

const st = () => useProject.getState();

/** Ids of a selection after a pick: Shift adds, Ctrl removes, a plain click
 *  toggles (all of a picked chain in or out together). */
export function nextIds(cur: number[], picked: number[], mods: { add: boolean; remove: boolean }): number[] {
  const has = (id: number) => cur.includes(id);
  const out = mods.remove || (!mods.add && picked.every(has)) ? cur.filter((id) => !picked.includes(id)) : [...cur, ...picked.filter((id) => !has(id))];
  return out;
}

/** Derive and store an operation's selection of `slot` with these ids (or
 *  clear it). Throws the backend's reason ("face 12 is not flat…"). */
export async function setSlot(opId: number, slot: SlotKind, ids: number[], section?: number): Promise<void> {
  const p = st().project;
  const f = findOp(p, opId);
  if (!f) throw new Error("This operation no longer exists");
  const sm = setupModel(p, f.setup);
  if (typeof sm === "string") throw new Error(sm);
  const whole = slot === "Silhouette" || slot === "Section";
  let ref: GeometryRef | null = null;
  if (whole || ids.length) {
    const kind: GeometryKind = slot === "Section" ? { type: "Section", z: section ?? 0 } : ({ type: slot } as GeometryKind);
    ref = await (await backend()).modelDerive(sm.hash, sm.model.id, kind, ids, sm.transform);
  }
  const label = ref ? `Edit ${f.op.name}: geometry` : `Edit ${f.op.name}: clear geometry`;
  st().exec(label, (q) => setModelRef(q, opId, slot, ref));
}

/** Clear an operation's selection of `slot`. */
export function clearSlot(opId: number, slot: SlotKind) {
  const f = findOp(st().project, opId);
  if (!f) return;
  st().exec(`Edit ${f.op.name}: clear geometry`, (q) => setModelRef(q, opId, slot, null));
}

/** A click in the view while a slot is active. */
export async function pickIntoSlot(opId: number, slot: Slot, picks: ModelPick[], mods: { add: boolean; remove: boolean }) {
  const p = st().project;
  const f = findOp(p, opId);
  if (!f) return;
  const sm = setupModel(p, f.setup);
  if (typeof sm === "string") throw new Error(sm);
  const mine = picks.filter((x) => x.model === sm.model.id && x.kind !== "point") as { id: number }[];
  if (!mine.length) throw new Error(`That isn't on ${sm.model.name}, the model ${sm.setup.name} machines.`);
  const cur = f.op.model_refs?.find((r) => r.kind.type === slot.kind)?.ids ?? [];
  let picked = mine.map((x) => x.id);
  if (slot.kind === "Holes") {
    // A hole is known by its first wall face: find which hole was clicked.
    const one = await (await backend()).modelDerive(sm.hash, sm.model.id, { type: "Holes" }, picked, sm.transform);
    picked = one.ids ?? [];
  }
  await setSlot(opId, slot.kind, nextIds(cur, picked, mods));
}

// ------------------------------------------------------- find features ----

/** A suggested operation: what "Create operation" opens. */
export interface Suggestion {
  type: EditableType;
  /** Shown on the button and as the new operation's name. */
  label: string;
  kind: GeometryKind;
  ids: number[];
  /** What the bottom is measured from, and the offset (a reference, not a
   *  machining value: 0 = at it). */
  depthFrom: "Selection" | "HoleBottom" | "ModelBottom";
}

/** What each found feature can become. */
export function suggestionsOf(f: Feature): Suggestion[] {
  switch (f.type) {
    case "Pocket":
      return f.floors.map((fl, i) => ({
        type: "Pocket2D",
        label: f.floors.length > 1 ? `Pocket to floor ${i + 1} (${z(fl.z)})` : `Pocket to ${z(fl.z)}`,
        kind: { type: "FaceArea" },
        ids: [fl.face],
        depthFrom: "Selection",
      }));
    case "Holes":
      return [
        {
          type: "Drill",
          label: `Drill ${f.ids.length} × Ø${f.diameter.toFixed(3)}`,
          kind: { type: "Holes" },
          ids: f.ids,
          depthFrom: "HoleBottom",
        },
      ];
    case "Outline":
      return [{ type: "Contour2D", label: "Contour the outline", kind: { type: "Silhouette" }, ids: [], depthFrom: "ModelBottom" }];
  }
}

/** Describe a feature in words. */
export function describeFeature(f: Feature): string {
  switch (f.type) {
    case "Pocket":
      return f.floors.length > 1
        ? `Stepped pocket, ${f.floors.length} floors: ${f.floors.map((x) => z(x.z)).join(", ")}`
        : `Pocket, floor at ${z(f.floors[0].z)}`;
    case "Holes": {
      const blind = f.ids.length - f.through;
      const kinds = [f.through ? `${f.through} through` : "", blind ? `${blind} blind` : ""].filter(Boolean).join(", ");
      return `${f.ids.length} hole${f.ids.length === 1 ? "" : "s"} Ø${f.diameter.toFixed(3)} mm (${kinds}), ${z(f.top)} to ${minus(f.bottom)}${f.approximate ? " · approximate (mesh)" : ""}`;
    }
    case "Outline":
      return `Outline from above, ${f.loops} closed loop${f.loops === 1 ? "" : "s"}`;
  }
}

/** Features of the model a setup machines. */
export async function findFeatures(setup: number): Promise<Feature[]> {
  const sm = setupModel(st().project, setup);
  if (typeof sm === "string") throw new Error(sm);
  return (await backend()).modelFeatures(sm.hash, sm.transform);
}

/** The selection a suggestion stands for, derived for a setup. */
export async function suggestionRef(setup: number, s: Suggestion): Promise<GeometryRef> {
  const sm = setupModel(st().project, setup);
  if (typeof sm === "string") throw new Error(sm);
  return (await backend()).modelDerive(sm.hash, sm.model.id, s.kind, s.ids, sm.transform);
}

// ------------------------------------------------------- replace model ----

/** What an operation's selection is, for "… no longer found" messages. */
export function whatOf(op: Operation, r: GeometryRef): string {
  const s = slotsFor(op.type).find((x) => x.kind === r.kind.type);
  if (r.kind.type === "Holes") return op.type === "Bore" ? "Bore hole" : "Drill hole";
  return s?.what ?? "Selection";
}

/** The new model's file and info, after it was imported. */
export interface Replacement {
  model: Omit<ModelRef, "id" | "visible">;
  /** Hash its analysis is kept under. */
  hash: string;
  /** Mesh positions, for placing it again by a picked face. */
  positions: ArrayLike<number>;
}

/** Replace model `id` by `r` as one undoable command: setups that machine it
 *  are placed again the same way up, and every selection on it is found
 *  again. Returns how many selections were not found. */
export async function applyReplacement(id: number, r: Replacement): Promise<{ missing: number; refs: number }> {
  const p = st().project;
  const placements: Record<number, ReturnType<typeof makePlacement>> = {};
  p.setups.forEach((s, i) => {
    const pl = s.placement;
    if (pl?.model_id === id) placements[i] = makePlacement(id, pl.orientation, pl.stock, r.positions);
  });
  const items: ResolveItem[] = [];
  const owners: { op: number; n: number }[] = [];
  p.setups.forEach((s, i) => {
    const t = placements[i]?.placement.transform ?? s.placement?.transform;
    for (const op of s.operations)
      for (const ref of op.model_refs ?? []) {
        if (ref.model_id !== id || !t) continue;
        items.push({ ref, transform: t, what: whatOf(op, ref) });
        owners.push({ op: op.id ?? 0, n: items.length - 1 });
      }
  });
  const found = items.length ? await (await backend()).modelResolve(r.hash, r.model.name, items) : [];
  const refs: Record<number, GeometryRef[]> = {};
  for (const s of p.setups)
    for (const op of s.operations) {
      const mine = owners.filter((o) => o.op === op.id);
      if (!mine.length) continue;
      const others = (op.model_refs ?? []).filter((x) => x.model_id !== id);
      refs[op.id ?? 0] = [...others, ...mine.map((o) => found[o.n])];
    }
  const name = p.models?.find((m) => m.id === id)?.name ?? "model";
  st().exec(`Replace ${name} with ${r.model.name}`, (q) => replaceModel(q, id, r.model, placements, refs));
  return { missing: found.filter((x) => x.missing).length, refs: found.length };
}
