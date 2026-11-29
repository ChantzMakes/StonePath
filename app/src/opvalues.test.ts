import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  contourFromValues,
  contourToValues,
  defaultContourValues,
  newProject,
  setupFromValues,
  toolFromValues,
  toolToValues,
  type Operation,
  type Project,
} from "./model";
import {
  defaultDrillValues,
  defaultFaceValues,
  defaultPocketValues,
  drillFromValues,
  drillToValues,
  faceFromValues,
  faceToValues,
  pocketFromValues,
  pocketToValues,
} from "./opvalues";

const fixture = (name: string) =>
  readFileSync(new URL(`../../stonepath-core/tests/fixtures/${name}`, import.meta.url), "utf8");

const m3: Project = JSON.parse(fixture("m3_part.stonepath.json"));
const heights = { clearance: 10, retract: 5, feed_height: 2 };

function nans(x: unknown, path = "op", out: string[] = []): string[] {
  if (typeof x === "number" && Number.isNaN(x)) out.push(path);
  else if (x && typeof x === "object") for (const [k, y] of Object.entries(x)) nans(y, `${path}.${k}`, out);
  return out;
}

describe("M3 op forms → Rust schema", () => {
  it("rebuilds the M3 part project exactly from what the forms collect", () => {
    const p = newProject();
    p.geometry = m3.geometry;
    const feeds = (rpm: number, cut: number, plunge: number, ramp: number) => ({ rpm, cut, plunge, ramp });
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
        ...feeds(10000, 300, 100, 150),
      }),
      toolFromValues(2, {
        number: 2,
        name: "5 mm drill (PLACEHOLDER feeds - set your own)",
        kind: "Drill",
        point_angle: 118,
        angle: NaN,
        tip_dia: NaN,
        diameter: 5,
        flute_length: 20,
        stickout: 30,
        ...feeds(3000, 100, 60, 60),
      }),
    );
    const s = setupFromValues({
      name: "Setup 1",
      wcs_origin: "StockTopFrontLeft",
      size_x: 120,
      size_y: 90,
      thickness: 10.5,
      min_x: -10,
      min_y: -10,
      top_above: 0.5,
      decimals: 3,
    });
    s.operations.push(
      faceFromValues({
        ...defaultFaceValues("Face top", 1),
        ...heights,
        stepover: 4,
        overhang: 4,
      }),
      pocketFromValues(
        {
          ...defaultPocketValues("Pocket", 1),
          ...heights,
          depth: 4,
          max_stepdown: 2,
          stepover: 2.4,
          finishing_passes: 1,
          finishing_stepover: 0.3,
          ramp: "Helix",
          ramp_size: 4,
          ramp_angle: 3,
          min_ramp_dia: 1,
          stay_down_distance: 10,
          lead: "Arc",
          lead_size: 1,
        },
        [2, 3],
      ),
      drillFromValues(
        {
          ...defaultDrillValues("Holes", 2),
          ...heights,
          depth: 10,
          cycle: "Peck",
          q: 3,
          use_filter: true,
          filter_min: 4.9,
          filter_max: 5.1,
        },
        [4, 5, 6, 7, 3],
      ),
      contourFromValues(
        {
          ...defaultContourValues("Outline", 1, "Outside"),
          ...heights,
          depth: 10,
          multiple_depths: true,
          max_stepdown: 2.5,
          lead: "Arc",
          lead_size: 2,
          tabs: true,
          tab_placement: "Count",
          tab_count: 4,
          tab_width: 4,
          tab_height: 2,
          tab_shape: "Rectangular",
        },
        [1],
      ),
    );
    p.setups.push(s);
    expect(nans(p)).toEqual([]);
    expect(p).toEqual(m3);
  });

  it("round-trips every M3 op and tool through its form values", () => {
    for (const t of m3.tools) expect(toolFromValues(t.id, toolToValues(t), t)).toEqual(t);
    for (const op of m3.setups[0].operations) {
      const back: Operation =
        op.type === "Face"
          ? faceFromValues(faceToValues(op), op)
          : op.type === "Pocket2D"
            ? pocketFromValues(pocketToValues(op), op.geometry_refs, op)
            : op.type === "Drill"
              ? drillFromValues(drillToValues(op), op.geometry_refs, op)
              : op.type === "Contour2D"
                ? contourFromValues(contourToValues(op), op.geometry_refs, op)
                : op;
      expect(back).toEqual(op);
    }
  });

  it("hidden fields never become NaN, and editing keeps them", () => {
    const pocket = pocketFromValues(
      { ...defaultPocketValues("p", 1), depth: 3, max_stepdown: 1, stepover: 2, ramp: "Plunge" },
      [1],
    );
    expect(nans(pocket)).toEqual([]);
    expect(pocket.linking.ramp).toEqual({ type: "Plunge" });

    const drill = drillFromValues({ ...defaultDrillValues("d", 2), depth: 5 }, [4]);
    expect(nans(drill)).toEqual([]);
    expect(drill.cycle).toEqual({ type: "Simple" });
    expect(drill.diameter_filter).toBeNull();

    // Switching a peck drill to chip break keeps its peck depth.
    const peck = m3.setups[0].operations[2];
    if (peck.type !== "Drill") throw new Error();
    const chip = drillFromValues({ ...drillToValues(peck), cycle: "ChipBreak", chip_retract: 0.5 }, [4], peck);
    expect(chip.cycle).toEqual({ type: "ChipBreak", q: 3, retract: 0.5 });

    const face = faceFromValues({ ...defaultFaceValues("f", 1), stepover: 4, overhang: 3 });
    expect(nans(face)).toEqual([]);
    expect(face.passes.max_stepdown).toBe(0);
  });

  it("new ops invent no sizes, depths or angles", () => {
    const p = defaultPocketValues("p", 1);
    for (const k of ["depth", "max_stepdown", "stepover", "ramp_size", "ramp_angle", "min_ramp_dia"] as const)
      expect(p[k], k).toBeNaN();
    const d = defaultDrillValues("d", 1);
    expect(d.depth).toBeNaN();
    expect(d.q).toBeNaN();
    const f = defaultFaceValues("f", 1);
    expect(f.stepover).toBeNaN();
    expect(f.overhang).toBeNaN();
  });
});
