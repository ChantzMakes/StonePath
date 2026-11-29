import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  contourFormLimitations,
  contourFromValues,
  contourToValues,
  defaultContourValues,
  geometryBBox,
  newProject,
  setupFromValues,
  setupToValues,
  stockAround,
  toolFromValues,
  toolToValues,
  wcsOrigin,
  type ContourValues,
  type Project,
} from "./model";

const fixture = (name: string) =>
  readFileSync(new URL(`../../stonepath-core/tests/fixtures/${name}`, import.meta.url), "utf8");

const golden: Project = JSON.parse(fixture("m1_plate.stonepath.json"));

describe("form values → Rust schema", () => {
  it("rebuilds the M1 plate project exactly from what the forms collect", () => {
    const p = newProject();
    p.geometry = golden.geometry;
    p.tools.push(
      toolFromValues(1, {
        number: 1,
        name: "6 mm flat endmill (PLACEHOLDER feeds - set your own)",
        kind: "FlatEndmill",
        point_angle: NaN,
        angle: NaN,
        tip_dia: NaN,
        diameter: 6,
        flute_length: 20,
        stickout: 30,
        rpm: 10000,
        cut: 300,
        plunge: 100,
        ramp: 150,
      }),
    );
    // "Fit stock to geometry" with a 5 mm margin, 8 mm thick, top at the drawing.
    const stock = stockAround(geometryBBox(p.geometry)!, 5, 8, 0);
    const s = setupFromValues({
      name: "Setup 1",
      wcs_origin: "StockTopFrontLeft",
      size_x: stock.size.x,
      size_y: stock.size.y,
      thickness: 8,
      min_x: stock.min_corner.x,
      min_y: stock.min_corner.y,
      top_above: 0,
      decimals: 3,
    });
    expect(s.post).toEqual({ kind: "Grbl", decimals: 3, line_numbers: false });
    // The post choice and spin-up pause round-trip through the form values.
    const ss = setupFromValues({ ...setupToValues(s), post_kind: "StoneSender", spin_up_secs: 4 });
    expect(ss.post).toEqual({ kind: "StoneSender", decimals: 3, line_numbers: false, spin_up_secs: 4 });
    expect(setupToValues(ss)).toMatchObject({ post_kind: "StoneSender", spin_up_secs: 4 });
    expect(setupFromValues({ ...setupToValues(ss), spin_up_secs: 0 }).post.spin_up_secs).toBeUndefined();
    const common: Omit<ContourValues, "name" | "side" | "lead_size"> = {
      tool_id: 1,
      direction: "Climb",
      depth: 6,
      multiple_depths: true,
      max_stepdown: 2,
      stock_to_leave_wall: 0,
      stock_to_leave_floor: 0,
      finishing_passes: 0,
      finishing_stepover: 0,
      lead: "Arc",
      tabs: false,
      tab_placement: "Count",
      tab_count: NaN,
      tab_spacing: NaN,
      tab_width: NaN,
      tab_height: NaN,
      tab_shape: "Rectangular",
      stay_down_distance: 0,
      clearance: 10,
      retract: 5,
      feed_height: 2,
    };
    s.operations.push(contourFromValues({ ...common, name: "Hole", side: "Inside", lead_size: 1 }, [2]));
    s.operations.push(contourFromValues({ ...common, name: "Outline", side: "Outside", lead_size: 2 }, [1]));
    p.setups.push(s);
    // Compare as JSON values: number formatting (6 vs 6.0) is not semantic.
    expect(p).toEqual(golden);
  });

  it("round-trips tool, setup and contour values", () => {
    const t = golden.tools[0];
    expect(toolFromValues(t.id, toolToValues(t))).toEqual(t);
    const s = golden.setups[0];
    expect(setupFromValues(setupToValues(s), s.operations)).toEqual(s);
    for (const op of s.operations) {
      if (op.type !== "Contour2D") continue;
      expect(contourFromValues(contourToValues(op), op.geometry_refs, op)).toEqual(op);
      expect(contourFormLimitations(op)).toEqual([]);
    }
  });

  it("keeps fields the form does not show when editing", () => {
    const op = structuredClone(golden.setups[0].operations[0]);
    if (op.type !== "Contour2D") throw new Error();
    op.enabled = false;
    op.linking.ramp = { type: "Helix", dia: 3, angle: 2 };
    op.tabs = { placement: { type: "Count", count: 4 }, width: 4, height: 1, shape: "Rectangular" };
    const v = { ...contourToValues(op), depth: 4 };
    const out = contourFromValues(v, [2], op);
    expect(out.enabled).toBe(false);
    expect(out.linking.ramp).toEqual(op.linking.ramp);
    expect(out.tabs).toEqual(op.tabs);
    expect(out.heights.bottom).toEqual({ from: "ModelTop", offset: -4 });
  });

  it("never emits NaN (null in JSON) for fields the form hides", () => {
    const v: ContourValues = {
      ...defaultContourValues("c", 1, "Outside"),
      depth: 3,
      multiple_depths: false,
      lead: "None",
    };
    const op = contourFromValues(v, [1]);
    const nans: string[] = [];
    const walk = (x: unknown, path: string) => {
      if (typeof x === "number" && Number.isNaN(x)) nans.push(path);
      else if (x && typeof x === "object") for (const [k, y] of Object.entries(x)) walk(y, `${path}.${k}`);
    };
    walk(op, "op");
    expect(nans).toEqual([]);
    expect(op.passes.max_stepdown).toBe(0);
    expect(op.passes.finishing_stepover).toBe(0);
    // Editing keeps the hidden value instead of zeroing it.
    const base = contourFromValues({ ...v, multiple_depths: true, max_stepdown: 1.5 }, [1]);
    expect(contourFromValues(v, [1], base).passes.max_stepdown).toBe(1.5);
  });

  it("flags height references the form would reset", () => {
    const op = structuredClone(golden.setups[0].operations[0]);
    if (op.type !== "Contour2D") throw new Error();
    op.heights.bottom = { from: "StockBottom", offset: 0.2 };
    expect(contourFormLimitations(op)).toEqual(["bottom height is measured from StockBottom"]);
  });

  it("new contours have no invented depth, stepdown or lead size", () => {
    const v = defaultContourValues("c", 1, "Outside");
    expect(v.depth).toBeNaN();
    expect(v.max_stepdown).toBeNaN();
    expect(v.lead_size).toBeNaN();
  });

  it("places the WCS like stonepath-core", () => {
    const s = golden.setups[0];
    expect(wcsOrigin(s)).toEqual({ x: -5, y: -5, z: 0 });
    expect(wcsOrigin({ ...s, wcs_origin: "StockTopCenter" })).toEqual({ x: 25, y: 15, z: 0 });
    expect(wcsOrigin({ ...s, wcs_origin: "StockBottomFrontLeft" })).toEqual({ x: -5, y: -5, z: -8 });
  });
});
