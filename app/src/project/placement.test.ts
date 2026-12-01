import { describe, expect, it } from "vitest";
import type { Box3, Project, Setup } from "../model";
import { wcsOrigin } from "../model";
import { addModel, modelUsers, removeModel, setPlacement } from "./commands";
import { applyTransform, corners, makePlacement, place, stockFor, stockModeError } from "./placement";
import { useProject } from "./store";

// The step 3 fixture block: 80 × 50 × 20, modelled with its bottom at Z 0.
const BOX: Box3 = { min: { x: 0, y: 0, z: 0 }, max: { x: 80, y: 50, z: 20 } };

const setup = (): Setup => ({
  name: "Setup 1",
  stock: { size: { x: 1, y: 1, z: 1 }, min_corner: { x: 0, y: 0, z: -1 } },
  wcs_origin: "StockTopFrontLeft",
  post: { kind: "Grbl", decimals: 3, spin_up_secs: 0 },
  operations: [],
} as unknown as Setup);

const project = (): Project =>
  ({
    units: "Mm",
    geometry: [],
    tools: [],
    setups: [setup()],
  }) as unknown as Project;

const MODEL = { name: "block.step", path: "block.step", hash: "0", kind: "Brep" as const, units: "mm", units_assumed: false, bbox: BOX, visible: true };

describe("placement", () => {
  it("keeps X and Y and puts the top at Z 0 when +Z is up", () => {
    const { transform, model_box } = place({ type: "Axis", up: "PosZ" }, corners(BOX));
    expect(model_box).toEqual({ min: { x: 0, y: 0, z: -20 }, max: { x: 80, y: 50, z: 0 } });
    expect(applyTransform(transform, { x: 10, y: 20, z: 20 })).toEqual({ x: 10, y: 20, z: 0 });
  });

  it("turns the chosen axis up", () => {
    const { transform, model_box } = place({ type: "Axis", up: "PosY" }, corners(BOX));
    // +Y now points up: the model is 50 tall.
    expect(model_box.max.z - model_box.min.z).toBeCloseTo(50, 9);
    const up = applyTransform(transform, { x: 0, y: 1, z: 0 });
    const o = applyTransform(transform, { x: 0, y: 0, z: 0 });
    expect(up.z - o.z).toBeCloseTo(1, 9);
  });

  it("puts a picked face's outward normal on +Z", () => {
    // The front face (normal −Y) on top.
    const n = { x: 0, y: -1, z: 0 };
    const { transform, model_box } = place({ type: "Face", face: 2, normal: n }, corners(BOX));
    const a = applyTransform(transform, { x: 0, y: 0, z: 0 });
    const b = applyTransform(transform, n);
    expect(b.z - a.z).toBeCloseTo(1, 9);
    expect(model_box.max.z).toBe(0);
    expect(model_box.max.z - model_box.min.z).toBeCloseTo(50, 9);
  });

  it("an upside-down part flips the same as NegZ", () => {
    const f = place({ type: "Face", face: 0, normal: { x: 0, y: 0, z: -1 } }, corners(BOX));
    const a = place({ type: "Axis", up: "NegZ" }, corners(BOX));
    expect(f).toEqual(a);
  });

  it("builds relative and fixed stock around the placed model", () => {
    const placed = place({ type: "Axis", up: "PosZ" }, corners(BOX)).model_box;
    expect(stockFor(placed, { type: "Relative", side: 2, top: 1, bottom: 3 })).toEqual({
      size: { x: 84, y: 54, z: 24 },
      min_corner: { x: -2, y: -2, z: -23 },
    });
    expect(stockFor(placed, { type: "Fixed", size: { x: 100, y: 60, z: 25 }, offset: { x: 10, y: 5, z: 2 } })).toEqual({
      size: { x: 100, y: 60, z: 25 },
      min_corner: { x: -10, y: -5, z: -22 },
    });
  });

  it("refuses stock that doesn't hold the model", () => {
    const placed = place({ type: "Axis", up: "PosZ" }, corners(BOX)).model_box;
    expect(stockModeError(placed, { type: "Relative", side: -1, top: 0, bottom: 0 })).toMatch(/negative/);
    expect(stockModeError(placed, { type: "Fixed", size: { x: 79, y: 60, z: 25 }, offset: { x: 0, y: 0, z: 0 } })).toMatch(/along X/);
    expect(stockModeError(placed, { type: "Relative", side: NaN, top: 0, bottom: 0 })).toMatch(/Enter/);
    expect(() => makePlacement(1, { type: "Axis", up: "PosZ" }, { type: "Relative", side: -1, top: 0, bottom: 0 }, corners(BOX))).toThrow();
  });
});

describe("model commands", () => {
  it("adds, places and removes a model; WCS on the model follows it", () => {
    const { project: p1, id } = addModel(project(), MODEL);
    expect(p1.models).toHaveLength(1);
    const r = makePlacement(id, { type: "Axis", up: "PosZ" }, { type: "Relative", side: 5, top: 1, bottom: 0 }, corners(BOX));
    let p2 = setPlacement(p1, 0, r.placement, r.stock);
    p2.setups[0].wcs_origin = "ModelTopCenter";
    expect(wcsOrigin(p2.setups[0])).toEqual({ x: 40, y: 25, z: 0 });
    expect(p2.setups[0].stock.size).toEqual({ x: 90, y: 60, z: 21 });
    expect(modelUsers(p2, id)).toHaveLength(1);
    expect(() => removeModel(p2, id)).toThrow(/Setup 1/);
    p2 = setPlacement(p2, 0, null);
    expect(p2.setups[0].placement).toBeUndefined();
    expect(p2.setups[0].wcs_origin).toBe("StockTopFrontLeft");
    expect(removeModel(p2, id).models).toBeUndefined();
  });

  it("placing with a picked top face is one command that undoes cleanly", () => {
    const S = () => useProject.getState();
    const { project: p1, id } = addModel(project(), MODEL);
    S().load(p1, null);
    const before = JSON.stringify(S().project);
    const r = makePlacement(id, { type: "Face", face: 2, normal: { x: 0, y: -1, z: 0 } }, { type: "Relative", side: 0, top: 0, bottom: 0 }, corners(BOX));
    S().exec("face on top", (q) => setPlacement(q, 0, r.placement, r.stock));
    expect(S().project.setups[0].stock.size.z).toBeCloseTo(50, 9);
    S().undo();
    expect(JSON.stringify(S().project)).toBe(before);
  });
});
