// Step 4: model selections on operations, without a backend: chips, how
// picks toggle a selection, what Find features suggests, heights measured
// from the selection, Error for a selection that is gone, and the commands
// that store selections and replace a model.

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { Feature } from "../backend";
import { heightsFromValues, heightsToValues, type GeometryRef, type Operation, type Project } from "../model";
import { replaceModel, setModelRef } from "./commands";
import { chipsOf, describeFeature, nextIds, slotsFor, suggestionsOf, whatOf } from "./modelgeom";
import { OP_KINDS, opFormValues, withDepthFrom } from "./opkinds";
import { opProblem, opStatus } from "./status";

/** The step 4 golden project: the fixture block placed top up, top at Z 0. */
const block = (): Project =>
  JSON.parse(readFileSync(new URL("../../../stonepath-model/tests/fixtures/step4_block.stonepath.json", import.meta.url), "utf8"));
const TOP_AT_0 = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, -20, 1];

const floorRef = (missing?: string): GeometryRef => ({
  model_id: 1,
  model_hash: "abc",
  kind: { type: "FaceArea" },
  ids: [14],
  signatures: [{ normal: { x: 0, y: 0, z: 1 }, size: 280, centroid: { x: 30, y: 25, z: 14 } }],
  loops: [{ points: [], closed: true, island: false }],
  missing: missing ?? null,
});

const holesRef: GeometryRef = {
  model_id: 1,
  model_hash: "abc",
  kind: { type: "Holes" },
  ids: [5, 9],
  holes: [
    { start: { x: 65, y: 12, z: 20 }, axis: { x: 0, y: 0, z: -1 }, length: 20, radius: 4, open_start: true, open_end: true, approximate: false },
    { start: { x: 65, y: 38, z: 20 }, axis: { x: 0, y: 0, z: -1 }, length: 12, radius: 4, open_start: true, open_end: false, approximate: true },
  ],
};

describe("chips", () => {
  it("name a face with its height in the setup, minus sign and all", () => {
    expect(chipsOf(floorRef(), TOP_AT_0)).toEqual([{ id: 14, label: "Face 14 · Z −6.000 mm" }]);
  });

  it("give each hole its diameter, through or blind, and depth range", () => {
    const c = chipsOf(holesRef, TOP_AT_0);
    expect(c.map((x) => x.label)).toEqual([
      "Hole Ø8.000 · through · Z 0.000 mm to −20.000",
      "Hole Ø8.000 · blind · Z 0.000 mm to −12.000",
    ]);
    expect(c[1].approximate).toBe(true);
  });

  it("show a silhouette and a section as one chip each", () => {
    const sil: GeometryRef = { model_id: 1, model_hash: "a", kind: { type: "Silhouette" }, loops: [{ points: [], closed: true, island: false }] };
    expect(chipsOf(sil, TOP_AT_0)).toEqual([{ id: null, label: "Silhouette · 1 outline" }]);
    const sec: GeometryRef = { model_id: 1, model_hash: "a", kind: { type: "Section", z: -7 } };
    expect(chipsOf(sec, TOP_AT_0)[0].label).toBe("Section at Z −7.000 mm");
  });
});

describe("picking into a slot", () => {
  const none = { add: false, remove: false };
  it("toggles with a plain click, adds with Shift and removes with Ctrl", () => {
    expect(nextIds([], [3], none)).toEqual([3]);
    expect(nextIds([3], [3], none)).toEqual([]);
    expect(nextIds([3], [4], none)).toEqual([3, 4]);
    expect(nextIds([3], [3], { add: true, remove: false })).toEqual([3]);
    expect(nextIds([3, 4], [4], { add: false, remove: true })).toEqual([3]);
  });

  it("takes or drops a picked chain of edges as a whole", () => {
    expect(nextIds([1], [1, 2, 3], none)).toEqual([1, 2, 3]);
    expect(nextIds([1, 2, 3], [1, 2, 3], none)).toEqual([]);
  });

  it("offers each operation type the selections it can use", () => {
    expect(slotsFor("Pocket2D").map((s) => s.kind)).toEqual(["FaceArea", "Section"]);
    expect(slotsFor("Contour2D").map((s) => s.kind)).toEqual(["FaceOutline", "EdgeChain", "Silhouette", "Section"]);
    expect(slotsFor("Drill").map((s) => s.kind)).toEqual(["Holes"]);
    expect(slotsFor("Face")).toEqual([]);
    // Slots that pick limit the view to what they take.
    expect(slotsFor("Drill")[0].filter).toBe("faces");
    expect(slotsFor("Trace")[0].filter).toBe("loops");
  });
});

describe("find features", () => {
  const stepped: Feature = {
    type: "Pocket",
    floors: [
      { face: 18, z: -5, area: 920 },
      { face: 12, z: -10, area: 280 },
    ],
  };
  const holes: Feature = { type: "Holes", diameter: 8, ids: [5, 9], through: 2, top: 0, bottom: -20, approximate: false };

  it("describes the stepped pocket, the holes and the outline", () => {
    expect(describeFeature(stepped)).toBe("Stepped pocket, 2 floors: Z −5.000 mm, Z −10.000 mm");
    expect(describeFeature(holes)).toBe("2 holes Ø8.000 mm (2 through), Z 0.000 mm to −20.000");
    expect(describeFeature({ type: "Outline", loops: 1 })).toBe("Outline from above, 1 closed loop");
  });

  it("suggests a pocket per floor measured from it, a drill to the hole bottoms and a contour on the outline", () => {
    const p = suggestionsOf(stepped);
    expect(p.map((s) => [s.type, s.ids, s.depthFrom])).toEqual([
      ["Pocket2D", [18], "Selection"],
      ["Pocket2D", [12], "Selection"],
    ]);
    expect(suggestionsOf(holes)[0]).toMatchObject({ type: "Drill", kind: { type: "Holes" }, ids: [5, 9], depthFrom: "HoleBottom" });
    expect(suggestionsOf({ type: "Outline", loops: 1 })[0]).toMatchObject({ type: "Contour2D", kind: { type: "Silhouette" }, depthFrom: "ModelBottom" });
  });
});

describe("heights from the model", () => {
  it("measure the bottom from the selected face, model bottom or hole", () => {
    const v = { depth: NaN, clearance: 10, retract: 5, feed_height: 2, depth_from: "Selection", depth_below: 0 };
    const h = heightsFromValues(v);
    expect(h.bottom).toEqual({ from: "Selection", offset: 0 });
    expect(heightsFromValues({ ...v, depth_from: "HoleBottom", depth_below: 0.5 }).bottom).toEqual({ from: "HoleBottom", offset: -0.5 });
    expect(heightsToValues(h)).toMatchObject({ depth_from: "Selection", depth_below: 0 });
    // Depth below the model top reads and writes as before.
    const top = heightsFromValues({ depth: 3, clearance: 10, retract: 5, feed_height: 2 });
    expect(top.bottom).toEqual({ from: "ModelTop", offset: -3 });
    expect(heightsToValues(top)).toEqual({ depth: 3, clearance: 10, retract: 5, feed_height: 2 });
  });

  it("forms offer Bottom from once a model is imported, holes only for Drill and Bore", () => {
    const p = block();
    const pocket = OP_KINDS.Pocket2D.specs(p);
    const i = pocket.findIndex((s) => s.key === "depth_from");
    expect(pocket[i + 1].key).toBe("depth");
    expect(pocket[i + 2].key).toBe("depth_below");
    const opts = (specs: typeof pocket) => (specs.find((s) => s.key === "depth_from") as { options: [string, string][] }).options.map((o) => o[0]);
    expect(opts(pocket)).toEqual(["ModelTop", "Selection", "ModelBottom"]);
    expect(opts(OP_KINDS.Drill.specs(p))).toContain("HoleBottom");
    // Depth below the model top shows only when measuring from the model top.
    const depth = pocket[i + 1] as { when?: (r: Record<string, string | boolean>) => boolean };
    expect(depth.when!({ depth_from: "ModelTop" })).toBe(true);
    expect(depth.when!({ depth_from: "Selection" })).toBe(false);
    // Without a model the form is as it was.
    const plain = { ...p, models: undefined, setups: [{ ...p.setups[0], operations: [] }] };
    expect(withDepthFrom(OP_KINDS.Pocket2D.specs(plain), plain, false).some((s) => s.key === "depth_from")).toBe(false);
  });

  it("editing an operation in its form keeps its model selections", () => {
    const p = block();
    const op = { ...p.setups[0].operations[0], model_refs: [floorRef()] } as Operation;
    const k = OP_KINDS.Pocket2D;
    const v = opFormValues({ ...(k.toValues(op) as Record<string, string | number | boolean>), stepover: 2 });
    expect(k.build(v, [], op).model_refs).toEqual([floorRef()]);
  });
});

describe("a selection that is gone", () => {
  it("makes its operation Error with the message, before anything is generated", () => {
    const p = block();
    const msg = "Pocket floor no longer found in bracket.step. Reselect the face.";
    const op = { ...p.setups[0].operations[0], id: 1, model_refs: [floorRef(msg)] } as Operation;
    expect(opProblem(op)).toBe(msg);
    expect(opStatus(p, p.setups[0], op, {}, new Set())).toBe("Error");
    // Suppressed still wins: it isn't generated anyway.
    expect(opStatus(p, p.setups[0], { ...op, enabled: false }, {}, new Set())).toBe("Suppressed");
    expect(opStatus(p, p.setups[0], { ...op, model_refs: [floorRef()] }, {}, new Set())).toBe("NeedsRegen");
  });

  it("is named by what it was", () => {
    const op = block().setups[0].operations[0];
    expect(whatOf(op, floorRef())).toBe("Pocket floor");
    expect(whatOf({ ...op, type: "Drill" } as Operation, holesRef)).toBe("Drill hole");
  });
});

describe("commands", () => {
  it("store one selection per kind and clear it", () => {
    const p = block();
    p.setups[0].operations.forEach((o, i) => (o.id = i + 1));
    const a = setModelRef(p, 1, "FaceArea", floorRef());
    expect(a.setups[0].operations[0].model_refs).toEqual([floorRef()]);
    const b = setModelRef(a, 1, "FaceArea", { ...floorRef(), ids: [15] });
    expect(b.setups[0].operations[0].model_refs?.map((r) => r.ids)).toEqual([[15]]);
    const c = setModelRef(b, 1, "FaceArea", null);
    expect(c.setups[0].operations[0].model_refs).toBeUndefined();
    expect(p.setups[0].operations[0].model_refs).toBeUndefined();
  });

  it("replace a model, its placement and its selections in one edit", () => {
    const p = block();
    p.setups[0].operations.forEach((o, i) => (o.id = i + 1));
    const q = setModelRef(p, 1, "FaceArea", floorRef());
    const pl = { ...q.setups[0].placement!, model_box: { min: { x: 0, y: 0, z: -21 }, max: { x: 80, y: 50, z: 0 } } };
    const stock = { size: { x: 90, y: 60, z: 21 }, min_corner: { x: -5, y: -5, z: -21 } };
    const gone = floorRef("Pocket floor no longer found in v2.step. Reselect the face.");
    const r = replaceModel(
      q,
      1,
      { name: "v2.step", path: "v2.step", hash: "new", kind: "Brep", units: "mm", units_assumed: false, bbox: q.models![0].bbox },
      { 0: { placement: pl, stock } },
      { 1: [gone] },
    );
    expect(r.models![0]).toMatchObject({ id: 1, name: "v2.step", hash: "new", visible: true });
    expect(r.setups[0].placement!.model_box.min.z).toBe(-21);
    expect(r.setups[0].stock).toEqual(stock);
    expect(r.setups[0].operations[0].model_refs).toEqual([gone]);
    expect(q.models![0].name).toBe("block.step");
  });
});
