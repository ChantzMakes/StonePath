import { readFileSync } from "node:fs";
import { beforeEach, describe, expect, it } from "vitest";
import type { Operation, Project } from "../model";
import { toolFromValues, toolToValues } from "../model";
import {
  addOp,
  addSetup,
  addTool,
  deleteOps,
  duplicateOps,
  editOp,
  editSetup,
  editTool,
  findOp,
  moveOps,
  renameOp,
  renameSetup,
  renameTool,
  setGeometryRefs,
  setSuppressed,
} from "./commands";
import { OP_KINDS } from "./opkinds";
import { statuses, useProject, freshOutput, postBlocked } from "./store";
import type { JobReport } from "../backend";

const fixture = (name: string): Project =>
  JSON.parse(readFileSync(new URL(`../../../stonepath-core/tests/fixtures/${name}`, import.meta.url), "utf8"));

const S = () => useProject.getState();
const ser = () => JSON.stringify(S().project);
const ops = () => S().project.setups.flatMap((s) => s.operations);
const opIds = () => ops().map((o) => o.id!);

/** Pretend every enabled operation of setup 0 was generated just now. */
function generatedAll() {
  const p = S().project;
  const report: JobReport = {
    ops: p.setups[0].operations.filter((o) => o.enabled).map((o) => ({ op_id: o.id!, status: "ok", cached: false })),
    issues: [],
    gcode: "G0\n",
    estimate: null as never,
  };
  S().finishJob(p, 0, report, null);
}

function withStepdown(op: Operation, v: number): Operation {
  return { ...op, passes: { ...op.passes, max_stepdown: v } };
}

beforeEach(() => S().load(fixture("m3_part.stonepath.json"), "m3_part.stonepath.json"));

describe("project store", () => {
  it("numbers operations on load", () => {
    const ids = opIds();
    expect(ids.every((i) => i > 0)).toBe(true);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("undoes and redoes 20 mixed edits exactly", () => {
    const original = ser();
    const [a, b, c] = opIds();
    const pocket = OP_KINDS.Pocket2D.build(
      OP_KINDS.Pocket2D.initial(9, S().project.tools[0].id, [], S().project) as never,
      [S().project.geometry[0].id],
    );
    const t0 = S().project.tools[0];
    const edits: [string, (p: Project) => Project][] = [
      ["rename op", (p) => renameOp(p, a, "Roughing")],
      ["stepdown", (p) => editOp(p, b, withStepdown(findOp(p, b)!.op, 0.75))],
      ["add op", (p) => addOp(p, 0, pocket).project],
      ["reorder", (p) => moveOps(p, [c], 0, 0)],
      ["suppress", (p) => setSuppressed(p, [a], true)],
      ["duplicate", (p) => duplicateOps(p, [b]).project],
      ["tool feed", (p) => editTool(p, toolFromValues(t0.id, { ...toolToValues(t0), cut: 1234 }, t0))],
      ["rename tool", (p) => renameTool(p, t0.id, "Big flat")],
      ["add tool", (p) => addTool(p, toolFromValues(99, { ...toolToValues(t0), number: 42 }))],
      ["add setup", (p) => addSetup(p, 0).project],
      ["rename setup", (p) => renameSetup(p, 1, "Flip")],
      ["move to setup 2", (p) => moveOps(p, [a], 1, 0)],
      ["edit stock", (p) => editSetup(p, 0, { ...p.setups[0], stock: { ...p.setups[0].stock, size: { ...p.setups[0].stock.size, z: 9 } } })],
      ["refs", (p) => setGeometryRefs(p, b, [p.geometry[1].id])],
      ["unsuppress", (p) => setSuppressed(p, [a], false)],
      ["delete op", (p) => deleteOps(p, [c])],
      ["rename again", (p) => renameOp(p, b, "Finish")],
      ["move back", (p) => moveOps(p, [a], 0, 1)],
      ["post decimals", (p) => editSetup(p, 0, { ...p.setups[0], post: { ...p.setups[0].post, decimals: 4 } })],
      ["stepdown again", (p) => editOp(p, b, withStepdown(findOp(p, b)!.op, 1.5))],
    ];
    expect(edits.length).toBe(20);
    for (const [label, e] of edits) S().exec(label, e);
    expect(S().undoStack.length).toBe(20);
    const final = ser();
    expect(final).not.toBe(original);
    expect(S().dirty).toBe(true);

    for (let i = 0; i < 20; i++) expect(S().undo()).toBe(edits[19 - i][0]);
    expect(ser()).toBe(original);
    expect(S().dirty).toBe(false);
    expect(S().undo()).toBeNull();

    for (let i = 0; i < 20; i++) S().redo();
    expect(ser()).toBe(final);
    // A new edit after undo drops the redo stack.
    S().undo();
    S().exec("rename", (p) => renameOp(p, b, "Other"));
    expect(S().redoStack.length).toBe(0);
  });

  it("an edit that fails leaves the project and history unchanged", () => {
    const before = ser();
    const used = S().project.tools[0].id;
    expect(() => S().exec("delete tool", (p) => editTool(p, { ...p.tools[0], number: p.tools[1]?.number ?? -1 }))).toThrow(
      /already exists/,
    );
    expect(ser()).toBe(before);
    expect(S().undoStack.length).toBe(0);
    expect(used).toBeGreaterThan(0);
  });

  it("editing a stepdown marks only that operation", () => {
    generatedAll();
    const st0 = statuses(S());
    const ids = opIds();
    expect(ids.every((i) => st0[i] === "UpToDate" || st0[i] === "Suppressed")).toBe(true);
    const target = ids[1];
    S().exec("stepdown", (p) => editOp(p, target, withStepdown(findOp(p, target)!.op, 0.3)));
    const st = statuses(S());
    for (const i of ids) expect(st[i]).toBe(i === target ? "NeedsRegen" : st0[i]);
    // Undo brings the old status back.
    S().undo();
    expect(statuses(S())).toEqual(st0);
  });

  it("editing a tool marks every operation using it, and no other", () => {
    generatedAll();
    const p = S().project;
    const tool = p.tools.find((t) => ops().some((o) => o.tool_id === t.id))!;
    const users = ops().filter((o) => o.tool_id === tool.id && o.enabled).map((o) => o.id!);
    const others = ops().filter((o) => o.tool_id !== tool.id && o.enabled).map((o) => o.id!);
    expect(others.length).toBeGreaterThan(0);
    S().exec("feed", (q) => editTool(q, { ...tool, feeds: { ...tool.feeds, cut: tool.feeds.cut + 100 } }));
    const st = statuses(S());
    for (const i of users) expect(st[i]).toBe("NeedsRegen");
    for (const i of others) expect(st[i]).toBe("UpToDate");
  });

  it("suppressed operations say so, and output goes stale on edits", () => {
    generatedAll();
    expect(freshOutput(S())).not.toBeNull();
    expect(postBlocked(S())).toBeNull();
    const id = opIds()[0];
    S().exec("suppress", (p) => setSuppressed(p, [id], true));
    expect(statuses(S())[id]).toBe("Suppressed");
    expect(freshOutput(S())).toBeNull();
    expect(postBlocked(S())).toMatch(/generate again/);
    S().undo();
    expect(postBlocked(S())).toBeNull();
  });

  it("saving clears the unsaved mark until the next edit", () => {
    S().exec("rename", (p) => renameOp(p, opIds()[0], "X"));
    expect(S().dirty).toBe(true);
    S().markSaved("x.stonepath.json");
    expect(S().dirty).toBe(false);
    S().undo();
    expect(S().dirty).toBe(true);
  });

  it("selection follows undo and drops deleted items", () => {
    const id = opIds()[0];
    S().select({ kind: "ops", ids: [id] });
    S().exec("delete", (p) => deleteOps(p, [id]), { kind: "none" });
    expect(S().selection).toEqual({ kind: "none" });
    S().undo();
    expect(S().selection).toEqual({ kind: "ops", ids: [id] });
  });
});

describe("project commands", () => {
  it("moves operations within and across setups", () => {
    const [a, b, c] = opIds();
    S().exec("move", (p) => moveOps(p, [c], 0, 0));
    expect(opIds().slice(0, 3)).toEqual([c, a, b]);
    S().exec("move", (p) => moveOps(p, [c], 0, 3));
    expect(opIds().slice(0, 3)).toEqual([a, b, c]);
    S().exec("setup", (p) => addSetup(p, 0).project);
    S().exec("move", (p) => moveOps(p, [a, b], 1, 0));
    expect(S().project.setups[1].operations.map((o) => o.id)).toEqual([a, b]);
    expect(S().project.setups[0].operations.some((o) => o.id === a)).toBe(false);
  });

  it("duplicates with new ids and copy names", () => {
    const [a] = opIds();
    const n = ops().length;
    S().exec("dup", (p) => duplicateOps(p, [a]).project);
    expect(ops().length).toBe(n + 1);
    const copy = ops()[1];
    expect(copy.name).toMatch(/\(copy\)$/);
    expect(copy.id).not.toBe(a);
    expect(new Set(opIds()).size).toBe(n + 1);
  });
});

describe("new operation", () => {
  it("opens a form and adds nothing until the form is complete", async () => {
    const { newOperation, addOperation } = await import("./actions");
    const before = ser();
    S().setPicked([S().project.geometry[0].id]);
    newOperation("Pocket2D", 0);
    expect(S().selection).toEqual({ kind: "newop", type: "Pocket2D", setup: 0, after: undefined });
    expect(ser()).toBe(before);
    expect(S().undoStack.length).toBe(0);

    const k = OP_KINDS.Pocket2D;
    const v = { ...(k.initial(9, S().project.tools[0].id, [], S().project) as object), depth: 3, max_stepdown: 1, stepover: 2.5, ramp_size: 4, ramp_angle: 3, min_ramp_dia: 1 };
    expect(addOperation("Pocket2D", 0, undefined, v as never)).toBeNull();
    const op = ops().at(-1)!;
    expect(S().selection).toEqual({ kind: "ops", ids: [op.id] });
    expect(op.geometry_refs).toEqual([S().project.geometry[0].id]);
    // Every number is set: nothing serialises to null.
    expect(JSON.stringify(op)).not.toContain("null");
    expect(S().undo()).toBe("New 2D Pocket");
    expect(ser()).toBe(before);
  });

  it("a cross-field error keeps the form open", async () => {
    const { addOperation } = await import("./actions");
    const k = OP_KINDS.Pocket2D;
    const v = { ...(k.initial(9, S().project.tools[0].id, [], S().project) as object), depth: 3, max_stepdown: 1, stepover: 99, ramp_size: 4, ramp_angle: 3, min_ramp_dia: 1 };
    const before = ser();
    expect(addOperation("Pocket2D", 0, undefined, v as never)).toMatch(/tool diameter/i);
    expect(ser()).toBe(before);
  });
});
