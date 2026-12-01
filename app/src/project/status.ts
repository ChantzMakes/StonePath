// Operation status (M2 redesign plan §2). Derived, never stored by hand: an
// operation is up to date when what it reads is the same as when it was last
// generated. What it reads matches the generator's cache key
// (app/src-tauri/src/jobs.rs `input_hash`): the operation, its tool, the
// profiles it references, the units and its setup without the operations
// (stock, WCS, post and model placement);
// rest machining also reads the operations before it and every tool and
// profile. So editing a stepdown marks only that operation, and editing a
// tool marks only the operations using it. Undo brings the old status back.
//
// A model selection that "Replace model…" could not find again (its
// `missing` message) makes the operation Error at once: there is nothing to
// generate it from until the user reselects (step 4).

import type { Issue, Operation, Project, Setup } from "../model";
import type { Status } from "../ui/components";

export type OpStatus = "UpToDate" | "NeedsRegen" | "Generating" | "Warning" | "Error" | "Suppressed";

/** Result of an operation's last generation, against its inputs then. */
export interface GenRecord {
  fp: string;
  result: "UpToDate" | "Warning" | "Error";
}

const setupInputs = (s: Setup) => ({
  name: s.name,
  wcs: s.wcs_origin,
  point: s.wcs_point ?? null,
  stock: s.stock,
  post: s.post,
  placement: s.placement ?? null,
});

/** Everything operation `op` of `setup` reads, as a string. */
export function opFingerprint(p: Project, setup: Setup, op: Operation): string {
  const tool = p.tools.find((t) => t.id === op.tool_id) ?? null;
  const refs = p.geometry.filter((g) => op.geometry_refs.includes(g.id));
  const parts: unknown[] = [op, tool, refs, p.units, setupInputs(setup)];
  if ("rest_machining" in op && op.rest_machining) {
    const i = setup.operations.indexOf(op);
    parts.push(setup.operations.slice(0, i), p.tools, p.geometry);
  }
  return JSON.stringify(parts);
}

/** Everything the posted program and its messages depend on. */
export function outputFingerprint(p: Project, setupIndex: number): string {
  return JSON.stringify([p.units, p.tools, p.geometry, p.machine ?? null, p.setups[setupIndex] ?? null]);
}

/** Why an operation can't be generated as it stands, if it can't. */
export function opProblem(op: Operation): string | null {
  return op.model_refs?.find((r) => r.missing)?.missing ?? null;
}

export function opStatus(
  p: Project,
  setup: Setup,
  op: Operation,
  gen: Record<number, GenRecord>,
  generating: ReadonlySet<number>,
): OpStatus {
  if (!op.enabled) return "Suppressed";
  const id = op.id ?? 0;
  if (generating.has(id)) return "Generating";
  if (opProblem(op)) return "Error";
  const g = gen[id];
  return g && g.fp === opFingerprint(p, setup, op) ? g.result : "NeedsRegen";
}

/** Status of every operation of the project, by id. */
export function allStatuses(
  p: Project,
  gen: Record<number, GenRecord>,
  generating: ReadonlySet<number>,
): Record<number, OpStatus> {
  const out: Record<number, OpStatus> = {};
  for (const s of p.setups) for (const op of s.operations) out[op.id ?? 0] = opStatus(p, s, op, gen, generating);
  return out;
}

/** How a status looks: badge state, word and tooltip. Colour never alone. */
export const STATUS_VIEW: Record<OpStatus, { badge: Status; word: string; tip: string }> = {
  UpToDate: { badge: "run", word: "Up to date", tip: "Toolpath matches the current settings" },
  NeedsRegen: { badge: "hold", word: "Needs regenerating", tip: "Settings changed since this toolpath was generated" },
  Generating: { badge: "idle", word: "Generating", tip: "Toolpath is being generated" },
  Warning: { badge: "hold", word: "Warning", tip: "Generated with warnings: see Messages" },
  Error: { badge: "alarm", word: "Error", tip: "Could not be generated or failed a check: see Messages" },
  Suppressed: { badge: "offline", word: "Suppressed", tip: "Left out of generation and the G-code" },
};

/** Result for an operation from its job report and validation issues. */
export function resultOf(report: "ok" | "warning" | "error", issues: Issue[], id: number): GenRecord["result"] {
  if (report === "error" || issues.some((i) => i.op_id === id && i.severity === "Error")) return "Error";
  if (report === "warning" || issues.some((i) => i.op_id === id)) return "Warning";
  return "UpToDate";
}
