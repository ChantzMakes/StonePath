// How a setup holds a 3D model (M2 plan, step 3, "Setup placement"):
// which way up it is, where the stock is, and so the model-to-setup
// transform every derived geometry and toolpath works in.
//
// The transform is a rotation that puts the chosen "up" on +Z, then a Z
// shift that puts the model's top at Z 0 (as a 2D drawing's top is). X and Y
// are kept, so a model already the right way up keeps its coordinates.

import type { AxisDir, Box3, ModelPlacement, Orientation, P3, Stock, StockMode } from "../model";

/** 3×3 rotation, row-major. */
type Mat3 = [number, number, number, number, number, number, number, number, number];

const AXIS_ROT: Record<AxisDir, Mat3> = {
  PosZ: [1, 0, 0, 0, 1, 0, 0, 0, 1],
  // 180° about X.
  NegZ: [1, 0, 0, 0, -1, 0, 0, 0, -1],
  // +90° about X: +Y → +Z.
  PosY: [1, 0, 0, 0, 0, -1, 0, 1, 0],
  // −90° about X: −Y → +Z.
  NegY: [1, 0, 0, 0, 0, 1, 0, -1, 0],
  // −90° about Y: +X → +Z.
  PosX: [0, 0, -1, 0, 1, 0, 1, 0, 0],
  // +90° about Y: −X → +Z.
  NegX: [0, 0, 1, 0, 1, 0, -1, 0, 0],
};

export const AXIS_LABELS: Record<AxisDir, string> = {
  PosZ: "+Z up (as modelled)",
  NegZ: "−Z up (upside down)",
  PosY: "+Y up",
  NegY: "−Y up",
  PosX: "+X up",
  NegX: "−X up",
};

/** The shortest rotation taking unit vector `n` to +Z. */
function rotateToZ(n: P3): Mat3 {
  const l = Math.hypot(n.x, n.y, n.z) || 1;
  const [x, y, z] = [n.x / l, n.y / l, n.z / l];
  if (z > 1 - 1e-12) return AXIS_ROT.PosZ;
  if (z < -1 + 1e-12) return AXIS_ROT.NegZ;
  // Axis k = n × Z = (y, −x, 0), angle θ with cos θ = z (Rodrigues).
  const s = Math.hypot(x, y);
  const [kx, ky] = [y / s, -x / s];
  const c = z;
  const t = 1 - c;
  return [
    c + kx * kx * t,
    kx * ky * t,
    ky * s,
    ky * kx * t,
    c + ky * ky * t,
    -kx * s,
    -ky * s,
    kx * s,
    c,
  ];
}

export function rotationOf(o: Orientation): Mat3 {
  return o.type === "Axis" ? AXIS_ROT[o.up] : rotateToZ(o.normal);
}

const rot = (r: Mat3, x: number, y: number, z: number): [number, number, number] => [
  r[0] * x + r[1] * y + r[2] * z,
  r[3] * x + r[4] * y + r[5] * z,
  r[6] * x + r[7] * y + r[8] * z,
];

/** The 8 corners of a box. */
export function corners(b: Box3): P3[] {
  const out: P3[] = [];
  for (const x of [b.min.x, b.max.x]) for (const y of [b.min.y, b.max.y]) for (const z of [b.min.z, b.max.z]) out.push({ x, y, z });
  return out;
}

/** Model points as a flat xyz array (a mesh's positions) or a list. */
export type Points = ArrayLike<number> | P3[];

function forEachPoint(pts: Points, f: (x: number, y: number, z: number) => void) {
  if (Array.isArray(pts) && pts.length && typeof pts[0] === "object") for (const p of pts as P3[]) f(p.x, p.y, p.z);
  else {
    const a = pts as ArrayLike<number>;
    for (let i = 0; i + 2 < a.length; i += 3) f(a[i], a[i + 1], a[i + 2]);
  }
}

/** Transform and placed box for `orientation`, from the model's points
 *  (any set whose box is the model's: the mesh, or for an axis orientation
 *  the 8 corners of its box). */
export function place(orientation: Orientation, pts: Points): { transform: number[]; model_box: Box3 } {
  const r = rotationOf(orientation);
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  forEachPoint(pts, (x, y, z) => {
    const q = rot(r, x, y, z);
    for (let k = 0; k < 3; k++) {
      min[k] = Math.min(min[k], q[k]);
      max[k] = Math.max(max[k], q[k]);
    }
  });
  if (!Number.isFinite(min[0])) throw new Error("The model has no geometry to place");
  const dz = -max[2];
  // Column-major 4×4 (three.js Matrix4.elements).
  const transform = [r[0], r[3], r[6], 0, r[1], r[4], r[7], 0, r[2], r[5], r[8], 0, 0, 0, dz, 1];
  const round = (v: number) => Math.round(v * 1e9) / 1e9;
  return {
    transform: transform.map(round),
    model_box: {
      min: { x: round(min[0]), y: round(min[1]), z: round(min[2] + dz) },
      max: { x: round(max[0]), y: round(max[1]), z: 0 },
    },
  };
}

/** Apply a placement transform to a point. */
export function applyTransform(m: number[], p: P3): P3 {
  return {
    x: m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
    y: m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
    z: m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
  };
}

/** The stock box for a placed model. */
export function stockFor(model: Box3, mode: StockMode): Stock {
  if (mode.type === "Relative") {
    const { side, top, bottom } = mode;
    return {
      size: {
        x: model.max.x - model.min.x + 2 * side,
        y: model.max.y - model.min.y + 2 * side,
        z: model.max.z - model.min.z + top + bottom,
      },
      min_corner: { x: model.min.x - side, y: model.min.y - side, z: model.min.z - bottom },
    };
  }
  return {
    size: { ...mode.size },
    min_corner: { x: model.min.x - mode.offset.x, y: model.min.y - mode.offset.y, z: model.min.z - mode.offset.z },
  };
}

/** Why a stock mode can't be used, or null. */
export function stockModeError(model: Box3, mode: StockMode): string | null {
  const bad = (v: number) => !Number.isFinite(v);
  if (mode.type === "Relative") {
    const { side, top, bottom } = mode;
    if ([side, top, bottom].some(bad)) return "Enter every stock offset";
    if (side < 0 || top < 0 || bottom < 0) return "Stock offsets can't be negative: the stock must hold the whole model";
    return null;
  }
  const { size, offset } = mode;
  if ([size.x, size.y, size.z, offset.x, offset.y, offset.z].some(bad)) return "Enter the stock size and the model's position in it";
  const dims: [keyof P3, string][] = [
    ["x", "X"],
    ["y", "Y"],
    ["z", "Z"],
  ];
  for (const [k, name] of dims) {
    const need = model.max[k] - model.min[k];
    if (size[k] <= 0) return `Stock ${name} must be more than 0 mm`;
    if (offset[k] < -1e-9 || offset[k] + need > size[k] + 1e-9)
      return `The model doesn't fit in the stock along ${name}: it needs ${round3(need)} mm from offset ${round3(offset[k])} mm in ${round3(size[k])} mm`;
  }
  return null;
}

const round3 = (v: number) => Math.round(v * 1000) / 1000;

/** A complete placement, or an error to show. */
export function makePlacement(
  model_id: number,
  orientation: Orientation,
  stock: StockMode,
  pts: Points,
): { placement: ModelPlacement; stock: Stock } {
  const { transform, model_box } = place(orientation, pts);
  const err = stockModeError(model_box, stock);
  if (err) throw new Error(err);
  return { placement: { model_id, orientation, transform, model_box, stock }, stock: stockFor(model_box, stock) };
}
