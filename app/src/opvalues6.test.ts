// 2D Adaptive form values ↔ model, pinned to the Rust schema (the M6
// fixture's op is the reference).

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import type { AdaptiveOp, Project } from "./model";
import { adaptiveFormLimitations, adaptiveFromValues, adaptiveToValues, defaultAdaptiveValues } from "./opvalues";

const fixture = JSON.parse(
  readFileSync(new URL("../../stonepath-core/tests/fixtures/m6_adaptive.stonepath.json", import.meta.url), "utf8"),
) as Project;
const op = fixture.setups[0].operations[0] as AdaptiveOp;

describe("adaptive values", () => {
  it("round-trips the fixture op exactly", () => {
    const back = adaptiveFromValues(adaptiveToValues(op), op.geometry_refs, op);
    expect(back).toEqual(op);
  });

  it("builds a schema-complete op from defaults plus the user's numbers", () => {
    const v = {
      ...defaultAdaptiveValues("Adaptive 1", 1),
      depth: 6,
      max_stepdown: 3,
      optimal_load: 1.2,
      helix_dia: 4,
      helix_angle: 3,
      stay_down_distance: 20,
      stock_to_leave_wall: 0.2,
    };
    const built = adaptiveFromValues(v, [1, 2]);
    expect(Object.keys(built).sort()).toEqual(Object.keys(op).sort());
    expect(built.linking).toEqual(op.linking);
    expect(built.optimal_load).toBe(1.2);
    expect(built.min_cutting_radius).toBe(0);
    expect(built.passes.max_stepdown).toBe(3);
    expect(built.heights.bottom).toEqual(op.heights.bottom);
  });

  it("invents no load, helix or depth", () => {
    const d = defaultAdaptiveValues("A", 1);
    expect(d.optimal_load).toBeNaN();
    expect(d.helix_dia).toBeNaN();
    expect(d.helix_angle).toBeNaN();
    expect(d.depth).toBeNaN();
  });

  it("keeps a helix the form left blank, and names hidden settings", () => {
    const v = { ...adaptiveToValues(op), helix_dia: NaN };
    expect(adaptiveFromValues(v, op.geometry_refs, op).linking.ramp).toEqual(op.linking.ramp);
    expect(adaptiveFormLimitations(op)).toEqual([]);
    const odd: AdaptiveOp = structuredClone(op);
    odd.passes.finishing_passes = 1;
    odd.linking.lead_in = { type: "Arc", radius: 2, sweep: 90 };
    expect(adaptiveFormLimitations(odd)).toHaveLength(2);
  });
});
