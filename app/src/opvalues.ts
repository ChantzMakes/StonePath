// Form values ↔ model for Pocket, Drill and Face (Contour lives in model.ts).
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
  type CutDirection,
  type DrillCycle,
  type DrillOp,
  type FaceOp,
  type FacePattern,
  type HeightValues,
  type LeadType,
  type PocketOp,
  type Ramp,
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
