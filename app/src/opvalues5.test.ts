import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { newProject, setupFromValues, toolFromValues, toolToValues, type Operation, type Project } from "./model";
import {
  boreFromValues,
  boreToValues,
  chamferFromValues,
  chamferToValues,
  defaultBoreValues,
  defaultChamferValues,
  defaultEngraveValues,
  defaultPathValues,
  defaultPocketValues,
  engraveFromValues,
  engraveToValues,
  m5FormLimitations,
  pathToValues,
  pocketFromValues,
  pocketToValues,
  slotFromValues,
  traceFromValues,
} from "./opvalues";

const fixture = (op: string): Project =>
  JSON.parse(
    readFileSync(new URL(`../../stonepath-core/tests/fixtures/m5_${op}.stonepath.json`, import.meta.url), "utf8"),
  );

const heights = { clearance: 10, retract: 5, feed_height: 2 };
const PH = "(PLACEHOLDER feeds - set your own)";
const tv = { point_angle: NaN, angle: NaN, tip_dia: NaN, flute_length: 20, stickout: 30 };

/** The M5 fixtures' tools, as the tool form would collect them. */
function tools() {
  return [
    toolFromValues(1, {
      ...tv,
      number: 1,
      name: `6 mm flat endmill ${PH}`,
      kind: "FlatEndmill",
      diameter: 6,
      rpm: 10000,
      cut: 300,
      plunge: 100,
      ramp: 150,
    }),
    toolFromValues(2, {
      ...tv,
      number: 2,
      name: `3 mm flat endmill ${PH}`,
      kind: "FlatEndmill",
      diameter: 3,
      rpm: 16000,
      cut: 250,
      plunge: 80,
      ramp: 120,
    }),
    toolFromValues(3, {
      ...tv,
      number: 3,
      name: `90 deg V-bit ${PH}`,
      kind: "VBit",
      angle: 90,
      tip_dia: 0.2,
      diameter: 6,
      rpm: 16000,
      cut: 400,
      plunge: 100,
      ramp: 150,
    }),
    toolFromValues(4, {
      ...tv,
      number: 4,
      name: `90 deg chamfer mill ${PH}`,
      kind: "Chamfer",
      angle: 90,
      diameter: 10,
      rpm: 12000,
      cut: 500,
      plunge: 150,
      ramp: 200,
    }),
  ];
}

function project(op: string, ops: Operation[]): Project {
  const p = newProject();
  p.geometry = fixture(op).geometry;
  p.tools = tools();
  const s = setupFromValues({
    name: "Setup 1",
    wcs_origin: "StockTopFrontLeft",
    size_x: 120,
    size_y: 70,
    thickness: 10,
    min_x: 0,
    min_y: 0,
    top_above: 0,
    decimals: 3,
  });
  s.operations = ops;
  p.setups.push(s);
  return p;
}

const bore = () =>
  boreFromValues(
    { ...defaultBoreValues("Bore", 1), ...heights, depth: 5, pitch: 1, finishing_pass: true, finishing_stepover: 0.3 },
    [2],
  );

describe("M5 op forms → Rust schema", () => {
  it("rebuilds each M5 fixture exactly from what the forms collect", () => {
    const built: Record<string, Operation[]> = {
      bore: [bore()],
      slot: [
        slotFromValues(
          { ...defaultPathValues("Slot", 1), ...heights, depth: 3, multiple_depths: true, max_stepdown: 1 },
          [3],
        ),
      ],
      trace: [
        traceFromValues(
          { ...defaultPathValues("Trace", 2), ...heights, depth: 1, multiple_depths: true, max_stepdown: 0.5 },
          [4],
        ),
      ],
      engrave: [engraveFromValues({ ...defaultEngraveValues("Engrave", 3), ...heights, width: 1 }, [5])],
      chamfer: [
        bore(),
        chamferFromValues({ ...defaultChamferValues("Chamfer", 4), ...heights, chamfer_width: 1, tip_offset: 0.5 }, [
          1, 2,
        ]),
      ],
      rest: [
        pocketFromValues(
          {
            ...defaultPocketValues("Pocket 6 mm", 1),
            ...heights,
            depth: 3,
            max_stepdown: 3,
            stepover: 2.4,
            ramp: "Plunge",
            min_ramp_dia: 1,
          },
          [6],
        ),
        pocketFromValues(
          {
            ...defaultPocketValues("Rest 3 mm", 2),
            ...heights,
            depth: 3,
            max_stepdown: 3,
            stepover: 1.2,
            ramp: "Plunge",
            min_ramp_dia: 1,
            rest_machining: true,
          },
          [6],
        ),
      ],
    };
    for (const [name, ops] of Object.entries(built)) expect(project(name, ops), name).toEqual(fixture(name));
  });

  it("round-trips every M5 op and tool through its form values", () => {
    for (const name of ["bore", "slot", "trace", "engrave", "chamfer", "rest"]) {
      const f = fixture(name);
      for (const t of f.tools) expect(toolFromValues(t.id, toolToValues(t), t), t.name).toEqual(t);
      for (const op of f.setups[0].operations) {
        const r = op.geometry_refs;
        const back: Operation =
          op.type === "Bore"
            ? boreFromValues(boreToValues(op), r, op)
            : op.type === "Slot"
              ? slotFromValues(pathToValues(op), r, op)
              : op.type === "Trace"
                ? traceFromValues(pathToValues(op), r, op)
                : op.type === "Engrave"
                  ? engraveFromValues(engraveToValues(op), r, op)
                  : op.type === "Chamfer2D"
                    ? chamferFromValues(chamferToValues(op), r, op)
                    : op.type === "Pocket2D"
                      ? pocketFromValues(pocketToValues(op), r, op)
                      : op;
        expect(back, `${name}: ${op.name}`).toEqual(op);
        expect(m5FormLimitations(op), op.name).toEqual([]);
      }
    }
  });

  it("switching the engrave target keeps the other value", () => {
    const e = fixture("engrave").setups[0].operations[0];
    if (e.type !== "Engrave") throw new Error();
    const depth = engraveFromValues({ ...engraveToValues(e), target: "Depth", engrave_depth: 0.3 }, [5], e);
    expect(depth.target).toEqual({ type: "Depth", depth: 0.3 });
    // Switching back with the width field hidden (NaN) falls back to 0, never NaN.
    const back = engraveFromValues({ ...engraveToValues(depth), target: "Width" }, [5], depth);
    expect(back.target).toEqual({ type: "Width", width: 0 });
  });

  it("a V-bit edited into a flat endmill drops its angles", () => {
    const vbit = tools()[2];
    const flat = toolFromValues(3, { ...toolToValues(vbit), kind: "FlatEndmill" }, vbit);
    expect(flat.kind).toEqual({ type: "FlatEndmill" });
    const cham = toolFromValues(3, { ...toolToValues(vbit), kind: "Chamfer" }, vbit);
    expect(cham.kind).toEqual({ type: "Chamfer", angle: 90 });
  });

  it("new M5 ops invent no sizes, depths or angles", () => {
    const b = defaultBoreValues("b", 1);
    for (const k of ["depth", "pitch", "finishing_stepover"] as const) expect(b[k], k).toBeNaN();
    const p = defaultPathValues("p", 1);
    expect(p.depth).toBeNaN();
    expect(p.max_stepdown).toBeNaN();
    const e = defaultEngraveValues("e", 1);
    expect(e.width).toBeNaN();
    expect(e.engrave_depth).toBeNaN();
    const c = defaultChamferValues("c", 1);
    expect(c.chamfer_width).toBeNaN();
    expect(c.tip_offset).toBeNaN();
  });
});
