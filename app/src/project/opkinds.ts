// Operation kinds: their form fields, defaults, conversion to and from the
// model, and checks. Shared by the inspector (project/Inspector.tsx). Moved
// from the M2–M7 operation editor; the project is passed in instead of read
// from global state.

import type { FieldSpec, RawValues, Values } from "../forms";
import {
  DEPTH_FROM,
  contourFormLimitations,
  contourFromValues,
  contourToValues,
  defaultContourValues,
  isClosed,
  profileBBox,
  type AdaptiveOp,
  type BoreOp,
  type ChamferOp,
  type ContourOp,
  type ContourSide,
  type ContourValues,
  type DrillOp,
  type EngraveOp,
  type FaceOp,
  type Operation,
  type PocketOp,
  type Profile,
  type Project,
  type SlotOp,
  type Tool,
  type TraceOp,
} from "../model";
import {
  adaptiveFormLimitations,
  adaptiveFromValues,
  adaptiveToValues,
  boreFromValues,
  boreToValues,
  chamferFromValues,
  chamferToValues,
  defaultAdaptiveValues,
  defaultBoreValues,
  defaultChamferValues,
  defaultDrillValues,
  defaultEngraveValues,
  defaultFaceValues,
  defaultPathValues,
  defaultPocketValues,
  drillFormLimitations,
  drillFromValues,
  drillToValues,
  engraveFromValues,
  engraveToValues,
  faceFormLimitations,
  faceFromValues,
  faceToValues,
  m5FormLimitations,
  pathToValues,
  pocketFormLimitations,
  pocketFromValues,
  pocketToValues,
  slotFromValues,
  traceFromValues,
  type AdaptiveValues,
  type BoreValues,
  type ChamferValues,
  type DrillValues,
  type EngraveValues,
  type FaceValues,
  type PathValues,
  type PocketValues,
} from "../opvalues";

const round = (v: number) => Math.round(v * 1000) / 1000;

const toolField = (p: Project, fits: (t: Tool) => boolean = () => true): FieldSpec => ({
  key: "tool_id",
  label: "Tool",
  type: "select",
  options: p.tools.filter(fits).map((t) => [String(t.id), `T${t.number} Ø${round(t.diameter)} ${t.name}`]),
});

/** Engrave and 2D Chamfer cut with the tool's cone. */
export const isCone = (t: Tool) => t.kind.type === "VBit" || t.kind.type === "Chamfer";

const heightFields: FieldSpec[] = [
  { key: "clearance", label: "Clearance above stock", type: "number", unit: "mm", min: 0 },
  { key: "retract", label: "Retract above stock", type: "number", unit: "mm", min: 0 },
  { key: "feed_height", label: "Feed height above stock", type: "number", unit: "mm", min: 0 },
];

const directionField: FieldSpec = {
  key: "direction",
  label: "Direction",
  type: "select",
  options: [
    ["Climb", "Climb"],
    ["Conventional", "Conventional"],
  ],
};

const leadFields: FieldSpec[] = [
  {
    key: "lead",
    label: "Lead in/out",
    type: "select",
    options: [
      ["Arc", "Tangent arc (90°)"],
      ["Line", "Tangent line"],
      ["None", "None"],
    ],
  },
  {
    key: "lead_size",
    label: "Lead radius / length",
    type: "number",
    unit: "mm",
    gt: 0,
    when: (r) => r.lead !== "None",
  },
];

const stayDownField: FieldSpec = {
  key: "stay_down_distance",
  label: "Stay down within",
  type: "number",
  unit: "mm",
  min: 0,
  hint: "Feed across at depth instead of retracting when the next entry is this close and the way is already cut. 0 = always retract.",
};

const finishingFields: FieldSpec[] = [
  { key: "finishing_passes", label: "Finishing passes", type: "number", int: true, min: 0 },
  {
    key: "finishing_stepover",
    label: "Finishing stepover",
    type: "number",
    unit: "mm",
    gt: 0,
    when: (r) => Number(r.finishing_passes) > 0,
  },
];

function contourSpecs(p: Project): FieldSpec[] {
  const tabs = (r: RawValues) => r.tabs === true;
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p),
    {
      key: "side",
      label: "Side",
      type: "select",
      options: [
        ["Outside", "Outside the profile"],
        ["Inside", "Inside the profile"],
        ["On", "On the line (tool center)"],
      ],
    },
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    ...finishingFields,
    ...leadFields,
    { key: "tabs", label: "Tabs", type: "checkbox", hint: "Leave bridges that hold the part on the deepest passes" },
    {
      key: "tab_placement",
      label: "Tab placement",
      type: "select",
      options: [
        ["Count", "Number of tabs per profile"],
        ["Spacing", "Approximate spacing"],
      ],
      when: tabs,
    },
    {
      key: "tab_count",
      label: "Tabs per profile",
      type: "number",
      int: true,
      gt: 0,
      when: (r) => tabs(r) && r.tab_placement === "Count",
    },
    {
      key: "tab_spacing",
      label: "Tab spacing",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => tabs(r) && r.tab_placement === "Spacing",
    },
    {
      key: "tab_width",
      label: "Tab width",
      type: "number",
      unit: "mm",
      gt: 0,
      when: tabs,
      hint: "Narrowest width of the bridge; the raised section is this plus the tool diameter.",
    },
    { key: "tab_height", label: "Tab height", type: "number", unit: "mm", gt: 0, when: tabs, hint: "Above the floor" },
    {
      key: "tab_shape",
      label: "Tab shape",
      type: "select",
      options: [
        ["Rectangular", "Rectangular (step up and down)"],
        ["Triangular", "Triangular (ramp up and down)"],
      ],
      when: tabs,
    },
    stayDownField,
    ...heightFields,
  ];
}

function pocketSpecs(p: Project): FieldSpec[] {
  const ramps = (r: RawValues) => r.ramp !== "Plunge";
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p),
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "max_stepdown", label: "Max stepdown", type: "number", unit: "mm", gt: 0 },
    { key: "stepover", label: "Stepover", type: "number", unit: "mm", gt: 0, hint: "At most the tool diameter" },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    {
      key: "rest_machining",
      label: "Rest machining",
      type: "checkbox",
      hint: "Only clear what the pockets before this one in the setup (larger tools) could not reach, e.g. corners",
    },
    ...finishingFields,
    {
      key: "ramp",
      label: "Entry",
      type: "select",
      options: [
        ["Helix", "Helix (falls back to zigzag, then plunge)"],
        ["Zigzag", "Zigzag (falls back to plunge)"],
        ["Plunge", "Plunge"],
      ],
    },
    {
      key: "ramp_size",
      label: "Helix diameter / zigzag length",
      type: "number",
      unit: "mm",
      gt: 0,
      when: ramps,
      hint: "Of the tool center path",
    },
    { key: "ramp_angle", label: "Ramp angle", type: "number", unit: "°", gt: 0, when: ramps },
    {
      key: "min_ramp_dia",
      label: "Smallest ramp",
      type: "number",
      unit: "mm",
      gt: 0,
      when: ramps,
      hint: "Helix diameter / zigzag length below which the next fallback is used",
    },
    stayDownField,
    ...leadFields.map((f) => (f.key === "lead" ? { ...f, label: "Finishing lead in/out" } : f)),
    ...heightFields,
  ];
}

function drillSpecs(p: Project): FieldSpec[] {
  const pecks = (r: RawValues) => r.cycle !== "Simple";
  const filter = (r: RawValues) => r.use_filter === true;
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p),
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0, hint: "Tool tip depth" },
    {
      key: "cycle",
      label: "Cycle",
      type: "select",
      options: [
        ["Simple", "Simple (one plunge)"],
        ["Peck", "Peck (full retract)"],
        ["ChipBreak", "Chip break (short retract)"],
      ],
    },
    { key: "q", label: "Peck depth", type: "number", unit: "mm", gt: 0, when: pecks },
    {
      key: "chip_retract",
      label: "Chip-break retract",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.cycle === "ChipBreak",
    },
    { key: "dwell", label: "Dwell at bottom", type: "number", unit: "s", min: 0 },
    { key: "use_filter", label: "Only holes in a diameter range", type: "checkbox" },
    { key: "filter_min", label: "Min diameter", type: "number", unit: "mm", min: 0, when: filter },
    { key: "filter_max", label: "Max diameter", type: "number", unit: "mm", min: 0, when: filter },
    ...heightFields,
  ];
}

function faceSpecs(p: Project): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p),
    {
      key: "pattern",
      label: "Pattern",
      type: "select",
      options: [
        ["Raster", "Raster (zigzag lines)"],
        ["Spiral", "Spiral (rings outside-in)"],
      ],
    },
    directionField,
    {
      key: "depth",
      label: "Face down to",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "Below the drawing top; 0 = the drawing top",
    },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    { key: "stepover", label: "Stepover", type: "number", unit: "mm", gt: 0, hint: "At most the tool diameter" },
    {
      key: "overhang",
      label: "Overhang",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "How far the tool center goes past the stock edge; at least the tool radius clears the edges",
    },
    { key: "angle", label: "Raster angle", type: "number", unit: "°", when: (r) => r.pattern === "Raster" },
    ...heightFields,
  ];
}

function boreSpecs(p: Project): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p, (t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill"),
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    {
      key: "pitch",
      label: "Helix pitch",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Z drop per revolution; at most the flute length",
    },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "finishing_pass", label: "Finishing pass", type: "checkbox", hint: "A last ring at full depth" },
    {
      key: "finishing_stepover",
      label: "Finishing stepover",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.finishing_pass === true,
    },
    ...heightFields,
  ];
}

/** Slot and Trace: tool center on the line. */
function pathSpecs(p: Project): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p),
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    ...heightFields,
  ];
}

function engraveSpecs(p: Project): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p, isCone),
    {
      key: "target",
      label: "Size by",
      type: "select",
      options: [
        ["Width", "Width at the surface"],
        ["Depth", "Depth"],
      ],
    },
    {
      key: "width",
      label: "Cut width",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.target === "Width",
      hint: "The depth follows from the V angle and tip",
    },
    {
      key: "engrave_depth",
      label: "Depth below drawing",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.target === "Depth",
    },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    ...heightFields,
  ];
}

function chamferSpecs(p: Project): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p, isCone),
    directionField,
    {
      key: "chamfer_width",
      label: "Chamfer width",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Measured across the top; the depth follows from the tool angle",
    },
    {
      key: "tip_offset",
      label: "Tip offset",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "Extra depth so the tip runs below the chamfer's lower edge (0 = tip on the edge)",
    },
    ...heightFields,
  ];
}

function adaptiveSpecs(p: Project): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(p, (t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill"),
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "max_stepdown", label: "Max stepdown", type: "number", unit: "mm", gt: 0 },
    {
      key: "optimal_load",
      label: "Optimal load",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Radial engagement to hold (less than the tool diameter); from your tool maker's data",
    },
    {
      key: "min_cutting_radius",
      label: "Min cutting radius",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "Tightest turn into the material (0 = any)",
    },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    {
      key: "helix_dia",
      label: "Helix diameter",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Largest entry helix (tool center path); smaller where there is less room",
    },
    { key: "helix_angle", label: "Helix angle", type: "number", unit: "°", gt: 0, hint: "From horizontal, under 90" },
    stayDownField,
    ...heightFields,
  ];
}

export type EditableType =
  | "Adaptive2D"
  | "Contour2D"
  | "Pocket2D"
  | "Drill"
  | "Face"
  | "Bore"
  | "Slot"
  | "Trace"
  | "Engrave"
  | "Chamfer2D";

/** Values of a filled operation form, ready for `check` and `build`
 *  (the tool select gives a string). */
export function opFormValues(v: Values): Values {
  return { ...v, tool_id: Number(v.tool_id) };
}

export interface OpKind {
  title: string;
  specs(p: Project): FieldSpec[];
  initial(n: number, tool_id: number, refs: number[], p: Project): object;
  toValues(op: Operation): object;
  build(v: Values, refs: number[], base?: Operation): Operation;
  limits(op: Operation): string[];
  /** Note shown above the form about which geometry the op uses. */
  geometry: "profiles" | "circles" | "none";
  /** What to click in the view, for the geometry note. */
  pick?: string;
  /** Extra line for the geometry note. */
  note?: string;
  /** Tools this op can use (all if absent), and what to say if none can. */
  tools?: { fits(t: Tool): boolean; missing: string };
  check?(v: Values, p: Project): string | null;
}

function stepoverCheck(v: Values, p: Project): string | null {
  const t = p.tools.find((x) => x.id === v.tool_id);
  return t && Number(v.stepover) > t.diameter ? `Stepover must be at most the tool diameter (${round(t.diameter)} mm)` : null;
}

export const OP_KINDS: Record<EditableType, OpKind> = {
  Adaptive2D: {
    title: "2D Adaptive",
    specs: adaptiveSpecs,
    initial: (n, tool) => defaultAdaptiveValues(`Adaptive ${n}`, tool),
    toValues: (op) => adaptiveToValues(op as AdaptiveOp),
    build: (v, refs, base) => adaptiveFromValues(v as unknown as AdaptiveValues, refs, base as AdaptiveOp | undefined),
    limits: (op) => adaptiveFormLimitations(op as AdaptiveOp),
    geometry: "profiles",
    pick: "closed outlines (inner ones are islands)",
    note: "Holds the load at every point; enters by helix, then a last pass along the walls.",
    tools: {
      fits: (t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill",
      missing: "2D Adaptive needs an endmill — add one first",
    },
    check: (v, p) => {
      const t = p.tools.find((x) => x.id === v.tool_id);
      if (t && Number(v.optimal_load) >= t.diameter)
        return `Optimal load must be less than the tool diameter (${round(t.diameter)} mm)`;
      return Number(v.helix_angle) >= 90 ? "Helix angle must be under 90°" : null;
    },
  },
  Contour2D: {
    title: "2D Contour",
    specs: contourSpecs,
    initial: (n, tool, refs, p) => defaultContourValues(`Contour ${n}`, tool, suggestedSide(refs, p)),
    toValues: (op) => contourToValues(op as ContourOp),
    build: (v, refs, base) => contourFromValues(v as unknown as ContourValues, refs, base as ContourOp | undefined),
    limits: (op) => contourFormLimitations(op as ContourOp),
    geometry: "profiles",
  },
  Pocket2D: {
    title: "2D Pocket",
    specs: pocketSpecs,
    initial: (n, tool) => defaultPocketValues(`Pocket ${n}`, tool),
    toValues: (op) => pocketToValues(op as PocketOp),
    build: (v, refs, base) => pocketFromValues(v as unknown as PocketValues, refs, base as PocketOp | undefined),
    limits: (op) => pocketFormLimitations(op as PocketOp),
    geometry: "profiles",
    check: stepoverCheck,
  },
  Drill: {
    title: "Drill",
    specs: drillSpecs,
    initial: (n, tool) => defaultDrillValues(`Drill ${n}`, tool),
    toValues: (op) => drillToValues(op as DrillOp),
    build: (v, refs, base) => drillFromValues(v as unknown as DrillValues, refs, base as DrillOp | undefined),
    limits: (op) => drillFormLimitations(op as DrillOp),
    geometry: "circles",
    check: (v) =>
      v.use_filter === true && Number(v.filter_min) > Number(v.filter_max) ? "Min diameter is above max diameter" : null,
  },
  Face: {
    title: "Face",
    specs: faceSpecs,
    initial: (n, tool) => defaultFaceValues(`Face ${n}`, tool),
    toValues: (op) => faceToValues(op as FaceOp),
    build: (v, _refs, base) => faceFromValues(v as unknown as FaceValues, base as FaceOp | undefined),
    limits: (op) => faceFormLimitations(op as FaceOp),
    geometry: "none",
    check: stepoverCheck,
  },
  Bore: {
    title: "Bore",
    specs: boreSpecs,
    initial: (n, tool) => defaultBoreValues(`Bore ${n}`, tool),
    toValues: (op) => boreToValues(op as BoreOp),
    build: (v, refs, base) => boreFromValues(v as unknown as BoreValues, refs, base as BoreOp | undefined),
    limits: m5FormLimitations,
    geometry: "circles",
    pick: "circles to bore",
    note: "Helical ramp down the hole, then a ring at full depth.",
    tools: {
      fits: (t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill",
      missing: "Bore needs an endmill — add one first",
    },
    check: (v, p) => {
      const t = p.tools.find((x) => x.id === v.tool_id);
      return t && Number(v.pitch) > t.flute_length
        ? `Pitch must be at most the flute length (${round(t.flute_length)} mm)`
        : null;
    },
  },
  Slot: {
    title: "Slot",
    specs: pathSpecs,
    initial: (n, tool) => defaultPathValues(`Slot ${n}`, tool),
    toValues: (op) => pathToValues(op as SlotOp),
    build: (v, refs, base) => slotFromValues(v as unknown as PathValues, refs, base as SlotOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "slot outlines (as wide as the tool) or center lines",
    note: "Full-width cut along the slot's center line.",
  },
  Trace: {
    title: "Trace",
    specs: pathSpecs,
    initial: (n, tool) => defaultPathValues(`Trace ${n}`, tool),
    toValues: (op) => pathToValues(op as TraceOp),
    build: (v, refs, base) => traceFromValues(v as unknown as PathValues, refs, base as TraceOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "lines or outlines",
    note: "Tool center follows the geometry exactly (no offset).",
  },
  Engrave: {
    title: "Engrave",
    specs: engraveSpecs,
    initial: (n, tool) => defaultEngraveValues(`Engrave ${n}`, tool),
    toValues: (op) => engraveToValues(op as EngraveOp),
    build: (v, refs, base) => engraveFromValues(v as unknown as EngraveValues, refs, base as EngraveOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "lines or outlines",
    note: "V-bit on the geometry; the cut is as wide as the V at the surface.",
    tools: { fits: isCone, missing: "Engraving needs a V-bit or chamfer mill — add one first" },
  },
  Chamfer2D: {
    title: "2D Chamfer",
    specs: chamferSpecs,
    initial: (n, tool) => defaultChamferValues(`Chamfer ${n}`, tool),
    toValues: (op) => chamferToValues(op as ChamferOp),
    build: (v, refs, base) => chamferFromValues(v as unknown as ChamferValues, refs, base as ChamferOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "closed outlines",
    note: "Outside outer outlines, inside holes (decided by nesting).",
    tools: { fits: isCone, missing: "2D Chamfer needs a chamfer mill or V-bit — add one first" },
  },
};

export const isEditable = (t: Operation["type"]): t is EditableType => t in OP_KINDS;

/** A profile counts as a hole if a different closed profile encloses its bbox. */
function looksLikeHole(p: Profile, all: Profile[]): boolean {
  const b = profileBBox(p);
  return all.some((q) => {
    if (q.id === p.id || !isClosed(q)) return false;
    const c = profileBBox(q);
    return c.min.x < b.min.x && c.min.y < b.min.y && c.max.x > b.max.x && c.max.y > b.max.y;
  });
}

export function suggestedSide(refs: number[], project: Project): ContourSide {
  const ps = refs.map((id) => project.geometry.find((p) => p.id === id)).filter((p): p is Profile => !!p);
  if (ps.some((p) => !isClosed(p))) return "On";
  if (ps.length && ps.every((p) => looksLikeHole(p, project.geometry))) return "Inside";
  return "Outside";
}

export function crossCheckHeights(v: Values, p: Project): string | null {
  const [c, r, f] = [Number(v.clearance), Number(v.retract), Number(v.feed_height)];
  if (!(c >= r && r >= f)) return "Heights must satisfy clearance ≥ retract ≥ feed height";
  if (!p.tools.some((t) => t.id === v.tool_id)) return "Choose a tool";
  return null;
}


// ------------------------------------------------------------ inspector ----

/** Inspector tabs for an operation (M2 redesign plan §2). */
export type OpTab = "Tool" | "Geometry" | "Heights" | "Passes" | "Linking";
export const OP_TABS: OpTab[] = ["Tool", "Geometry", "Heights", "Passes", "Linking"];

const TAB_OF: Record<string, OpTab> = {
  tool_id: "Tool",
  side: "Geometry",
  tabs: "Geometry",
  tab_placement: "Geometry",
  tab_count: "Geometry",
  tab_spacing: "Geometry",
  tab_width: "Geometry",
  tab_height: "Geometry",
  tab_shape: "Geometry",
  use_filter: "Geometry",
  filter_min: "Geometry",
  filter_max: "Geometry",
  overhang: "Geometry",
  depth: "Heights",
  depth_from: "Heights",
  depth_below: "Heights",
  engrave_depth: "Heights",
  tip_offset: "Heights",
  clearance: "Heights",
  retract: "Heights",
  feed_height: "Heights",
  lead: "Linking",
  lead_size: "Linking",
  ramp: "Linking",
  ramp_size: "Linking",
  ramp_angle: "Linking",
  min_ramp_dia: "Linking",
  stay_down_distance: "Linking",
  helix_dia: "Linking",
  helix_angle: "Linking",
};

/** The tab a form field belongs on; the name is edited in the header. */
export function tabOf(key: string): OpTab | null {
  if (key === "name") return null;
  return TAB_OF[key] ?? "Passes";
}

/** Fields of `specs` on tab `tab`. */
export function fieldsOn(specs: FieldSpec[], tab: OpTab): FieldSpec[] {
  return specs.filter((s) => tabOf(s.key) === tab);
}

/** The editable kind of an operation (all ten types are editable). */
export function kindOf(op: Operation): OpKind | null {
  return isEditable(op.type) ? OP_KINDS[op.type] : null;
}

// ----------------------------------------------- model geometry (step 4) ----

/** Whether forms offer "Bottom from" (a model is imported, or an operation
 *  already measures its bottom from something other than the model top). */
function offersDepthFrom(p: Project): boolean {
  return (p.models?.length ?? 0) > 0 || p.setups.some((s) => s.operations.some((o) => o.heights.bottom.from !== "ModelTop"));
}

/** Put "Bottom from" before a form's depth: the depth below the model top as
 *  before, or an offset from the selected face, model bottom or hole. */
export function withDepthFrom(specs: FieldSpec[], p: Project, holes: boolean): FieldSpec[] {
  const i = specs.findIndex((s) => s.key === "depth");
  if (i < 0 || !offersDepthFrom(p)) return specs;
  const depth = specs[i];
  const fromTop = (r: RawValues) => (r.depth_from ?? "ModelTop") === "ModelTop";
  const was = depth.when;
  const from: FieldSpec = {
    key: "depth_from",
    label: "Bottom from",
    type: "select",
    options: DEPTH_FROM.filter(([k]) => holes || (k !== "HoleTop" && k !== "HoleBottom")),
    hint: "Selected face: the height of the face picked on the Geometry tab. Hole top and bottom: each hole's own.",
  };
  const below: FieldSpec = {
    key: "depth_below",
    label: "Offset below it",
    type: "number",
    unit: "mm",
    hint: "0 = at it, negative = above it",
    when: (r) => !fromTop(r) && (!was || was(r)),
  };
  return [...specs.slice(0, i), from, { ...depth, when: (r) => fromTop(r) && (!was || was(r)) } as FieldSpec, below, ...specs.slice(i + 1)];
}

for (const [type, k] of Object.entries(OP_KINDS) as [EditableType, OpKind][]) {
  const specs = k.specs;
  const build = k.build;
  const holes = type === "Drill" || type === "Bore";
  k.specs = (p) => withDepthFrom(specs(p), p, holes);
  // Form values don't hold model selections: keep the edited op's.
  k.build = (v, refs, base) => {
    const op = build(v, refs, base);
    if (base?.model_refs?.length) op.model_refs = structuredClone(base.model_refs);
    return op;
  };
}
