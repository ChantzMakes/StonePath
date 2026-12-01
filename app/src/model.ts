// TypeScript mirror of stonepath-core's serde model (stonepath-core/src/model).
// Field names and enum tags must match the Rust side exactly.

export interface P2 {
  x: number;
  y: number;
}
export interface P3 {
  x: number;
  y: number;
  z: number;
}

export type Units = "Mm" | "Inch";

export type Shape =
  | { type: "Polyline"; points: P2[]; closed: boolean }
  | { type: "Circle"; center: P2; radius: number };

/** Where a profile came from (step 4). Absent = the drawing (Dxf). */
export type ProfileSource = "Dxf" | "ModelFace" | "ModelEdgeChain" | "Silhouette" | "Section";

export interface Profile {
  id: number;
  layer: string;
  shape: Shape;
  source?: ProfileSource;
  /** Height of the profile (setup Z); absent = 0. */
  z?: number;
  /** A hole of a model: its bottom and whether it goes through. */
  hole?: { bottom: number; through: boolean; approximate: boolean } | null;
}

export type WcsOrigin =
  | "StockTopFrontLeft"
  | "StockTopCenter"
  | "StockBottomFrontLeft"
  | "ModelOrigin"
  /** Placed 3D model's top, min X / min Y corner, and top centre (step 3). */
  | "ModelTopFrontLeft"
  | "ModelTopCenter"
  /** `Setup.wcs_point`, picked in the viewport. */
  | "Point";

// ---------------------------------------------------- 3D models (step 3) ----

export type ModelKind = "Mesh" | "Brep";

export interface Box3 {
  min: P3;
  max: P3;
}

/** An imported model file (stonepath_core::model::ModelRef). */
export interface ModelRef {
  id: number;
  name: string;
  /** Desktop: full path. Browser: file name only. */
  path: string;
  hash: string;
  kind: ModelKind;
  units: string;
  units_assumed: boolean;
  /** In the file's own coordinates, mm. */
  bbox: Box3;
  visible: boolean;
}

export type AxisDir = "PosX" | "NegX" | "PosY" | "NegY" | "PosZ" | "NegZ";

export type Orientation = { type: "Axis"; up: AxisDir } | { type: "Face"; face: number; normal: P3 };

export type StockMode =
  | { type: "Relative"; side: number; top: number; bottom: number }
  | { type: "Fixed"; size: P3; offset: P3 };

export interface ModelPlacement {
  model_id: number;
  orientation: Orientation;
  /** Model → setup coordinates, 4×4 column-major (three.js Matrix4.elements). */
  transform: number[];
  /** The model's box in setup coordinates. */
  model_box: Box3;
  stock: StockMode;
}

export interface Stock {
  size: P3;
  min_corner: P3;
}

/** "Grbl": plain GRBL 1.1 for any sender (M0 tool changes). "StoneSender":
 * the same G-code plus StoneSender's job header and `Tn M6` tool changes. */
export type PostKind = "Grbl" | "StoneSender";

export interface PostConfig {
  kind: PostKind;
  decimals: number;
  line_numbers: boolean;
  /** Pause after each spindle start (G4), seconds; absent = none. */
  spin_up_secs?: number;
}

export interface Setup {
  name: string;
  wcs_origin: WcsOrigin;
  /** For wcs_origin "Point". */
  wcs_point?: P3;
  stock: Stock;
  post: PostConfig;
  /** The 3D model this setup machines, and how it is held. */
  placement?: ModelPlacement;
  operations: Operation[];
}

export type ToolKind =
  | { type: "FlatEndmill" }
  | { type: "BallEndmill" }
  | { type: "Chamfer"; angle: number }
  | { type: "Drill"; point_angle: number }
  | { type: "VBit"; angle: number; tip_dia: number };

export interface Feeds {
  rpm: number;
  cut: number;
  plunge: number;
  ramp: number;
}

export interface Tool {
  id: number;
  number: number;
  name: string;
  kind: ToolKind;
  diameter: number;
  flute_length: number;
  stickout: number;
  feeds: Feeds;
}

/** "Selection": the selected geometry's own height (a picked face's Z), shown
 *  as "Selected face". "HoleTop" / "HoleBottom": each hole's own (Drill, Bore). */
export type HeightFrom = "StockTop" | "StockBottom" | "ModelTop" | "ModelBottom" | "Selection" | "HoleTop" | "HoleBottom";
export interface HeightRef {
  from: HeightFrom;
  offset: number;
}
export interface Heights {
  clearance: HeightRef;
  retract: HeightRef;
  feed: HeightRef;
  top: HeightRef;
  bottom: HeightRef;
}

export type CutDirection = "Climb" | "Conventional";

export interface Passes {
  max_stepdown: number;
  stepover: number;
  stock_to_leave_wall: number;
  stock_to_leave_floor: number;
  finishing_passes: number;
  finishing_stepover: number;
  direction: CutDirection;
}

export type Lead = { type: "None" } | { type: "Arc"; radius: number; sweep: number } | { type: "Line"; len: number };

export type Ramp =
  | { type: "Plunge" }
  | { type: "Helix"; dia: number; angle: number }
  | { type: "Zigzag"; angle: number; len: number };

export interface Linking {
  lead_in: Lead;
  lead_out: Lead;
  ramp: Ramp;
  stay_down_distance: number;
}

export interface OpCommon {
  /** Unique within the project, non-zero once loaded (decision D49). New
   *  operations get one from the project commands. */
  id?: number;
  name: string;
  tool_id: number;
  enabled: boolean;
  heights: Heights;
  passes: Passes;
  linking: Linking;
  geometry_refs: number[];
  /** Geometry from 3D models (step 4); absent = none. */
  model_refs?: GeometryRef[];
}

// ------------------------------------------- model selections (step 4) ----

/** What a selection on a model is (stonepath_core::model::GeometryKind). */
export type GeometryKind =
  | { type: "FaceArea" }
  | { type: "FaceOutline" }
  | { type: "EdgeChain" }
  | { type: "Holes" }
  | { type: "Silhouette" }
  | { type: "Section"; z: number };

export interface Signature {
  normal: P3;
  size: number;
  centroid: P3;
}

export interface DerivedLoop {
  points: P3[];
  closed: boolean;
  island: boolean;
}

export interface DerivedHole {
  start: P3;
  axis: P3;
  length: number;
  radius: number;
  open_start: boolean;
  open_end: boolean;
  approximate: boolean;
}

/** A selection on a model, with what was derived from it (model
 *  coordinates), so the project generates without the model file. */
export interface GeometryRef {
  model_id: number;
  model_hash: string;
  kind: GeometryKind;
  /** Absent lists are empty (the Rust side leaves them out). */
  ids?: number[];
  signatures?: Signature[];
  loops?: DerivedLoop[];
  holes?: DerivedHole[];
  /** Silhouettes and sections: the placement they were taken with. */
  taken_with?: number[] | null;
  /** Set when "Replace model…" could not find it: the op shows Error. */
  missing?: string | null;
}

export type ContourSide = "Inside" | "Outside" | "Left" | "Right" | "On";

export type TabPlacement = { type: "Count"; count: number } | { type: "Spacing"; spacing: number };
export type TabShape = "Rectangular" | "Triangular";
export interface Tabs {
  placement: TabPlacement;
  width: number;
  height: number;
  shape: TabShape;
}

export interface ContourOp extends OpCommon {
  type: "Contour2D";
  side: ContourSide;
  tabs: Tabs | null;
  multiple_depths: boolean;
}

export interface PocketOp extends OpCommon {
  type: "Pocket2D";
  smoothing: boolean;
  min_ramp_dia: number;
  /** Only what earlier pockets in the setup left; absent = false. */
  rest_machining?: boolean;
}

export type DrillCycle = { type: "Simple" } | { type: "Peck"; q: number } | { type: "ChipBreak"; q: number; retract: number };

export interface DrillOp extends OpCommon {
  type: "Drill";
  diameter_filter: { min: number; max: number } | null;
  cycle: DrillCycle;
  dwell: number;
  canned_cycles: boolean;
}

export type FacePattern = "Raster" | "Spiral";

export interface FaceOp extends OpCommon {
  type: "Face";
  pattern: FacePattern;
  overhang: number;
  angle: number;
}

export interface BoreOp extends OpCommon {
  type: "Bore";
  /** Z drop per helical revolution, mm. */
  pitch: number;
  finishing_pass: boolean;
}

export interface SlotOp extends OpCommon {
  type: "Slot";
}

export interface TraceOp extends OpCommon {
  type: "Trace";
}

export type EngraveTarget = { type: "Width"; width: number } | { type: "Depth"; depth: number };

export interface EngraveOp extends OpCommon {
  type: "Engrave";
  target: EngraveTarget;
}

export interface ChamferOp extends OpCommon {
  type: "Chamfer2D";
  chamfer_width: number;
  tip_offset: number;
}

export interface AdaptiveOp extends OpCommon {
  type: "Adaptive2D";
  /** Target radial engagement, mm. */
  optimal_load: number;
  /** Tightest turn into the material, as a path radius (0 = any). */
  min_cutting_radius: number;
}

export type Operation =
  | ContourOp
  | PocketOp
  | DrillOp
  | FaceOp
  | BoreOp
  | SlotOp
  | TraceOp
  | EngraveOp
  | ChamferOp
  | AdaptiveOp;

/** Motion limits for the cycle-time estimate (GRBL's $110-$112, $120-$122, $11). */
export interface Machine {
  /** mm/min */
  rapid_xy: number;
  rapid_z: number;
  /** mm/s²; 0 = ignore acceleration */
  accel_xy: number;
  accel_z: number;
  /** mm */
  junction_deviation: number;
  /** seconds per manual tool change */
  tool_change_secs: number;
  /** Travel X, Y, Z in mm, for the job-size check; absent = not checked. */
  envelope?: [number, number, number];
  /** Name of the StoneSender profile these limits came from. */
  profile?: string;
}

export interface Project {
  format_version: number;
  units: Units;
  setups: Setup[];
  tools: Tool[];
  geometry: Profile[];
  /** Imported 3D models; absent in older files. */
  models?: ModelRef[];
  /** Absent until the user enters machine limits. */
  machine?: Machine;
}

// ------------------------------------------------- backend response types ----

export type MoveKind = "Rapid" | "Feed" | "Plunge" | "Ramp" | "LeadIn" | "LeadOut" | "Retract" | "Dwell";
/** Kinds drawn in the preview (dwells have no extent). */
export const MOVE_KINDS: Exclude<MoveKind, "Dwell">[] = ["Rapid", "Retract", "Plunge", "Ramp", "LeadIn", "Feed", "LeadOut"];

export interface PreviewRun {
  kind: MoveKind;
  points: P3[];
}
export interface PreviewPath {
  op_id: number;
  op_name: string;
  tool_id: number;
  runs: PreviewRun[];
}
export interface Issue {
  severity: "Warning" | "Error";
  op: string;
  /** The operation's id, when the issue belongs to one. */
  op_id: number | null;
  move_index: number | null;
  message: string;
}
export interface OpTime {
  op_name: string;
  tool_id: number;
  secs: number;
}
export interface Estimate {
  total_secs: number;
  cutting_secs: number;
  rapid_secs: number;
  dwell_secs: number;
  tool_change_secs: number;
  tool_changes: number;
  cut_length: number;
  rapid_length: number;
  ops: OpTime[];
  rapid_known: boolean;
  accel: boolean;
}
export interface GenerateResponse {
  paths: PreviewPath[];
  issues: Issue[];
  gcode: string | null;
  estimate: Estimate;
}
export interface SimInfo {
  duration: number;
  nx: number;
  ny: number;
  cell: number;
  origin: P2;
  top: number;
  bottom: number;
  ops: string[];
}
export interface CellRect {
  i0: number;
  j0: number;
  i1: number;
  j1: number;
}
export interface SimFrame {
  t: number;
  pos: P3;
  path: number;
  tool_id: number;
  kind: MoveKind;
  /** Heights as base64 little-endian f32, row by row. */
  patch: { rect: CellRect; z: string } | null;
}
export interface ImportResult {
  profiles: Profile[];
  scale: number;
  warnings: string[];
}
export interface Outline {
  id: number;
  points: P2[];
}

// ------------------------------------------------------------ factories ----

export const PROJECT_FORMAT_VERSION = 1;

export function newProject(): Project {
  return { format_version: PROJECT_FORMAT_VERSION, units: "Mm", setups: [], tools: [], geometry: [] };
}

export interface BBox2 {
  min: P2;
  max: P2;
}

export function profileBBox(p: Profile): BBox2 {
  if (p.shape.type === "Circle") {
    const { center: c, radius: r } = p.shape;
    return { min: { x: c.x - r, y: c.y - r }, max: { x: c.x + r, y: c.y + r } };
  }
  const xs = p.shape.points.map((q) => q.x);
  const ys = p.shape.points.map((q) => q.y);
  return { min: { x: Math.min(...xs), y: Math.min(...ys) }, max: { x: Math.max(...xs), y: Math.max(...ys) } };
}

export function geometryBBox(ps: Profile[]): BBox2 | null {
  if (ps.length === 0) return null;
  return ps.map(profileBBox).reduce((a, b) => ({
    min: { x: Math.min(a.min.x, b.min.x), y: Math.min(a.min.y, b.min.y) },
    max: { x: Math.max(a.max.x, b.max.x), y: Math.max(a.max.y, b.max.y) },
  }));
}

/** Stock around the geometry with `margin` on every side; its top sits
 *  `topAbove` above the model top (Z = 0). */
export function stockAround(b: BBox2, margin: number, thickness: number, topAbove = 0): Stock {
  return {
    size: { x: b.max.x - b.min.x + 2 * margin, y: b.max.y - b.min.y + 2 * margin, z: thickness },
    min_corner: { x: b.min.x - margin, y: b.min.y - margin, z: topAbove - thickness },
  };
}

/** Mirror of `stonepath_core::cam::wcs_origin`. */
export function wcsOrigin(s: Setup): P3 {
  const k = s.stock;
  const top = k.min_corner.z + k.size.z;
  switch (s.wcs_origin) {
    case "StockTopFrontLeft":
      return { x: k.min_corner.x, y: k.min_corner.y, z: top };
    case "StockTopCenter":
      return { x: k.min_corner.x + k.size.x / 2, y: k.min_corner.y + k.size.y / 2, z: top };
    case "StockBottomFrontLeft":
      return { x: k.min_corner.x, y: k.min_corner.y, z: k.min_corner.z };
    case "ModelOrigin":
      return { x: 0, y: 0, z: 0 };
    case "ModelTopFrontLeft": {
      const b = s.placement?.model_box;
      return b ? { x: b.min.x, y: b.min.y, z: b.max.z } : { x: k.min_corner.x, y: k.min_corner.y, z: top };
    }
    case "ModelTopCenter": {
      const b = s.placement?.model_box;
      return b
        ? { x: (b.min.x + b.max.x) / 2, y: (b.min.y + b.max.y) / 2, z: b.max.z }
        : { x: k.min_corner.x + k.size.x / 2, y: k.min_corner.y + k.size.y / 2, z: top };
    }
    case "Point":
      return s.wcs_point ?? { x: 0, y: 0, z: 0 };
  }
}

export function nextId(items: { id: number }[]): number {
  return items.reduce((m, t) => Math.max(m, t.id), 0) + 1;
}

const fmt = (v: number) => (Math.round(v * 1000) / 1000).toString();

export function describeProfile(p: Profile): string {
  if (p.shape.type === "Circle") {
    const c = p.shape.center;
    return `Circle Ø${fmt(p.shape.radius * 2)} at (${fmt(c.x)}, ${fmt(c.y)})`;
  }
  const b = profileBBox(p);
  const kind = p.shape.closed ? "Closed" : "Open";
  return `${kind} chain, ${fmt(b.max.x - b.min.x)} × ${fmt(b.max.y - b.min.y)}`;
}

export function isClosed(p: Profile): boolean {
  return p.shape.type === "Circle" || p.shape.closed;
}

// ------------------------------------------------- form value converters ----
// Forms work on flat value records; these turn them into model objects and
// back. Kept pure so tests can check they produce exactly the Rust schema.

/** Tool kinds the tool form can create. */
export type ToolKindName = ToolKind["type"];

export interface ToolValues {
  number: number;
  name: string;
  kind: ToolKindName;
  /** Drills only. */
  point_angle: number;
  /** V-bits and chamfer mills: full included angle. */
  angle: number;
  /** V-bits only. */
  tip_dia: number;
  diameter: number;
  flute_length: number;
  stickout: number;
  rpm: number;
  cut: number;
  plunge: number;
  ramp: number;
}

export function toolFromValues(id: number, v: ToolValues, base?: Tool): Tool {
  const b = base?.kind;
  const prevPoint = b?.type === "Drill" ? b.point_angle : 0;
  const prevAngle = b?.type === "VBit" || b?.type === "Chamfer" ? b.angle : 0;
  const prevTip = b?.type === "VBit" ? b.tip_dia : 0;
  let kind: ToolKind;
  switch (v.kind) {
    case "Drill":
      kind = { type: "Drill", point_angle: known(v.point_angle, prevPoint) };
      break;
    case "VBit":
      kind = { type: "VBit", angle: known(v.angle, prevAngle), tip_dia: known(v.tip_dia, prevTip) };
      break;
    case "Chamfer":
      kind = { type: "Chamfer", angle: known(v.angle, prevAngle) };
      break;
    default:
      kind = { type: v.kind };
  }
  return {
    id,
    number: v.number,
    name: v.name,
    kind,
    diameter: v.diameter,
    flute_length: v.flute_length,
    stickout: v.stickout,
    feeds: { rpm: v.rpm, cut: v.cut, plunge: v.plunge, ramp: v.ramp },
  };
}

export function toolToValues(t: Tool): ToolValues {
  return {
    number: t.number,
    name: t.name,
    kind: t.kind.type,
    point_angle: t.kind.type === "Drill" ? t.kind.point_angle : NaN,
    angle: t.kind.type === "VBit" || t.kind.type === "Chamfer" ? t.kind.angle : NaN,
    tip_dia: t.kind.type === "VBit" ? t.kind.tip_dia : NaN,
    diameter: t.diameter,
    flute_length: t.flute_length,
    stickout: t.stickout,
    ...t.feeds,
  };
}

export interface SetupValues {
  name: string;
  wcs_origin: WcsOrigin;
  size_x: number;
  size_y: number;
  thickness: number;
  min_x: number;
  min_y: number;
  /** Stock top above the model top (Z = 0). */
  top_above: number;
  decimals: number;
  /** Absent = plain GRBL. */
  post_kind?: PostKind;
  /** Seconds; absent, NaN or 0 = no pause. */
  spin_up_secs?: number;
}

export function setupFromValues(v: SetupValues, operations: Operation[] = []): Setup {
  return {
    name: v.name,
    wcs_origin: v.wcs_origin,
    stock: {
      size: { x: v.size_x, y: v.size_y, z: v.thickness },
      min_corner: { x: v.min_x, y: v.min_y, z: v.top_above - v.thickness },
    },
    post: {
      kind: v.post_kind ?? "Grbl",
      decimals: v.decimals,
      line_numbers: false,
      ...(v.spin_up_secs && v.spin_up_secs > 0 ? { spin_up_secs: v.spin_up_secs } : {}),
    },
    operations,
  };
}

export function setupToValues(s: Setup): SetupValues {
  const k = s.stock;
  return {
    name: s.name,
    wcs_origin: s.wcs_origin,
    size_x: k.size.x,
    size_y: k.size.y,
    thickness: k.size.z,
    min_x: k.min_corner.x,
    min_y: k.min_corner.y,
    top_above: round6(k.min_corner.z + k.size.z),
    decimals: s.post.decimals,
    post_kind: s.post.kind,
    spin_up_secs: s.post.spin_up_secs ?? 0,
  };
}

const round6 = (v: number) => Math.round(v * 1e6) / 1e6;

export type LeadType = "None" | "Arc" | "Line";

export type TabPlacementName = "Count" | "Spacing";

export interface ContourValues extends HeightValues {
  name: string;
  tool_id: number;
  side: ContourSide;
  direction: CutDirection;
  multiple_depths: boolean;
  max_stepdown: number;
  stock_to_leave_wall: number;
  stock_to_leave_floor: number;
  finishing_passes: number;
  finishing_stepover: number;
  lead: LeadType;
  /** Arc radius or line length; used for both lead-in and lead-out. */
  lead_size: number;
  tabs: boolean;
  tab_placement: TabPlacementName;
  tab_count: number;
  tab_spacing: number;
  tab_width: number;
  tab_height: number;
  tab_shape: TabShape;
  stay_down_distance: number;
}

function tabsFromValues(v: ContourValues, base: Tabs | null): Tabs | null {
  if (!v.tabs) return null;
  const p = base?.placement;
  const placement: TabPlacement =
    v.tab_placement === "Count"
      ? { type: "Count", count: known(v.tab_count, p?.type === "Count" ? p.count : 0) }
      : { type: "Spacing", spacing: known(v.tab_spacing, p?.type === "Spacing" ? p.spacing : 0) };
  return {
    placement,
    width: known(v.tab_width, base?.width),
    height: known(v.tab_height, base?.height),
    shape: v.tab_shape,
  };
}

/** Hidden form fields come back as NaN (JSON would turn them into null);
 *  keep the previous value, else 0. */
export const known = (v: number, prev = 0) => (Number.isNaN(v) ? prev : v);

/** Heights every operation form edits: offsets above the stock top, and a
 *  depth below the drawing (model top). */
export interface HeightValues {
  /** Cut depth below the model top, positive down. */
  depth: number;
  clearance: number;
  retract: number;
  feed_height: number;
  /** What the bottom is measured from (step 4); absent = the model top. */
  depth_from?: HeightFrom | string;
  /** The bottom's offset below `depth_from` when that isn't the model top
   *  (0 = at it, negative = above it). */
  depth_below?: number;
}

/** Fusion-like rapid heights above the stock top; depth left to the user. */
export const DEFAULT_HEIGHTS: Omit<HeightValues, "depth"> = { clearance: 10, retract: 5, feed_height: 2 };

/** Heights from form values; base keeps the top reference when editing. */
export function heightsFromValues(v: HeightValues, base?: Heights): Heights {
  const h: Heights = base
    ? structuredClone(base)
    : {
        clearance: { from: "StockTop", offset: 0 },
        retract: { from: "StockTop", offset: 0 },
        feed: { from: "StockTop", offset: 0 },
        top: { from: "StockTop", offset: 0 },
        bottom: { from: "ModelTop", offset: 0 },
      };
  h.clearance = { from: "StockTop", offset: v.clearance };
  h.retract = { from: "StockTop", offset: v.retract };
  h.feed = { from: "StockTop", offset: v.feed_height };
  const from = (v.depth_from || "ModelTop") as HeightFrom;
  const d = from === "ModelTop" ? v.depth : known(v.depth_below ?? 0, 0);
  h.bottom = { from, offset: d === 0 ? 0 : -d };
  return h;
}

export function heightsToValues(h: Heights): HeightValues {
  const d = h.bottom.offset === 0 ? 0 : -h.bottom.offset;
  const v: HeightValues = {
    depth: h.bottom.from === "ModelTop" ? d : NaN,
    clearance: h.clearance.offset,
    retract: h.retract.offset,
    feed_height: h.feed.offset,
  };
  if (h.bottom.from !== "ModelTop") {
    v.depth_from = h.bottom.from;
    v.depth_below = d;
  }
  return v;
}

/** Where an operation's bottom can be measured from, with the words the
 *  forms use. Hole top and bottom only apply to Drill and Bore. */
export const DEPTH_FROM: [HeightFrom, string][] = [
  ["ModelTop", "Model top (depth below drawing)"],
  ["Selection", "Selected face"],
  ["ModelBottom", "Model bottom"],
  ["HoleTop", "Hole top"],
  ["HoleBottom", "Hole bottom"],
];

/** Height references the forms cannot show faithfully. */
export function heightLimitations(h: Heights): string[] {
  const out: string[] = [];
  for (const k of ["clearance", "retract", "feed", "top"] as const) {
    if (h[k].from !== "StockTop") out.push(`${k} height is measured from ${h[k].from}`);
  }
  if (h.top.offset !== 0) out.push("top height has an offset");
  if (h.bottom.from === "StockTop" || h.bottom.from === "StockBottom") out.push(`bottom height is measured from ${h.bottom.from}`);
  return out;
}

/** Lead settings the forms cannot show (they use one lead for in and out). */
export function leadLimitations(l: Linking): string[] {
  const out: string[] = [];
  if (JSON.stringify(l.lead_in) !== JSON.stringify(l.lead_out)) out.push("lead-in and lead-out differ");
  if (l.lead_in.type === "Arc" && l.lead_in.sweep !== 90) out.push("lead arc sweep is not 90°");
  return out;
}

export function leadSize(l: Lead): number {
  return l.type === "Arc" ? l.radius : l.type === "Line" ? l.len : 0;
}

export function leadOf(t: LeadType, size: number): Lead {
  switch (t) {
    case "None":
      return { type: "None" };
    case "Arc":
      return { type: "Arc", radius: size, sweep: 90 };
    case "Line":
      return { type: "Line", len: size };
  }
}

/** Build a contour op. base keeps fields the form does not show (ramp,
 *  stepover, enabled, custom height references) when editing. */
export function contourFromValues(v: ContourValues, geometry_refs: number[], base?: ContourOp): ContourOp {
  const h = heightsFromValues(v, base?.heights);
  const prevLead = base?.linking.lead_in;
  const lead = leadOf(v.lead, known(v.lead_size, prevLead ? leadSize(prevLead) : 0));
  return {
    type: "Contour2D",
    name: v.name,
    tool_id: v.tool_id,
    enabled: base?.enabled ?? true,
    heights: h,
    passes: {
      max_stepdown: known(v.max_stepdown, base?.passes.max_stepdown),
      stepover: base?.passes.stepover ?? 0,
      stock_to_leave_wall: v.stock_to_leave_wall,
      stock_to_leave_floor: v.stock_to_leave_floor,
      finishing_passes: v.finishing_passes,
      finishing_stepover: known(v.finishing_stepover, base?.passes.finishing_stepover),
      direction: v.direction,
    },
    linking: {
      lead_in: lead,
      lead_out: structuredClone(lead),
      ramp: base?.linking.ramp ?? { type: "Plunge" },
      stay_down_distance: known(v.stay_down_distance, base?.linking.stay_down_distance),
    },
    geometry_refs: [...geometry_refs],
    side: v.side,
    tabs: tabsFromValues(v, base?.tabs ?? null),
    multiple_depths: v.multiple_depths,
  };
}

export function contourToValues(op: ContourOp): ContourValues {
  const l = op.linking.lead_in;
  const t = op.tabs;
  return {
    ...heightsToValues(op.heights),
    name: op.name,
    tool_id: op.tool_id,
    side: op.side,
    direction: op.passes.direction,
    multiple_depths: op.multiple_depths,
    max_stepdown: op.passes.max_stepdown,
    stock_to_leave_wall: op.passes.stock_to_leave_wall,
    stock_to_leave_floor: op.passes.stock_to_leave_floor,
    finishing_passes: op.passes.finishing_passes,
    finishing_stepover: op.passes.finishing_stepover,
    lead: l.type,
    lead_size: leadSize(l),
    tabs: t !== null,
    tab_placement: t?.placement.type ?? "Count",
    tab_count: t?.placement.type === "Count" ? t.placement.count : NaN,
    tab_spacing: t?.placement.type === "Spacing" ? t.placement.spacing : NaN,
    tab_width: t?.width ?? NaN,
    tab_height: t?.height ?? NaN,
    tab_shape: t?.shape ?? "Rectangular",
    stay_down_distance: op.linking.stay_down_distance,
  };
}

/** Settings the contour form cannot show faithfully. */
export function contourFormLimitations(op: ContourOp): string[] {
  return [...heightLimitations(op.heights), ...leadLimitations(op.linking)];
}

/** Defaults offered for a new contour: Fusion-like heights; depth and
 *  stepdown left for the user unless a sensible value is derivable. */
export function defaultContourValues(name: string, tool_id: number, side: ContourSide): ContourValues {
  return {
    name,
    tool_id,
    side,
    direction: "Climb",
    depth: NaN,
    multiple_depths: true,
    max_stepdown: NaN,
    stock_to_leave_wall: 0,
    stock_to_leave_floor: 0,
    finishing_passes: 0,
    finishing_stepover: 0,
    lead: "Arc",
    lead_size: NaN,
    tabs: false,
    tab_placement: "Count",
    tab_count: NaN,
    tab_spacing: NaN,
    tab_width: NaN,
    tab_height: NaN,
    tab_shape: "Rectangular",
    stay_down_distance: 0,
    ...DEFAULT_HEIGHTS,
  };
}

export function opTypeName(op: Operation): string {
  const names: Record<Operation["type"], string> = {
    Face: "Face",
    Contour2D: "2D Contour",
    Pocket2D: "2D Pocket",
    Drill: "Drill",
    Bore: "Bore",
    Slot: "Slot",
    Trace: "Trace",
    Engrave: "Engrave",
    Chamfer2D: "2D Chamfer",
    Adaptive2D: "2D Adaptive",
  };
  return names[op.type];
}
