// A model's display mesh, decoded from the backend's binary buffer
// (stonepath-model `DisplayMesh::encode`, magic "SPM1"), plus the lookups
// picking needs: each face's triangles and vertices, each edge's segments,
// and which edges meet end to end (for loops).

import type { P3 } from "../model";

export interface ModelMesh {
  positions: Float32Array;
  normals: Float32Array;
  indices: Uint32Array;
  /** Face id of each triangle. */
  triFace: Uint32Array;
  /** Segment ends, 6 floats per segment. */
  edgePositions: Float32Array;
  /** Edge id of each segment. */
  segEdge: Uint32Array;
  faceCount: number;
  edgeCount: number;
  /** CSR lists: face f's triangles are faceTris[faceTriStart[f] .. faceTriStart[f+1]]. */
  faceTriStart: Uint32Array;
  faceTris: Uint32Array;
  /** Face f's vertices (each vertex belongs to exactly one face). */
  faceVertStart: Uint32Array;
  faceVerts: Uint32Array;
  edgeSegStart: Uint32Array;
  edgeSegs: Uint32Array;
}

const MAGIC = "SPM1";

/** CSR grouping of items by key (keys < n). */
function group(keys: ArrayLike<number>, n: number): { start: Uint32Array; items: Uint32Array } {
  const start = new Uint32Array(n + 1);
  for (let i = 0; i < keys.length; i++) start[keys[i] + 1]++;
  for (let k = 0; k < n; k++) start[k + 1] += start[k];
  const fill = start.slice(0, n);
  const items = new Uint32Array(keys.length);
  for (let i = 0; i < keys.length; i++) items[fill[keys[i]]++] = i;
  return { start, items };
}

export function decodeMesh(buf: ArrayBuffer): ModelMesh {
  const head = new Uint8Array(buf, 0, 4);
  if (String.fromCharCode(...head) !== MAGIC) throw new Error("Not a StonePath display mesh");
  const [nv, nt, ns, faceCount, edgeCount] = new Uint32Array(buf, 4, 5);
  let at = 24;
  const f32 = (n: number) => {
    const a = new Float32Array(buf, at, n);
    at += n * 4;
    return a;
  };
  const u32 = (n: number) => {
    const a = new Uint32Array(buf, at, n);
    at += n * 4;
    return a;
  };
  const positions = f32(nv * 3);
  const normals = f32(nv * 3);
  const indices = u32(nt * 3);
  const triFace = u32(nt);
  const edgePositions = f32(ns * 6);
  const segEdge = u32(ns);
  const faces = group(triFace, faceCount);
  // A vertex's face is the face of any triangle using it.
  const vertFace = new Uint32Array(nv);
  for (let t = 0; t < nt; t++) for (let k = 0; k < 3; k++) vertFace[indices[t * 3 + k]] = triFace[t];
  const verts = group(vertFace, faceCount);
  const edges = group(segEdge, edgeCount);
  return {
    positions,
    normals,
    indices,
    triFace,
    edgePositions,
    segEdge,
    faceCount,
    edgeCount,
    faceTriStart: faces.start,
    faceTris: faces.items,
    faceVertStart: verts.start,
    faceVerts: verts.items,
    edgeSegStart: edges.start,
    edgeSegs: edges.items,
  };
}

/** Area-weighted normal, area and centroid of face `f`, in model coordinates. */
export function faceInfo(m: ModelMesh, f: number): { normal: P3; area: number; centroid: P3 } {
  let nx = 0,
    ny = 0,
    nz = 0,
    cx = 0,
    cy = 0,
    cz = 0,
    area = 0;
  const p = m.positions;
  for (let k = m.faceTriStart[f]; k < m.faceTriStart[f + 1]; k++) {
    const t = m.faceTris[k];
    const [a, b, c] = [m.indices[t * 3], m.indices[t * 3 + 1], m.indices[t * 3 + 2]].map((i) => i * 3);
    const ux = p[b] - p[a],
      uy = p[b + 1] - p[a + 1],
      uz = p[b + 2] - p[a + 2];
    const vx = p[c] - p[a],
      vy = p[c + 1] - p[a + 1],
      vz = p[c + 2] - p[a + 2];
    const x = uy * vz - uz * vy,
      y = uz * vx - ux * vz,
      z = ux * vy - uy * vx;
    const ar = Math.hypot(x, y, z) / 2;
    nx += x;
    ny += y;
    nz += z;
    area += ar;
    cx += ((p[a] + p[b] + p[c]) / 3) * ar;
    cy += ((p[a + 1] + p[b + 1] + p[c + 1]) / 3) * ar;
    cz += ((p[a + 2] + p[b + 2] + p[c + 2]) / 3) * ar;
  }
  const l = Math.hypot(nx, ny, nz) || 1;
  const w = area || 1;
  return { normal: { x: nx / l, y: ny / l, z: nz / l }, area, centroid: { x: cx / w, y: cy / w, z: cz / w } };
}

/** Is face `f` flat (all its triangles within `cosTol` of its normal)? */
export function faceIsFlat(m: ModelMesh, f: number, cosTol = Math.cos((0.5 * Math.PI) / 180)): boolean {
  const n = faceInfo(m, f).normal;
  const p = m.positions;
  for (let k = m.faceTriStart[f]; k < m.faceTriStart[f + 1]; k++) {
    const t = m.faceTris[k];
    const [a, b, c] = [m.indices[t * 3], m.indices[t * 3 + 1], m.indices[t * 3 + 2]].map((i) => i * 3);
    const ux = p[b] - p[a],
      uy = p[b + 1] - p[a + 1],
      uz = p[b + 2] - p[a + 2];
    const vx = p[c] - p[a],
      vy = p[c + 1] - p[a + 1],
      vz = p[c + 2] - p[a + 2];
    const x = uy * vz - uz * vy,
      y = uz * vx - ux * vz,
      z = ux * vy - uy * vx;
    const l = Math.hypot(x, y, z);
    if (l > 0 && (x * n.x + y * n.y + z * n.z) / l < cosTol) return false;
  }
  return true;
}

const key = (p: Float32Array, i: number) => `${p[i].toFixed(4)},${p[i + 1].toFixed(4)},${p[i + 2].toFixed(4)}`;

/** The two end points of edge `e` (its segments chained), as position keys;
 *  null when the edge is closed (a circle). */
function edgeEnds(m: ModelMesh, e: number): [string, string] | null {
  const count = new Map<string, number>();
  for (let k = m.edgeSegStart[e]; k < m.edgeSegStart[e + 1]; k++) {
    const s = m.edgeSegs[k] * 6;
    for (const o of [0, 3]) {
      const id = key(m.edgePositions, s + o);
      count.set(id, (count.get(id) ?? 0) + 1);
    }
  }
  const ends = [...count].filter(([, n]) => n % 2 === 1).map(([k]) => k);
  return ends.length === 2 ? [ends[0], ends[1]] : null;
}

/** The chain of edges through `e`: edges joined end to end where exactly two
 *  edges meet. A closed edge (a circle) is a loop by itself. */
export function edgeLoop(m: ModelMesh, e: number): number[] {
  const ends: ([string, string] | null)[] = [];
  const at = new Map<string, number[]>();
  for (let i = 0; i < m.edgeCount; i++) {
    const x = edgeEnds(m, i);
    ends.push(x);
    if (x) for (const k of x) at.set(k, [...(at.get(k) ?? []), i]);
  }
  if (!ends[e]) return [e];
  const seen = new Set([e]);
  const stack = [...ends[e]!];
  while (stack.length) {
    const k = stack.pop()!;
    const meet = at.get(k) ?? [];
    if (meet.length !== 2) continue;
    for (const o of meet) {
      if (seen.has(o)) continue;
      seen.add(o);
      for (const k2 of ends[o]!) if (k2 !== k) stack.push(k2);
    }
  }
  return [...seen].sort((a, b) => a - b);
}

/** Edges that bound face `f`: every point of the edge is a vertex of the face. */
export function faceEdges(m: ModelMesh, f: number): number[] {
  const pts = new Set<string>();
  for (let k = m.faceVertStart[f]; k < m.faceVertStart[f + 1]; k++) pts.add(key(m.positions, m.faceVerts[k] * 3));
  const out: number[] = [];
  for (let e = 0; e < m.edgeCount; e++) {
    const a = m.edgeSegStart[e];
    const b = m.edgeSegStart[e + 1];
    if (a === b) continue;
    let all = true;
    for (let k = a; k < b && all; k++) {
      const s = m.edgeSegs[k] * 6;
      all = pts.has(key(m.edgePositions, s)) && pts.has(key(m.edgePositions, s + 3));
    }
    if (all) out.push(e);
  }
  return out;
}

/** The boundary loop of face `f` that edge `e` is on (the outline, or one
 *  hole); `edgeLoop(e)` when `e` doesn't bound `f`. */
export function faceLoop(m: ModelMesh, f: number, e: number): number[] {
  const bound = faceEdges(m, f);
  if (!bound.includes(e)) return edgeLoop(m, e);
  const ends = new Map<number, [string, string] | null>();
  const at = new Map<string, number[]>();
  for (const i of bound) {
    const x = edgeEnds(m, i);
    ends.set(i, x);
    if (x) for (const k of x) at.set(k, [...(at.get(k) ?? []), i]);
  }
  if (!ends.get(e)) return [e];
  const seen = new Set([e]);
  const stack = [...ends.get(e)!];
  while (stack.length) {
    const k = stack.pop()!;
    for (const o of at.get(k) ?? []) {
      if (seen.has(o)) continue;
      seen.add(o);
      for (const k2 of ends.get(o) ?? []) if (k2 !== k) stack.push(k2);
    }
  }
  return [...seen].sort((a, b) => a - b);
}
