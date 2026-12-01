// Project edits as pure functions: each takes a project and returns a new one
// (the input is never changed), or throws an Error whose message is shown to
// the user. The store wraps them in undoable commands (store.ts).

import type { GeometryKind, GeometryRef, ModelPlacement, ModelRef, Operation, Project, Setup, Stock, Tool } from "../model";

export const clone = <T>(v: T): T => structuredClone(v);

/** Next free operation id (ids are unique across the project). */
export function nextOpId(p: Project): number {
  let m = 0;
  for (const s of p.setups) for (const o of s.operations) m = Math.max(m, o.id ?? 0);
  return m + 1;
}

/** Give operations without an id (0 / missing) or with a repeated one a
 *  fresh id, like the backend does on load. */
export function withOpIds(p: Project): Project {
  const seen = new Set<number>();
  let next = nextOpId(p) - 1;
  let changed = false;
  const q = clone(p);
  for (const s of q.setups)
    for (const o of s.operations) {
      if (!o.id || seen.has(o.id)) {
        o.id = ++next;
        changed = true;
      }
      seen.add(o.id);
    }
  return changed ? q : p;
}

export function findOp(p: Project, id: number): { setup: number; index: number; op: Operation } | null {
  for (let s = 0; s < p.setups.length; s++) {
    const index = p.setups[s].operations.findIndex((o) => o.id === id);
    if (index >= 0) return { setup: s, index, op: p.setups[s].operations[index] };
  }
  return null;
}

function opOrThrow(p: Project, id: number) {
  const f = findOp(p, id);
  if (!f) throw new Error(`Operation ${id} no longer exists`);
  return f;
}

// ------------------------------------------------------------ operations ----

/** Add `op` to a setup (at `at`, default the end). Returns the project and the new id. */
export function addOp(p: Project, setup: number, op: Operation, at?: number): { project: Project; id: number } {
  const q = clone(p);
  const s = q.setups[setup];
  if (!s) throw new Error("Create a setup first");
  const id = nextOpId(q);
  const o = { ...clone(op), id };
  s.operations.splice(at ?? s.operations.length, 0, o);
  return { project: q, id };
}

/** Replace operation `id` by `op` (keeping its id). */
export function editOp(p: Project, id: number, op: Operation): Project {
  const q = clone(p);
  const f = opOrThrow(q, id);
  q.setups[f.setup].operations[f.index] = { ...clone(op), id };
  return q;
}

export function renameOp(p: Project, id: number, name: string): Project {
  const n = name.trim();
  if (!n) throw new Error("A name can't be empty");
  const q = clone(p);
  opOrThrow(q, id).op.name = n;
  return q;
}

export function deleteOps(p: Project, ids: number[]): Project {
  const q = clone(p);
  for (const s of q.setups) s.operations = s.operations.filter((o) => !ids.includes(o.id ?? 0));
  return q;
}

/** Copies placed right after each original, named "… (copy)", with new ids. */
export function duplicateOps(p: Project, ids: number[]): { project: Project; ids: number[] } {
  const q = clone(p);
  let next = nextOpId(q);
  const made: number[] = [];
  for (const s of q.setups) {
    const out: Operation[] = [];
    for (const o of s.operations) {
      out.push(o);
      if (ids.includes(o.id ?? 0)) {
        const c = { ...clone(o), id: next++, name: `${o.name} (copy)` };
        made.push(c.id);
        out.push(c);
      }
    }
    s.operations = out;
  }
  return { project: q, ids: made };
}

export function setSuppressed(p: Project, ids: number[], suppressed: boolean): Project {
  const q = clone(p);
  for (const s of q.setups) for (const o of s.operations) if (ids.includes(o.id ?? 0)) o.enabled = !suppressed;
  return q;
}

/** Move operations (in their current order) to `setup`, before position
 *  `before` of that setup's operations as they are now (end if past it). */
export function moveOps(p: Project, ids: number[], setup: number, before: number): Project {
  const q = clone(p);
  const target = q.setups[setup];
  if (!target) throw new Error("That setup no longer exists");
  const moving: Operation[] = [];
  // Count how many moved operations sit before the insertion point.
  let shift = 0;
  target.operations.forEach((o, i) => {
    if (i < before && ids.includes(o.id ?? 0)) shift++;
  });
  for (const s of q.setups)
    for (const o of s.operations) if (ids.includes(o.id ?? 0)) moving.push(o);
  if (!moving.length) return p;
  for (const s of q.setups) s.operations = s.operations.filter((o) => !ids.includes(o.id ?? 0));
  const at = Math.max(0, Math.min(before - shift, target.operations.length));
  target.operations.splice(at, 0, ...moving);
  return q;
}

export function setGeometryRefs(p: Project, id: number, refs: number[]): Project {
  const q = clone(p);
  opOrThrow(q, id).op.geometry_refs = [...refs].sort((a, b) => a - b);
  return q;
}

// ----------------------------------------------------------------- tools ----

export function addTool(p: Project, tool: Tool): Project {
  if (p.tools.some((t) => t.number === tool.number)) throw new Error(`T${tool.number} already exists`);
  const q = clone(p);
  q.tools.push(clone(tool));
  return q;
}

export function editTool(p: Project, tool: Tool): Project {
  if (p.tools.some((t) => t.number === tool.number && t.id !== tool.id)) throw new Error(`T${tool.number} already exists`);
  const q = clone(p);
  const i = q.tools.findIndex((t) => t.id === tool.id);
  if (i < 0) throw new Error("That tool no longer exists");
  q.tools[i] = clone(tool);
  return q;
}

/** Operations that use a tool. */
export function toolUsers(p: Project, id: number): Operation[] {
  return p.setups.flatMap((s) => s.operations).filter((o) => o.tool_id === id);
}

export function deleteTool(p: Project, id: number): Project {
  const users = toolUsers(p, id);
  if (users.length) throw new Error(`The tool is used by: ${users.map((o) => o.name).join(", ")}`);
  const q = clone(p);
  q.tools = q.tools.filter((t) => t.id !== id);
  return q;
}

// ---------------------------------------------------------------- setups ----

/** A new setup copying `from`'s stock, origin and post, with no operations. */
export function addSetup(p: Project, from: number): { project: Project; index: number } {
  const q = clone(p);
  const src = q.setups[from];
  if (!src) throw new Error("Create a setup first");
  let k = q.setups.length + 1;
  while (q.setups.some((s) => s.name === `Setup ${k}`)) k++;
  q.setups.push({ ...clone(src), name: `Setup ${k}`, operations: [] });
  return { project: q, index: q.setups.length - 1 };
}

/** Replace a setup's stock, origin, post and name, keeping its operations. */
export function editSetup(p: Project, index: number, setup: Omit<Setup, "operations">): Project {
  const q = clone(p);
  const s = q.setups[index];
  if (!s) throw new Error("That setup no longer exists");
  q.setups[index] = { ...clone(setup), operations: s.operations };
  return q;
}

export function createSetup(p: Project, setup: Setup): Project {
  const q = clone(p);
  q.setups.push(clone(setup));
  return withOpIds(q);
}

export function renameSetup(p: Project, index: number, name: string): Project {
  const n = name.trim();
  if (!n) throw new Error("A name can't be empty");
  const q = clone(p);
  if (!q.setups[index]) throw new Error("That setup no longer exists");
  q.setups[index].name = n;
  return q;
}

export function renameTool(p: Project, id: number, name: string): Project {
  const n = name.trim();
  if (!n) throw new Error("A name can't be empty");
  const q = clone(p);
  const t = q.tools.find((x) => x.id === id);
  if (!t) throw new Error("That tool no longer exists");
  t.name = n;
  return q;
}

export function deleteSetup(p: Project, index: number): Project {
  if (p.setups.length < 2) throw new Error("A project keeps at least one setup once it has one");
  const q = clone(p);
  q.setups.splice(index, 1);
  return q;
}

// ---------------------------------------------------------------- models ----

/** Add an imported model. Returns the project and the model's id. */
export function addModel(p: Project, model: Omit<ModelRef, "id">): { project: Project; id: number } {
  const q = clone(p);
  const models = (q.models ??= []);
  const id = models.reduce((m, x) => Math.max(m, x.id), 0) + 1;
  models.push({ ...clone(model), id });
  return { project: q, id };
}

/** Setups that machine a model. */
export function modelUsers(p: Project, id: number): Setup[] {
  return p.setups.filter((s) => s.placement?.model_id === id);
}

export function removeModel(p: Project, id: number): Project {
  const users = modelUsers(p, id);
  if (users.length)
    throw new Error(`${users.map((s) => s.name).join(", ")} ${users.length > 1 ? "machine" : "machines"} this model. Choose another model for ${users.length > 1 ? "them" : "it"} first.`);
  const q = clone(p);
  q.models = (q.models ?? []).filter((m) => m.id !== id);
  if (!q.models.length) delete q.models;
  return q;
}

export function setModelVisible(p: Project, id: number, visible: boolean): Project {
  const q = clone(p);
  const m = q.models?.find((x) => x.id === id);
  if (!m) throw new Error("That model no longer exists");
  m.visible = visible;
  return q;
}

/** Hold a model in a setup (or none), with the stock it gives. A WCS zero on
 *  the model falls back to the stock's top corner when the model is removed. */
export function setPlacement(p: Project, index: number, placement: ModelPlacement | null, stock?: Stock): Project {
  const q = clone(p);
  const s = q.setups[index];
  if (!s) throw new Error("That setup no longer exists");
  if (placement) {
    s.placement = clone(placement);
    if (stock) s.stock = clone(stock);
  } else {
    delete s.placement;
    if (s.wcs_origin === "ModelTopFrontLeft" || s.wcs_origin === "ModelTopCenter") s.wcs_origin = "StockTopFrontLeft";
  }
  return q;
}

// ---------------------------------------------- model selections (step 4) ----

/** Set (or with null, clear) an operation's selection of one kind. */
export function setModelRef(p: Project, id: number, kind: GeometryKind["type"], ref: GeometryRef | null): Project {
  const q = clone(p);
  const op = opOrThrow(q, id).op;
  const refs = (op.model_refs ?? []).filter((r) => r.kind.type !== kind);
  if (ref) refs.push(clone(ref));
  if (refs.length) op.model_refs = refs;
  else delete op.model_refs;
  return q;
}

/** "Replace model…" as one command: the model's file and info, the setups
 *  that machine it placed again (`placements`, by setup index), and every
 *  operation's selections on it found again (`refs`, by operation id). */
export function replaceModel(
  p: Project,
  id: number,
  model: Omit<ModelRef, "id" | "visible">,
  placements: Record<number, { placement: ModelPlacement; stock: Stock }>,
  refs: Record<number, GeometryRef[]>,
): Project {
  const q = clone(p);
  const m = q.models?.find((x) => x.id === id);
  if (!m) throw new Error("That model no longer exists");
  Object.assign(m, clone(model));
  for (const [i, v] of Object.entries(placements)) {
    const s = q.setups[Number(i)];
    s.placement = clone(v.placement);
    s.stock = clone(v.stock);
  }
  for (const s of q.setups)
    for (const op of s.operations) {
      const r = refs[op.id ?? 0];
      if (r) op.model_refs = clone(r);
    }
  return q;
}
