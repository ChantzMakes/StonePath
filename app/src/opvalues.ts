// Form values ↔ model for Pocket, Drill, Face, the M5 ops (Bore, Slot,
// Trace, Engrave, 2D Chamfer) and 2D Adaptive; Contour lives in model.ts.
// Pure, like the contour converters, so tests can pin them to the Rust schema.

import {
  DEFAULT_HEIGHTS,
  heightLimitations,
  heightsFromValues,
  heightsToValues,
  known,
  leadLimitations,
  leadOf,
  leadSize,
  type AdaptiveOp,
  type BoreOp,
  type ChamferOp,
  type CutDirection,
  type DrillCycle,
  type DrillOp,
  type EngraveOp,
  type EngraveTarget,
  type FaceOp,
  type FacePattern,
  type HeightValues,
  type Heights,
  type LeadType,
  type Linking,
  type Passes,
  type PocketOp,
  type Ramp,
  type SlotOp,
  type TraceOp,
} from "./model";

// ---------------------------------------------------------------- pocket ----

export type RampType = Ramp["type"];

export interface PocketValues extends HeightValues {
  name: string;
  tool_id: number;
  direction: CutDirection;
  max_stepdown: number;
  stepover: number;
  stock_to_leave_wall: number;
  stock_to_leave_floor: number;
  finishing_passes: number;
  finishing_stepover: number;
  ramp: RampType;
  /** Helix diameter or zigzag length. */
  ramp_size: number;
  /** Degrees from horizontal. */
  ramp_angle: number;
  min_ramp_dia: number;
  stay_down_distance: number;
  /** Leads of the finishing passes. */
  lead: LeadType;
  lead_size: number;
  /** Only cut what earlier pockets in the setup left. */
  rest_machining: boolean;
}

function rampOf(v: { ramp: RampType; ramp_size: number; ramp_angle: number }, base?: Ramp): Ramp {
  const prevSize = base?.type === "Helix" ? base.dia : base?.type === "Zigzag" ? base.len : 0;
  const prevAngle = base && base.type !== "Plunge" ? base.angle : 0;
  const size = known(v.ramp_size, prevSize);
  const angle = known(v.ramp_angle, prevAngle);
  switch (v.ramp) {
    case "Plunge":
      return { type: "Plunge" };
    case "Helix":
      return { type: "Helix", dia: size, angle };
    case "Zigzag":
      return { type: "Zigzag", angle, len: size };
  }
}

export function pocketFromValues(v: PocketValues, geometry_refs: number[], base?: PocketOp): PocketOp {
  const prevLead = base?.linking.lead_in;
  const lead = leadOf(v.lead, known(v.lead_size, prevLead ? leadSize(prevLead) : 0));
  return {
    type: "Pocket2D",
    name: v.name,
    tool_id: v.tool_id,
    enabled: base?.enabled ?? true,
    heights: heightsFromValues(v, base?.heights),
    passes: {
      max_stepdown: v.max_stepdown,
      stepover: v.stepover,
      stock_to_leave_wall: v.stock_to_leave_wall,
      stock_to_leave_floor: v.stock_to_leave_floor,
      finishing_passes: v.finishing_passes,
      finishing_stepover: known(v.finishing_stepover, base?.passes.finishing_stepover),
      direction: v.direction,
    },
    linking: {
      lead_in: lead,
      lead_out: structuredClone(lead),
      ramp: rampOf(v, base?.linking.ramp),
      stay_down_distance: v.stay_down_distance,
    },
    geometry_refs: [...geometry_refs],
    smoothing: base?.smoothing ?? false,
    min_ramp_dia: known(v.min_ramp_dia, base?.min_ramp_dia),
    // Rust leaves the field out when false; so do we.
    ...(v.rest_machining ? { rest_machining: true } : {}),
  };
}

export function pocketToValues(op: PocketOp): PocketValues {
  const r = op.linking.ramp;
  const p = op.passes;
  return {
    ...heightsToValues(op.heights),
    name: op.name,
    tool_id: op.tool_id,
    direction: p.direction,
    max_stepdown: p.max_stepdown,
    stepover: p.stepover,
    stock_to_leave_wall: p.stock_to_leave_wall,
    stock_to_leave_floor: p.stock_to_leave_floor,
    finishing_passes: p.finishing_passes,
    finishing_stepover: p.finishing_stepover,
    ramp: r.type,
    ramp_size: r.type === "Helix" ? r.dia : r.type === "Zigzag" ? r.len : NaN,
    ramp_angle: r.type === "Plunge" ? NaN : r.angle,
    min_ramp_dia: op.min_ramp_dia,
    stay_down_distance: op.linking.stay_down_distance,
    lead: op.linking.lead_in.type,
    lead_size: leadSize(op.linking.lead_in),
    rest_machining: op.rest_machining ?? false,
  };
}

/** New pockets: helix entry, but no invented sizes, angles or depths. */
export function defaultPocketValues(name: string, tool_id: number): PocketValues {
  return {
    name,
    tool_id,
    direction: "Climb",
    depth: NaN,
    max_stepdown: NaN,
    stepover: NaN,
    stock_to_leave_wall: 0,
    stock_to_leave_floor: 0,
    finishing_passes: 0,
    finishing_stepover: NaN,
    ramp: "Helix",
    ramp_size: NaN,
    ramp_angle: NaN,
    min_ramp_dia: NaN,
    stay_down_distance: 0,
    lead: "None",
    lead_size: NaN,
    rest_machining: false,
    ...DEFAULT_HEIGHTS,
  };
}

export function pocketFormLimitations(op: PocketOp): string[] {
  return [...heightLimitations(op.heights), ...leadLimitations(op.linking)];
}

// ----------------------------------------------------------------- drill ----

export type CycleType = DrillCycle["type"];

export interface DrillValues extends HeightValues {
  name: string;
  tool_id: number;
  cycle: CycleType;
  /** Peck / chip-break depth per plunge. */
  q: number;
  /** Chip-break retract distance. */
  chip_retract: number;
  dwell: number;
  use_filter: boolean;
  filter_min: number;
  filter_max: number;
}

export function drillFromValues(v: DrillValues, geometry_refs: number[], base?: DrillOp): DrillOp {
  const c = base?.cycle;
  const prevQ = c && c.type !== "Simple" ? c.q : 0;
  const q = known(v.q, prevQ);
  const cycle: DrillCycle =
    v.cycle === "Simple"
      ? { type: "Simple" }
      : v.cycle === "Peck"
        ? { type: "Peck", q }
        : { type: "ChipBreak", q, retract: known(v.chip_retract, c?.type === "ChipBreak" ? c.retract : 0) };
  const f = base?.diameter_filter;
  return {
    type: "Drill",
    name: v.name,
    tool_id: v.tool_id,
    enabled: base?.enabled ?? true,
    heights: heightsFromValues(v, base?.heights),
    // Drilling ignores passes; keep whatever an edited op had.
    passes: base
      ? structuredClone(base.passes)
      : {
          max_stepdown: 0,
          stepover: 0,
          stock_to_leave_wall: 0,
          stock_to_leave_floor: 0,
          finishing_passes: 0,
          finishing_stepover: 0,
          direction: "Climb",
        },
    linking: base
      ? structuredClone(base.linking)
      : { lead_in: { type: "None" }, lead_out: { type: "None" }, ramp: { type: "Plunge" }, stay_down_distance: 0 },
    geometry_refs: [...geometry_refs],
    diameter_filter: v.use_filter ? { min: known(v.filter_min, f?.min), max: known(v.filter_max, f?.max) } : null,
    cycle,
    dwell: v.dwell,
    canned_cycles: base?.canned_cycles ?? false,
  };
}

export function drillToValues(op: DrillOp): DrillValues {
  const c = op.cycle;
  return {
    ...heightsToValues(op.heights),
    name: op.name,
    tool_id: op.tool_id,
    cycle: c.type,
    q: c.type === "Simple" ? NaN : c.q,
    chip_retract: c.type === "ChipBreak" ? c.retract : NaN,
    dwell: op.dwell,
    use_filter: op.diameter_filter !== null,
    filter_min: op.diameter_filter?.min ?? NaN,
    filter_max: op.diameter_filter?.max ?? NaN,
  };
}

export function defaultDrillValues(name: string, tool_id: number): DrillValues {
  return {
    name,
    tool_id,
    depth: NaN,
    cycle: "Simple",
    q: NaN,
    chip_retract: NaN,
    dwell: 0,
    use_filter: false,
    filter_min: NaN,
    filter_max: NaN,
    ...DEFAULT_HEIGHTS,
  };
}

export function drillFormLimitations(op: DrillOp): string[] {
  return heightLimitations(op.heights);
}

// ------------------------------------------------------------------ face ----

export interface FaceValues extends HeightValues {
  name: string;
  tool_id: number;
  pattern: FacePattern;
  direction: CutDirection;
  stepover: number;
  multiple_depths: boolean;
  max_stepdown: number;
  overhang: number;
  angle: number;
}

export function faceFromValues(v: FaceValues, base?: FaceOp): FaceOp {
  return {
    type: "Face",
    name: v.name,
    tool_id: v.tool_id,
    enabled: base?.enabled ?? true,
    heights: heightsFromValues(v, base?.heights),
    passes: {
      max_stepdown: v.multiple_depths ? known(v.max_stepdown, base?.passes.max_stepdown) : 0,
      stepover: v.stepover,
      stock_to_leave_wall: 0,
      stock_to_leave_floor: base?.passes.stock_to_leave_floor ?? 0,
      finishing_passes: 0,
      finishing_stepover: 0,
      direction: v.direction,
    },
    linking: base
      ? structuredClone(base.linking)
      : { lead_in: { type: "None" }, lead_out: { type: "None" }, ramp: { type: "Plunge" }, stay_down_distance: 0 },
    geometry_refs: [],
    pattern: v.pattern,
    overhang: v.overhang,
    angle: known(v.angle, base?.angle),
  };
}

export function faceToValues(op: FaceOp): FaceValues {
  return {
    ...heightsToValues(op.heights),
    name: op.name,
    tool_id: op.tool_id,
    pattern: op.pattern,
    direction: op.passes.direction,
    stepover: op.passes.stepover,
    multiple_depths: op.passes.max_stepdown > 0,
    max_stepdown: op.passes.max_stepdown > 0 ? op.passes.max_stepdown : NaN,
    overhang: op.overhang,
    angle: op.angle,
  };
}

/** New facing ops go down to the drawing top (depth 0): the stock above it
 *  is what facing removes. Stepover and overhang are left to the user. */
export function defaultFaceValues(name: string, tool_id: number): FaceValues {
  return {
    name,
    tool_id,
    pattern: "Raster",
    direction: "Climb",
    depth: 0,
    stepover: NaN,
    multiple_depths: false,
    max_stepdown: NaN,
    overhang: NaN,
    angle: 0,
    ...DEFAULT_HEIGHTS,
  };
}

export function faceFormLimitations(op: FaceOp): string[] {
  return heightLimitations(op.heights);
}

// ------------------------------------------------------------ M5 shared ----

const NO_PASSES: Passes = {
  max_stepdown: 0,
  stepover: 0,
  stock_to_leave_wall: 0,
  stock_to_leave_floor: 0,
  finishing_passes: 0,
  finishing_stepover: 0,
  direction: "Climb",
};

/** These ops plunge and cut on (or helix along) the geometry: no leads or
 *  ramps. Editing keeps whatever linking an op already had. */
const plainLinking = (base?: { linking: Linking }): Linking =>
  base
    ? structuredClone(base.linking)
    : { lead_in: { type: "None" }, lead_out: { type: "None" }, ramp: { type: "Plunge" }, stay_down_distance: 0 };

/** Fields the M5 forms share. */
interface OpBase {
  name: string;
  tool_id: number;
}

function commonOf(v: OpBase, base: { enabled: boolean } | undefined, refs: number[]) {
  return { name: v.name, tool_id: v.tool_id, enabled: base?.enabled ?? true, geometry_refs: [...refs] };
}

/** Engrave and Chamfer take their depth from the tool and settings, not the
 *  bottom height; it is stored as 0 below the drawing (unused). */
type RapidHeights = Omit<HeightValues, "depth">;

// ------------------------------------------------------------------ bore ----

export interface BoreValues extends HeightValues, OpBase {
  direction: CutDirection;
  pitch: number;
  finishing_pass: boolean;
  finishing_stepover: number;
  stock_to_leave_wall: number;
  stock_to_leave_floor: number;
}

export function boreFromValues(v: BoreValues, refs: number[], base?: BoreOp): BoreOp {
  const b = base?.passes ?? NO_PASSES;
  return {
    type: "Bore",
    ...commonOf(v, base, refs),
    heights: heightsFromValues(v, base?.heights),
    passes: {
      ...structuredClone(b),
      stock_to_leave_wall: v.stock_to_leave_wall,
      stock_to_leave_floor: v.stock_to_leave_floor,
      finishing_stepover: known(v.finishing_stepover, b.finishing_stepover),
      direction: v.direction,
    },
    linking: plainLinking(base),
    pitch: v.pitch,
    finishing_pass: v.finishing_pass,
  };
}

export function boreToValues(op: BoreOp): BoreValues {
  return {
    ...heightsToValues(op.heights),
    name: op.name,
    tool_id: op.tool_id,
    direction: op.passes.direction,
    pitch: op.pitch,
    finishing_pass: op.finishing_pass,
    finishing_stepover: op.finishing_pass ? op.passes.finishing_stepover : NaN,
    stock_to_leave_wall: op.passes.stock_to_leave_wall,
    stock_to_leave_floor: op.passes.stock_to_leave_floor,
  };
}

export function defaultBoreValues(name: string, tool_id: number): BoreValues {
  return {
    name,
    tool_id,
    direction: "Climb",
    depth: NaN,
    pitch: NaN,
    finishing_pass: false,
    finishing_stepover: NaN,
    stock_to_leave_wall: 0,
    stock_to_leave_floor: 0,
    ...DEFAULT_HEIGHTS,
  };
}

// ----------------------------------------------------------- slot, trace ----

/** Slot and Trace: tool center on the line, optional step-down. */
export interface PathValues extends HeightValues, OpBase {
  multiple_depths: boolean;
  max_stepdown: number;
  stock_to_leave_floor: number;
}

function pathPasses(v: { multiple_depths: boolean; max_stepdown: number }, base?: Passes): Passes {
  const b = base ?? NO_PASSES;
  return {
    ...structuredClone(b),
    max_stepdown: v.multiple_depths ? known(v.max_stepdown, b.max_stepdown) : 0,
  };
}

function pathOp<T extends "Slot" | "Trace">(type: T, v: PathValues, refs: number[], base?: SlotOp | TraceOp) {
  return {
    type,
    ...commonOf(v, base, refs),
    heights: heightsFromValues(v, base?.heights),
    passes: { ...pathPasses(v, base?.passes), stock_to_leave_floor: v.stock_to_leave_floor },
    linking: plainLinking(base),
  };
}

export const slotFromValues = (v: PathValues, refs: number[], base?: SlotOp): SlotOp => pathOp("Slot", v, refs, base);
export const traceFromValues = (v: PathValues, refs: number[], base?: TraceOp): TraceOp =>
  pathOp("Trace", v, refs, base);

export function pathToValues(op: SlotOp | TraceOp): PathValues {
  const sd = op.passes.max_stepdown;
  return {
    ...heightsToValues(op.heights),
    name: op.name,
    tool_id: op.tool_id,
    multiple_depths: sd > 0,
    max_stepdown: sd > 0 ? sd : NaN,
    stock_to_leave_floor: op.passes.stock_to_leave_floor,
  };
}

export function defaultPathValues(name: string, tool_id: number): PathValues {
  return {
    name,
    tool_id,
    depth: NaN,
    multiple_depths: false,
    max_stepdown: NaN,
    stock_to_leave_floor: 0,
    ...DEFAULT_HEIGHTS,
  };
}

// --------------------------------------------------------------- engrave ----

export interface EngraveValues extends RapidHeights, OpBase {
  target: EngraveTarget["type"];
  /** Cut width at the surface (Width target). */
  width: number;
  /** Tip depth below the drawing (Depth target). */
  engrave_depth: number;
  multiple_depths: boolean;
  max_stepdown: number;
}

export function engraveFromValues(v: EngraveValues, refs: number[], base?: EngraveOp): EngraveOp {
  const t = base?.target;
  const target: EngraveTarget =
    v.target === "Width"
      ? { type: "Width", width: known(v.width, t?.type === "Width" ? t.width : 0) }
      : { type: "Depth", depth: known(v.engrave_depth, t?.type === "Depth" ? t.depth : 0) };
  return {
    type: "Engrave",
    ...commonOf(v, base, refs),
    heights: heightsFromValues({ ...v, depth: 0 }, base?.heights),
    passes: pathPasses(v, base?.passes),
    linking: plainLinking(base),
    target,
  };
}

export function engraveToValues(op: EngraveOp): EngraveValues {
  const { clearance, retract, feed_height } = heightsToValues(op.heights);
  const t = op.target;
  const sd = op.passes.max_stepdown;
  return {
    clearance,
    retract,
    feed_height,
    name: op.name,
    tool_id: op.tool_id,
    target: t.type,
    width: t.type === "Width" ? t.width : NaN,
    engrave_depth: t.type === "Depth" ? t.depth : NaN,
    multiple_depths: sd > 0,
    max_stepdown: sd > 0 ? sd : NaN,
  };
}

export function defaultEngraveValues(name: string, tool_id: number): EngraveValues {
  return {
    name,
    tool_id,
    target: "Width",
    width: NaN,
    engrave_depth: NaN,
    multiple_depths: false,
    max_stepdown: NaN,
    ...DEFAULT_HEIGHTS,
  };
}

// --------------------------------------------------------------- chamfer ----

export interface ChamferValues extends RapidHeights, OpBase {
  direction: CutDirection;
  chamfer_width: number;
  tip_offset: number;
}

export function chamferFromValues(v: ChamferValues, refs: number[], base?: ChamferOp): ChamferOp {
  return {
    type: "Chamfer2D",
    ...commonOf(v, base, refs),
    heights: heightsFromValues({ ...v, depth: 0 }, base?.heights),
    passes: { ...structuredClone(base?.passes ?? NO_PASSES), direction: v.direction },
    linking: plainLinking(base),
    chamfer_width: v.chamfer_width,
    tip_offset: v.tip_offset,
  };
}

export function chamferToValues(op: ChamferOp): ChamferValues {
  const { clearance, retract, feed_height } = heightsToValues(op.heights);
  return {
    clearance,
    retract,
    feed_height,
    name: op.name,
    tool_id: op.tool_id,
    direction: op.passes.direction,
    chamfer_width: op.chamfer_width,
    tip_offset: op.tip_offset,
  };
}

export function defaultChamferValues(name: string, tool_id: number): ChamferValues {
  return {
    name,
    tool_id,
    direction: "Climb",
    chamfer_width: NaN,
    tip_offset: NaN,
    ...DEFAULT_HEIGHTS,
  };
}

/** Settings the M5 forms cannot show: height references (Engrave and
 *  Chamfer ignore the bottom). Leads and ramps are unused and kept. */
export function m5FormLimitations(op: { type: string; heights: Heights }): string[] {
  const all = heightLimitations(op.heights);
  return op.type === "Engrave" || op.type === "Chamfer2D" ? all.filter((l) => !l.startsWith("bottom")) : all;
}

// -------------------------------------------------------------- adaptive ----

export interface AdaptiveValues extends HeightValues, OpBase {
  direction: CutDirection;
  max_stepdown: number;
  optimal_load: number;
  min_cutting_radius: number;
  stock_to_leave_wall: number;
  stock_to_leave_floor: number;
  /** The helix entry: the only ramp 2D Adaptive takes. */
  helix_dia: number;
  helix_angle: number;
  stay_down_distance: number;
}

export function adaptiveFromValues(v: AdaptiveValues, refs: number[], base?: AdaptiveOp): AdaptiveOp {
  const b = base?.passes ?? NO_PASSES;
  const prev = base?.linking.ramp.type === "Helix" ? base.linking.ramp : undefined;
  return {
    type: "Adaptive2D",
    ...commonOf(v, base, refs),
    heights: heightsFromValues(v, base?.heights),
    passes: {
      ...structuredClone(b),
      max_stepdown: v.max_stepdown,
      stock_to_leave_wall: v.stock_to_leave_wall,
      stock_to_leave_floor: v.stock_to_leave_floor,
      direction: v.direction,
    },
    linking: {
      ...plainLinking(base),
      ramp: { type: "Helix", dia: known(v.helix_dia, prev?.dia), angle: known(v.helix_angle, prev?.angle) },
      stay_down_distance: v.stay_down_distance,
    },
    optimal_load: v.optimal_load,
    min_cutting_radius: known(v.min_cutting_radius, base?.min_cutting_radius),
  };
}

export function adaptiveToValues(op: AdaptiveOp): AdaptiveValues {
  const r = op.linking.ramp;
  return {
    ...heightsToValues(op.heights),
    name: op.name,
    tool_id: op.tool_id,
    direction: op.passes.direction,
    max_stepdown: op.passes.max_stepdown,
    optimal_load: op.optimal_load,
    min_cutting_radius: op.min_cutting_radius,
    stock_to_leave_wall: op.passes.stock_to_leave_wall,
    stock_to_leave_floor: op.passes.stock_to_leave_floor,
    helix_dia: r.type === "Helix" ? r.dia : NaN,
    helix_angle: r.type === "Helix" ? r.angle : NaN,
    stay_down_distance: op.linking.stay_down_distance,
  };
}

/** No invented load, helix or depth: the user sets them for their tool. */
export function defaultAdaptiveValues(name: string, tool_id: number): AdaptiveValues {
  return {
    name,
    tool_id,
    direction: "Climb",
    depth: NaN,
    max_stepdown: NaN,
    optimal_load: NaN,
    min_cutting_radius: 0,
    stock_to_leave_wall: 0,
    stock_to_leave_floor: 0,
    helix_dia: NaN,
    helix_angle: NaN,
    stay_down_distance: 0,
    ...DEFAULT_HEIGHTS,
  };
}

/** Settings the form cannot show: height references; leads and finishing
 *  passes (2D Adaptive uses neither, and keeps them as they are). */
export function adaptiveFormLimitations(op: AdaptiveOp): string[] {
  const out = heightLimitations(op.heights);
  if (op.linking.lead_in.type !== "None" || op.linking.lead_out.type !== "None") out.push("leads (not used by 2D Adaptive)");
  if (op.passes.finishing_passes > 0) out.push("finishing passes (not used by 2D Adaptive)");
  return out;
}
