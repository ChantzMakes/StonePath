// Simulated stock (a height map with walls) and the tool marker, drawn in
// the viewport during a simulation (moved from the M2 viewer).

import * as THREE from "three";
import type { CellRect, SimInfo, Tool } from "../model";
import { TOKENS, tokenColor } from "./colors";

const SIM_TOP = TOKENS.simTop;
const SIM_DEEP = TOKENS.simDeep;
const SIM_WALL = TOKENS.simWall;
const TOOL = TOKENS.tool;

/** Material whose colour follows `token` across theme changes. */
export function tagged<M extends THREE.Material & { color: THREE.Color }>(m: M, token: string): M {
  m.color.copy(tokenColor(token));
  m.userData.token = token;
  return m;
}

/** Height-map surface with walls down to the stock bottom. Vertices sit at
 *  cell centers. */
export class SimMesh {
  top: THREE.Mesh;
  walls: THREE.Mesh;
  private info: SimInfo;
  private pos: Float32Array;
  private col: Float32Array;
  private ring: number[];
  private wallPos: Float32Array;
  private topColor = tokenColor(SIM_TOP);
  private deepColor = tokenColor(SIM_DEEP);
  /** Stock against the model per cell (sim − model, mm), while compared. */
  private compare: Float32Array | null = null;

  constructor(info: SimInfo) {
    this.info = info;
    const { nx, ny, cell, origin, top } = info;
    const n = nx * ny;
    this.pos = new Float32Array(n * 3);
    this.col = new Float32Array(n * 3);
    for (let j = 0; j < ny; j++)
      for (let i = 0; i < nx; i++) {
        const k = (j * nx + i) * 3;
        this.pos[k] = origin.x + (i + 0.5) * cell;
        this.pos[k + 1] = origin.y + (j + 0.5) * cell;
        this.pos[k + 2] = top;
        this.topColor.toArray(this.col, k);
      }
    const idx: number[] = [];
    for (let j = 0; j + 1 < ny; j++)
      for (let i = 0; i + 1 < nx; i++) {
        const a = j * nx + i;
        idx.push(a, a + 1, a + nx + 1, a, a + nx + 1, a + nx);
      }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(this.pos, 3));
    g.setAttribute("color", new THREE.BufferAttribute(this.col, 3));
    g.setIndex(n > 65535 ? new THREE.Uint32BufferAttribute(idx, 1) : new THREE.Uint16BufferAttribute(idx, 1));
    this.top = new THREE.Mesh(g, new THREE.MeshLambertMaterial({ vertexColors: true, flatShading: true }));
    this.top.raycast = () => {};

    // Walls: the border vertices, counter-clockwise, each with a copy at the bottom.
    this.ring = [];
    for (let i = 0; i < nx; i++) this.ring.push(i);
    for (let j = 1; j < ny; j++) this.ring.push(j * nx + nx - 1);
    for (let i = nx - 2; i >= 0; i--) this.ring.push((ny - 1) * nx + i);
    for (let j = ny - 2; j > 0; j--) this.ring.push(j * nx);
    const m = this.ring.length;
    this.wallPos = new Float32Array(m * 2 * 3);
    const widx: number[] = [];
    for (let k = 0; k < m; k++) {
      const a = 2 * k;
      const b = 2 * ((k + 1) % m);
      widx.push(a, b, b + 1, a, b + 1, a + 1);
    }
    const wg = new THREE.BufferGeometry();
    wg.setAttribute("position", new THREE.BufferAttribute(this.wallPos, 3));
    wg.setIndex(widx);
    this.walls = new THREE.Mesh(
      wg,
      tagged(new THREE.MeshLambertMaterial({ flatShading: true, side: THREE.DoubleSide }), SIM_WALL),
    );
    this.walls.raycast = () => {};
    this.updateWalls();
  }

  apply(r: CellRect, z: Float32Array) {
    const { nx, top, bottom } = this.info;
    const w = r.i1 - r.i0;
    const span = Math.max(top - bottom, 1e-6);
    const c = new THREE.Color();
    for (let j = r.j0; j < r.j1; j++)
      for (let i = r.i0; i < r.i1; i++) {
        const v = z[(j - r.j0) * w + (i - r.i0)];
        const k = (j * nx + i) * 3;
        this.pos[k + 2] = v;
        c.copy(this.topColor).lerp(this.deepColor, Math.min(1, Math.max(0, (top - v) / span)));
        c.toArray(this.col, k);
      }
    // The stock changed: a comparison made before no longer holds.
    if (this.compare) {
      this.compare = null;
      this.recolor();
    }
    const g = this.top.geometry;
    g.attributes.position.needsUpdate = true;
    g.attributes.color.needsUpdate = true;
    g.computeBoundingSphere();
    if (r.i0 === 0 || r.j0 === 0 || r.i1 === nx || r.j1 === this.info.ny) this.updateWalls();
  }

  /** Colour the surface by a comparison with the model (`delta` per cell:
   *  above 0 leftover, below 0 a gouge, 0 matches), or by height again. */
  setCompare(delta: Float32Array | null) {
    this.compare = delta && delta.length === this.info.nx * this.info.ny ? delta : null;
    this.recolor();
  }

  get comparing(): boolean {
    return this.compare !== null;
  }

  /** Theme changed (or the comparison): recolour from what is shown. */
  recolor() {
    this.topColor = tokenColor(SIM_TOP);
    this.deepColor = tokenColor(SIM_DEEP);
    const { top, bottom } = this.info;
    const span = Math.max(top - bottom, 1e-6);
    const c = new THREE.Color();
    const d = this.compare;
    const [left, gouge, ok] = [tokenColor(TOKENS.leftover), tokenColor(TOKENS.gouge), tokenColor(TOKENS.matches)];
    for (let k = 0; k < this.pos.length; k += 3) {
      if (d) {
        const v = d[k / 3];
        c.copy(v > 0 ? left : v < 0 ? gouge : ok);
      } else c.copy(this.topColor).lerp(this.deepColor, Math.min(1, Math.max(0, (top - this.pos[k + 2]) / span)));
      c.toArray(this.col, k);
    }
    this.top.geometry.attributes.color.needsUpdate = true;
  }

  private updateWalls() {
    const b = this.info.bottom;
    this.ring.forEach((v, k) => {
      const o = k * 6;
      this.wallPos[o] = this.wallPos[o + 3] = this.pos[v * 3];
      this.wallPos[o + 1] = this.wallPos[o + 4] = this.pos[v * 3 + 1];
      this.wallPos[o + 2] = this.pos[v * 3 + 2];
      this.wallPos[o + 5] = b;
    });
    this.walls.geometry.attributes.position.needsUpdate = true;
    this.walls.geometry.computeBoundingSphere();
  }
}

/** Tool body with its tip at the origin, pointing down. */
export function toolMesh(t: Tool): THREE.Object3D {
  const r = t.diameter / 2;
  const len = Math.max(t.flute_length, t.diameter);
  const mat = tagged(new THREE.MeshLambertMaterial({ transparent: true, opacity: 0.75 }), TOOL);
  const g = new THREE.Group();
  const cyl = (from: number, to: number, rb = r) => {
    const m = new THREE.Mesh(new THREE.CylinderGeometry(r, rb, to - from, 32), mat);
    m.rotation.x = Math.PI / 2;
    m.position.z = (from + to) / 2;
    return m;
  };
  const k = t.kind;
  if (k.type === "BallEndmill") {
    const s = new THREE.Mesh(new THREE.SphereGeometry(r, 32, 16), mat);
    s.position.z = r;
    g.add(s, cyl(r, len));
  } else if (k.type === "FlatEndmill") {
    g.add(cyl(0, len));
  } else {
    // Cone tip: drills, V-bits, chamfer mills.
    const angle = k.type === "Drill" ? k.point_angle : k.angle;
    const tip = k.type === "VBit" ? Math.min(k.tip_dia / 2, r) : 0;
    const h = (r - tip) / Math.tan(((angle / 2) * Math.PI) / 180);
    g.add(cyl(0, h, tip));
    if (len > h) g.add(cyl(h, len));
  }
  for (const o of g.children) o.raycast = () => {};
  return g;
}

/** Decode a base64 little-endian f32 array. */
export function decodeHeights(b64: string): Float32Array {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return new Float32Array(bytes.buffer);
}

