// Step 2 acceptance: the M1 fixture rebuilt the way the UI builds it — the
// same field specs, typed text, parsing, builders and undoable commands the
// inspector uses — is the same model as the fixture, so it posts the golden
// G-code byte for byte (the golden test posts the fixture; generation and
// posting depend only on the model). The drawing comes from the fixture:
// importing m1_plate.dxf gives exactly that geometry (core golden test
// m1_plate_dxf_matches_fixture_geometry).

import { readFileSync } from "node:fs";
import { beforeEach, expect, it } from "vitest";
import { parseFields, toRaw, type FieldSpec, type RawValues, type Values } from "../forms";
import { newProject, toolFromValues, type Project, type ToolValues } from "../model";
import { addOp, addTool, createSetup } from "./commands";
import { OP_KINDS, crossCheckHeights, opFormValues } from "./opkinds";
import { setupFromForm, setupSpecs, toolSpecs } from "./specs";
import { useProject } from "./store";

const fixture = (): Project =>
  JSON.parse(readFileSync(new URL("../../../stonepath-core/tests/fixtures/m1_plate.stonepath.json", import.meta.url), "utf8"));

/** Fill a form: start from what it shows, type `typed` over it, parse. */
function fill(specs: FieldSpec[], shown: object, typed: RawValues): Values {
  const parsed = parseFields(specs, { ...toRaw(specs, shown), ...typed });
  expect(parsed.errors).toEqual({});
  return parsed.values;
}

const S = () => useProject.getState();

beforeEach(() => {
  // A new project with the drawing imported.
  S().load({ ...newProject(), geometry: fixture().geometry }, null);
});

it("rebuilding the M1 fixture through the forms and commands gives the fixture's model", () => {
  // New setup: the form opens with a stock fitted to the drawing; the user
  // types the stock they have.
  const setup = fill(setupSpecs, { name: "Setup 1" }, {
    name: "Setup 1",
    wcs_origin: "StockTopFrontLeft",
    size_x: "60",
    size_y: "40",
    thickness: "8",
    min_x: "-5",
    min_y: "-5",
    top_above: "0",
    decimals: "3",
    post_kind: "Grbl",
    spin_up_secs: "0",
  });
  S().exec("Create Setup 1", (p) => createSetup(p, setupFromForm(setup)));

  // New tool.
  const tool = fill(toolSpecs, {}, {
    number: "1",
    name: "6 mm flat endmill (PLACEHOLDER feeds - set your own)",
    kind: "FlatEndmill",
    diameter: "6",
    flute_length: "20",
    stickout: "30",
    rpm: "10000",
    cut: "300",
    plunge: "100",
    ramp: "150",
  });
  S().exec("Add T1", (p) => addTool(p, toolFromValues(1, tool as unknown as ToolValues)));

  // Two 2D Contours: pick the outline, New operation, then edit the fields.
  const contour = OP_KINDS.Contour2D;
  const make = (name: string, refs: number[], typed: RawValues) => {
    const p = S().project;
    const n = p.setups[0].operations.length + 1;
    const specs = contour.specs(p);
    const v = opFormValues(fill(specs, contour.initial(n, 1, refs, p), { name, ...typed }));
    expect(crossCheckHeights(v, p) ?? contour.check?.(v, p) ?? null).toBeNull();
    S().exec(`New ${contour.title}`, (q) => addOp(q, 0, contour.build(v, refs)).project);
  };
  make("Hole", [2], { side: "Inside", depth: "6", max_stepdown: "2", lead_size: "1" });
  make("Outline", [1], { side: "Outside", depth: "6", max_stepdown: "2", lead_size: "2" });

  // Saved files leave out op ids (D49), so compare without them.
  const rebuilt = structuredClone(S().project);
  for (const s of rebuilt.setups) for (const o of s.operations) delete o.id;
  expect(rebuilt).toEqual(fixture());
});
