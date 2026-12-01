// User actions on the project, shared by the feature tree (menus, keys),
// the inspector and the app bar. Each is one undoable command, or a question
// first when it destroys something.

import type { Values } from "../forms";
import type { GeometryRef, Project } from "../model";
import { confirmDelete } from "../ui/Dialog";
import { attempt, toast } from "../ui/toast";
import {
  addOp,
  addSetup,
  deleteOps,
  deleteSetup,
  modelUsers,
  removeModel,
  deleteTool,
  duplicateOps,
  findOp,
  moveOps,
  renameOp,
  renameSetup,
  renameTool,
  setSuppressed,
  toolUsers,
} from "./commands";
import { generate, post } from "./generate";
import { OP_KINDS, crossCheckHeights, opFormValues, type EditableType } from "./opkinds";
import { selectedOps, useProject, type Selection } from "./store";

const st = () => useProject.getState();

/** Operation types in the order the "New operation" menu lists them. */
export const NEW_OP_TYPES: EditableType[] = [
  "Face",
  "Pocket2D",
  "Adaptive2D",
  "Contour2D",
  "Drill",
  "Bore",
  "Slot",
  "Trace",
  "Engrave",
  "Chamfer2D",
];

/** Why a new operation of `type` can't be made, or null. */
export function cannotAdd(p: Project, type: EditableType): string | null {
  if (!p.setups.length) return "Create a setup first";
  if (!p.tools.length) return "Add a tool first";
  const need = OP_KINDS[type].tools;
  if (need && !p.tools.some(need.fits)) return need.missing;
  return null;
}

/** Open the form for a new operation of `type` in setup `setup` (to go
 *  after operation `after`, else at the end). Nothing is added until the
 *  form is complete: there are no default depths or stepovers to invent. */
export function newOperation(type: EditableType, setup: number, after?: number) {
  const why = cannotAdd(st().project, type);
  if (why) return toast(why, "error");
  st().select({ kind: "newop", type, setup, after });
}

/** Add the operation a filled new-operation form describes, on the
 *  profiles picked in the view. Returns an error to show, or null. */
export function addOperation(
  type: EditableType,
  setup: number,
  after: number | undefined,
  v: Values,
  modelRefs: GeometryRef[] = [],
): string | null {
  const s = st();
  const p = s.project;
  const kind = OP_KINDS[type];
  const vals = opFormValues(v);
  const err = crossCheckHeights(vals, p) ?? kind.check?.(vals, p) ?? null;
  if (err) return err;
  if (!p.setups[setup]) return "That setup no longer exists";
  const refs = kind.geometry === "none" || modelRefs.length ? [] : s.picked;
  const op = kind.build(vals, refs);
  if (modelRefs.length) op.model_refs = structuredClone(modelRefs);
  const i = after !== undefined ? p.setups[setup].operations.findIndex((o) => o.id === after) : -1;
  const at = i >= 0 ? i + 1 : undefined;
  let made = 0;
  const ok = attempt(() =>
    s.exec(`New ${kind.title}`, (q) => {
      const r = addOp(q, setup, op, at);
      made = r.id;
      return r.project;
    }),
  );
  if (!ok) return "Not added";
  st().select({ kind: "ops", ids: [made] });
  if (kind.geometry !== "none" && !refs.length && !modelRefs.length) toast(`Pick the ${kind.pick ?? "outlines"} in the view on the Geometry tab`);
  return null;
}

/** Name of what `sel` points at, for questions and labels. */
export function describe(p: Project, sel: Selection): string {
  switch (sel.kind) {
    case "ops":
      return sel.ids.length === 1
        ? `operation "${findOp(p, sel.ids[0])?.op.name ?? "?"}"`
        : `${sel.ids.length} operations`;
    case "tool": {
      const t = p.tools.find((x) => x.id === sel.id);
      return t ? `tool T${t.number} "${t.name}"` : "tool";
    }
    case "setup":
      return `setup "${p.setups[sel.index]?.name ?? "?"}"`;
    case "model":
      return `model "${p.models?.find((m) => m.id === sel.id)?.name ?? "?"}"`;
    default:
      return "";
  }
}

/** Delete what is selected, after asking (naming it). */
export async function deleteSelected(sel: Selection = st().selection) {
  const p = st().project;
  if (sel.kind === "tool") {
    const users = toolUsers(p, sel.id);
    if (users.length) return toast(`The tool is used by: ${users.map((o) => o.name).join(", ")}`, "error");
  }
  if (sel.kind === "setup" && p.setups.length < 2) return toast("A project keeps at least one setup", "error");
  if (sel.kind === "model") {
    const users = modelUsers(p, sel.id);
    if (users.length) return toast(`The model is machined by: ${users.map((s) => s.name).join(", ")}. Choose another model for them first.`, "error");
  }
  if (sel.kind !== "ops" && sel.kind !== "tool" && sel.kind !== "setup" && sel.kind !== "model") return;
  const what = describe(p, sel);
  let detail: string | undefined;
  if (sel.kind === "setup") {
    const n = p.setups[sel.index]?.operations.length ?? 0;
    if (n) detail = `Its ${n} operation(s) are deleted with it. You can undo this with Ctrl+Z.`;
  }
  if (!(await confirmDelete(what, detail))) return;
  attempt(() => {
    if (sel.kind === "ops") st().exec(`Delete ${what}`, (q) => deleteOps(q, sel.ids), { kind: "none" });
    else if (sel.kind === "tool") st().exec(`Delete ${what}`, (q) => deleteTool(q, sel.id), { kind: "none" });
    else if (sel.kind === "setup") st().exec(`Delete ${what}`, (q) => deleteSetup(q, sel.index), { kind: "none" });
    else if (sel.kind === "model") st().exec(`Remove ${what}`, (q) => removeModel(q, sel.id), { kind: "models" });
  });
}

export function duplicateSelected(ids = selectedOps(st())) {
  if (!ids.length) return;
  let made: number[] = [];
  attempt(() =>
    st().exec(`Duplicate ${describe(st().project, { kind: "ops", ids })}`, (q) => {
      const r = duplicateOps(q, ids);
      made = r.ids;
      return r.project;
    }),
  );
  if (made.length) st().select({ kind: "ops", ids: made });
}

/** Suppress the operations, or unsuppress them if all are suppressed. */
export function toggleSuppress(ids = selectedOps(st())) {
  const p = st().project;
  const ops = ids.map((id) => findOp(p, id)?.op).filter((o) => !!o);
  if (!ops.length) return;
  const suppress = ops.some((o) => o.enabled);
  attempt(() =>
    st().exec(`${suppress ? "Suppress" : "Unsuppress"} ${describe(p, { kind: "ops", ids })}`, (q) =>
      setSuppressed(q, ids, suppress),
    ),
  );
}

/** Generate the setup of these operations, regenerating them even if cached. */
export function generateOps(ids: number[]) {
  const f = ids.length ? findOp(st().project, ids[0]) : null;
  void generate(f ? { setup: f.setup, force: ids } : {});
}

export function postSetup(setup: number) {
  void post({ setup, generateFirst: true });
}

export function addSetupFrom(from: number) {
  let index = -1;
  attempt(() =>
    st().exec("Add setup", (q) => {
      const r = addSetup(q, from);
      index = r.index;
      return r.project;
    }),
  );
  if (index >= 0) {
    st().select({ kind: "setup", index });
    toast("New setup with the same stock and origin — change what differs in the inspector");
  }
}

export function rename(sel: Selection, name: string) {
  const p = st().project;
  attempt(() => {
    if (sel.kind === "ops") st().exec(`Rename ${describe(p, sel)}`, (q) => renameOp(q, sel.ids[0], name));
    else if (sel.kind === "tool") st().exec(`Rename ${describe(p, sel)}`, (q) => renameTool(q, sel.id, name));
    else if (sel.kind === "setup") st().exec(`Rename ${describe(p, sel)}`, (q) => renameSetup(q, sel.index, name));
  });
}

/** Move operations by drag and drop: into `setup`, before index `before`. */
export function dropOps(ids: number[], setup: number, before: number) {
  const p = st().project;
  attempt(() =>
    st().exec(`Move ${describe(p, { kind: "ops", ids })}`, (q) => moveOps(q, ids, setup, before), { kind: "ops", ids }),
  );
}

export function undo() {
  const l = st().undo();
  toast(l ? `Undid: ${l}` : "Nothing to undo");
}

export function redo() {
  const l = st().redo();
  toast(l ? `Redid: ${l}` : "Nothing to redo");
}
