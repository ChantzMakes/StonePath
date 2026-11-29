// three.js preview: stock box, profiles (clickable), toolpaths colored by
// MoveKind. Model coordinates, Z up, mm.
//
// Every colour is a design token (a CSS variable on <html>), read when drawn
// and again on applyTheme(), so the view follows the Dark / Light theme.

import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import type { CellRect, MoveKind, Outline, P3, SimInfo, Stock, Tool } from "./model";
import { runCount, runKind, type Paths } from "./project/paths";

/** Token per move kind. Non-cutting moves are dashed `line-strong`, cutting
 *  moves `ink-muted`; entries (plunge, ramp) and leads get the state colours
 *  so they stand out. The legend names each kind, so colour is never the
 *  only cue. */
export const KIND_TOKENS: Record<MoveKind, string> = {
  Rapid: "line-strong",
  Retract: "line-strong",
  Plunge: "hold",
  Ramp: "hold",
  LeadIn: "run",
  Feed: "ink-muted",
  LeadOut: "run",
  Dwell: "ink",
};

const PROFILE = "ink";
const SELECTED = "brand";
const STOCK = "line-strong";
/** Simulated stock: untouched top, and the colour it blends to at the stock bottom. */
const SIM_TOP = "ink-muted";
const SIM_DEEP = "brand";
const SIM_WALL = "line-strong";
const TOOL = "brand";
/** Cutting moves of the selected operations. */
const PATH_SELECTED = "brand";
/** The move picked from Messages or the G-code. */
const MOVE_MARK = "ink";
/** Other operations' toolpaths while some are selected. */
const DIMMED_OPACITY = 0.22;
const BACKGROUND = "surface-sunken";

/** A design token's colour from the current theme. */
export function tokenColor(token: string): THREE.Color {
  const v = getComputedStyle(document.documentElement).getPropertyValue(`--${token}`).trim();
  return new THREE.Color(v || "gray");
}

/** Material whose colour follows `token` across theme changes. */
function tagged<M extends THREE.Material & { color: THREE.Color }>(m: M, token: string): M {
  m.color.copy(tokenColor(token));
  m.userData.token = token;
  return m;
}
/** Click-pick radius in screen pixels. */
const PICK_PX = 8;
/** A pointer that moves farther than this between down and up is a drag. */
const DRAG_PX = 4;

export class Viewer {
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera: THREE.OrthographicCamera;
  private controls: OrbitControls;
  private profiles = new THREE.Group();
  private paths = new THREE.Group();
  private moveMark = new THREE.Group();
  private pathData: Paths | null = null;
  private litOps: Set<number> | null = null;
  private stock = new THREE.Group();
  private wcs = new THREE.Group();
  private simGroup = new THREE.Group();
  private sim: SimMesh | null = null;
  private toolMarker = new THREE.Group();
  private markerKey = "";
  private profileLines = new Map<number, THREE.Line>();
  private selection = new Set<number>();
  private hidden = new Set<MoveKind>();
  /** World-space width and height to fit in the view. */
  private frame = { w: 100, h: 100 };
  private host: HTMLElement;
  onPick: (id: number, additive: boolean) => void = () => {};

  constructor(host: HTMLElement) {
    this.host = host;
    this.renderer = new THREE.WebGLRenderer({ antialias: true });
    this.renderer.setPixelRatio(window.devicePixelRatio);
    this.renderer.setClearColor(tokenColor(BACKGROUND));
    host.append(this.renderer.domElement);

    this.camera = new THREE.OrthographicCamera(-1, 1, 1, -1, -10000, 10000);
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = false;
    this.controls.screenSpacePanning = true;
    this.controls.addEventListener("change", () => this.render());

    const axes = new THREE.AxesHelper(10);
    axes.position.z = 0.001;
    this.scene.add(this.stock, this.profiles, this.paths, this.moveMark, this.wcs, this.simGroup, this.toolMarker, axes);
    // Only the simulated stock and tool are lit; everything else is unlit lines.
    const white = new THREE.Color(1, 1, 1);
    const sun = new THREE.DirectionalLight(white, 2.2);
    sun.position.set(0.4, -0.7, 1);
    this.scene.add(new THREE.AmbientLight(white, 0.9), sun);

    this.installPicking();
    new ResizeObserver(() => this.resize()).observe(host);
    this.resize();
  }

  // ------------------------------------------------------------ content ----

  setOutlines(outlines: Outline[]) {
    clear(this.profiles);
    this.profileLines.clear();
    for (const o of outlines) {
      const g = new THREE.BufferGeometry().setFromPoints(o.points.map((p) => new THREE.Vector3(p.x, p.y, 0)));
      const line = new THREE.Line(g, tagged(new THREE.LineBasicMaterial(), PROFILE));
      line.userData.profileId = o.id;
      this.profileLines.set(o.id, line);
      this.profiles.add(line);
    }
    this.applySelection();
  }

  setSelection(ids: Iterable<number>) {
    this.selection = new Set(ids);
    this.applySelection();
  }

  private applySelection() {
    for (const [id, line] of this.profileLines) {
      const m = line.material as THREE.LineBasicMaterial;
      const sel = this.selection.has(id);
      m.userData.token = sel ? SELECTED : PROFILE;
      m.color.copy(tokenColor(m.userData.token));
      line.renderOrder = sel ? 2 : 1;
    }
    this.render();
  }

  setStock(stock: Stock | null) {
    clear(this.stock);
    if (stock) {
      const { size: s, min_corner: m } = stock;
      const box = new THREE.BoxGeometry(s.x, s.y, s.z);
      const edges = new THREE.LineSegments(
        new THREE.EdgesGeometry(box),
        tagged(new THREE.LineBasicMaterial({ transparent: true, opacity: 0.8 }), STOCK),
      );
      const fill = new THREE.Mesh(
        box,
        // Pushed back in depth so profiles on the stock top (Z = 0) are not tinted.
        tagged(
          new THREE.MeshBasicMaterial({
            transparent: true,
            opacity: 0.08,
            depthWrite: false,
            polygonOffset: true,
            polygonOffsetFactor: 1,
            polygonOffsetUnits: 1,
          }),
          STOCK,
        ),
      );
      fill.visible = !this.sim;
      for (const o of [edges, fill]) {
        o.position.set(m.x + s.x / 2, m.y + s.y / 2, m.z + s.z / 2);
        o.raycast = () => {};
        this.stock.add(o);
      }
    }
    this.render();
  }

  /** Small tripod at the G54 zero. */
  setWcs(origin: P3 | null) {
    clear(this.wcs);
    if (origin) {
      const size = 6;
      const mk = (dx: number, dy: number, dz: number, token: string) => {
        const g = new THREE.BufferGeometry().setFromPoints([
          new THREE.Vector3(0, 0, 0),
          new THREE.Vector3(dx * size, dy * size, dz * size),
        ]);
        const l = new THREE.Line(g, tagged(new THREE.LineBasicMaterial({ depthTest: false }), token));
        l.renderOrder = 5;
        return l;
      };
      const t = new THREE.Group();
      t.add(mk(1, 0, 0, "axis-x"), mk(0, 1, 0, "axis-y"), mk(0, 0, 1, "axis-z"));
      t.position.set(origin.x, origin.y, origin.z);
      this.wcs.add(t);
    }
    this.render();
  }

  /** Toolpaths from a generate job (typed arrays, project/paths.ts), or none. */
  setPaths(p: Paths | null) {
    clear(this.paths);
    clear(this.moveMark);
    this.pathData = p;
    if (p) {
      const n = runCount(p);
      for (let i = 0; i < n; i++) {
        const first = p.runs[i * 4 + 2];
        const count = p.runs[i * 4 + 3];
        const kind = runKind(p, i);
        const g = new THREE.BufferGeometry();
        // A view into the job's buffer: no copy.
        g.setAttribute("position", new THREE.BufferAttribute(p.verts.subarray(first * 3, (first + count) * 3), 3));
        const token = KIND_TOKENS[kind];
        const rapid = kind === "Rapid" || kind === "Retract";
        const mat = rapid
          ? tagged(new THREE.LineDashedMaterial({ dashSize: 1.5, gapSize: 1 }), token)
          : tagged(new THREE.LineBasicMaterial(), token);
        mat.userData.base = token;
        const line = new THREE.Line(g, mat);
        if (rapid) line.computeLineDistances();
        line.userData.kind = kind;
        line.userData.opId = p.runs[i * 4];
        line.visible = !this.hidden.has(kind);
        line.raycast = () => {};
        this.paths.add(line);
      }
    }
    this.applyOpHighlight();
  }

  /** Show these operations' toolpaths in the selection colour and dim the
   *  rest; null or empty = all as normal. */
  highlightOps(ids: number[] | null) {
    this.litOps = ids && ids.length ? new Set(ids) : null;
    this.applyOpHighlight();
  }

  private applyOpHighlight() {
    for (const o of this.paths.children) {
      const line = o as THREE.Line;
      const m = line.material as THREE.LineBasicMaterial;
      const lit = !this.litOps || this.litOps.has(line.userData.opId as number);
      const cutting = line.userData.kind === "Feed";
      m.userData.token = this.litOps && lit && cutting ? PATH_SELECTED : m.userData.base;
      m.color.copy(tokenColor(m.userData.token));
      m.transparent = !lit;
      m.opacity = lit ? 1 : DIMMED_OPACITY;
      m.needsUpdate = true;
      line.renderOrder = lit && this.litOps ? 3 : 0;
    }
    this.render();
  }

  /** Mark vertices [first, last] of the current toolpaths (one move), or clear. */
  highlightMove(range: [number, number] | null) {
    clear(this.moveMark);
    const p = this.pathData;
    if (range && p) {
      const [a, b] = range;
      const pts = p.verts.slice(a * 3, (b + 1) * 3);
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(pts, 3));
      const line = new THREE.Line(g, tagged(new THREE.LineBasicMaterial({ depthTest: false }), MOVE_MARK));
      line.renderOrder = 6;
      line.raycast = () => {};
      // The move's end point, so a short move is still visible.
      const end = new THREE.BufferGeometry();
      end.setAttribute("position", new THREE.BufferAttribute(p.verts.slice(b * 3, b * 3 + 3), 3));
      const dot = new THREE.Points(end, tagged(new THREE.PointsMaterial({ size: 8, sizeAttenuation: false, depthTest: false }), MOVE_MARK));
      dot.renderOrder = 6;
      dot.raycast = () => {};
      this.moveMark.add(line, dot);
    }
    this.render();
  }

  /** Centre the view on vertices [first, last], close enough to see them. */
  frameVerts(first: number, last: number) {
    const p = this.pathData;
    if (!p) return;
    const box = new THREE.Box3();
    for (let v = first; v <= last; v++) box.expandByPoint(new THREE.Vector3(p.verts[v * 3], p.verts[v * 3 + 1], p.verts[v * 3 + 2]));
    const c = box.getCenter(new THREE.Vector3());
    const size = box.getSize(new THREE.Vector3());
    const shift = c.clone().sub(this.controls.target);
    this.controls.target.copy(c);
    this.camera.position.add(shift);
    const e = Math.max(size.x, size.y, size.z, 10) * 3;
    const aspect = this.frame.w / this.frame.h;
    this.frame = { w: e * aspect, h: e };
    this.camera.zoom = 1;
    this.resize();
    this.controls.update();
  }

  /** Show or hide the drawing's outlines (they can't be picked while hidden). */
  setOutlinesVisible(visible: boolean) {
    this.profiles.visible = visible;
    this.render();
  }

  // ---------------------------------------------------------- simulation ----

  /** Show simulated stock for `info` (flat, uncut), or remove it (null). */
  setSim(info: SimInfo | null) {
    clear(this.simGroup);
    this.sim = info ? new SimMesh(info) : null;
    if (this.sim) this.simGroup.add(this.sim.top, this.sim.walls);
    // The transparent stock box would veil the simulated stock.
    for (const o of this.stock.children) if (o instanceof THREE.Mesh) o.visible = !info;
    if (!info) this.setToolMarker(null, null);
    this.render();
  }

  /** Heights for a rectangle of cells, row by row. */
  applyPatch(rect: CellRect, z: Float32Array) {
    this.sim?.apply(rect, z);
  }

  /** Tool at tip position `pos`, or hidden. */
  setToolMarker(pos: P3 | null, tool: Tool | null) {
    const key = tool ? JSON.stringify([tool.kind, tool.diameter, tool.flute_length]) : "";
    if (key !== this.markerKey) {
      clear(this.toolMarker);
      this.markerKey = key;
      if (tool) this.toolMarker.add(toolMesh(tool));
    }
    this.toolMarker.visible = !!pos && !!tool;
    if (pos) this.toolMarker.position.set(pos.x, pos.y, pos.z);
  }

  setKindVisible(kind: MoveKind, visible: boolean) {
    if (visible) this.hidden.delete(kind);
    else this.hidden.add(kind);
    for (const o of this.paths.children) if (o.userData.kind === kind) o.visible = visible;
    this.render();
  }

  // ------------------------------------------------------------- camera ----

  private contentBox(): THREE.Box3 {
    const b = new THREE.Box3();
    for (const g of [this.stock, this.profiles, this.paths]) b.expandByObject(g);
    if (b.isEmpty()) b.set(new THREE.Vector3(-50, -50, -10), new THREE.Vector3(50, 50, 10));
    return b;
  }

  /** "top" looks straight down; "iso" from the front-right. */
  view(kind: "top" | "iso") {
    const b = this.contentBox();
    const c = b.getCenter(new THREE.Vector3());
    const size = b.getSize(new THREE.Vector3());
    // OrbitControls fixes its frame from camera.up (= +Z) at construction, so
    // "straight down" is approximated by a hair of tilt toward -Y: X stays
    // right and Y up on screen.
    const dir = (kind === "top" ? new THREE.Vector3(0, -1e-4, 1) : new THREE.Vector3(1, -1.2, 1)).normalize();
    const dist = size.length() + 100;
    this.camera.position.copy(c).addScaledVector(dir, dist);
    this.controls.target.copy(c);
    this.camera.lookAt(c);
    const m = 1.15;
    const e = Math.max(size.length(), 1) * m;
    this.frame = kind === "top" ? { w: Math.max(size.x, 1) * m, h: Math.max(size.y, 1) * m } : { w: e, h: e * 0.8 };
    this.camera.zoom = 1;
    this.resize();
    this.controls.update();
  }

  private resize() {
    const w = Math.max(this.host.clientWidth, 1);
    const h = Math.max(this.host.clientHeight, 1);
    this.renderer.setSize(w, h, false);
    const aspect = w / h;
    const hh = Math.max(this.frame.h, this.frame.w / aspect) / 2;
    const hw = hh * aspect;
    Object.assign(this.camera, { left: -hw, right: hw, top: hh, bottom: -hh });
    this.camera.updateProjectionMatrix();
    this.render();
  }

  render() {
    this.renderer.render(this.scene, this.camera);
  }

  /** Re-read every colour from the current theme and redraw. */
  applyTheme() {
    this.renderer.setClearColor(tokenColor(BACKGROUND));
    this.scene.traverse((o) => {
      const mat = (o as THREE.Mesh).material as THREE.Material | THREE.Material[] | undefined;
      for (const m of Array.isArray(mat) ? mat : mat ? [mat] : []) {
        const token = m.userData.token as string | undefined;
        if (token && "color" in m) (m.color as THREE.Color).copy(tokenColor(token));
      }
    });
    this.sim?.recolor();
    this.render();
  }

  // ------------------------------------------------------------ picking ----

  private installPicking() {
    const el = this.renderer.domElement;
    let down: { x: number; y: number } | null = null;
    el.addEventListener("pointerdown", (e) => (down = { x: e.clientX, y: e.clientY }));
    el.addEventListener("pointerup", (e) => {
      if (!down || e.button !== 0) return;
      const moved = Math.hypot(e.clientX - down.x, e.clientY - down.y);
      down = null;
      if (moved > DRAG_PX) return;
      const id = this.pickAt(e.clientX, e.clientY);
      if (id !== null) this.onPick(id, e.shiftKey || e.ctrlKey || e.metaKey);
    });
    el.addEventListener("pointermove", (e) => {
      if (e.buttons) return;
      el.style.cursor = this.pickAt(e.clientX, e.clientY) !== null ? "pointer" : "";
    });
  }

  /** Profile id under a client-space point, if any. */
  pickAt(clientX: number, clientY: number): number | null {
    const el = this.renderer.domElement;
    const r = el.getBoundingClientRect();
    const ndc = new THREE.Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    const worldPerPx = (this.camera.top - this.camera.bottom) / this.camera.zoom / r.height;
    ray.params.Line = { threshold: PICK_PX * worldPerPx };
    ray.setFromCamera(ndc, this.camera);
    if (!this.profiles.visible) return null;
    const hit = ray.intersectObjects([...this.profileLines.values()], false)[0];
    return hit ? (hit.object.userData.profileId as number) : null;
  }
}

/** Height-map surface with walls down to the stock bottom. Vertices sit at
 *  cell centers. */
class SimMesh {
  top: THREE.Mesh;
  walls: THREE.Mesh;
  private info: SimInfo;
  private pos: Float32Array;
  private col: Float32Array;
  private ring: number[];
  private wallPos: Float32Array;
  private topColor = tokenColor(SIM_TOP);
  private deepColor = tokenColor(SIM_DEEP);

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
    const g = this.top.geometry;
    g.attributes.position.needsUpdate = true;
    g.attributes.color.needsUpdate = true;
    g.computeBoundingSphere();
    if (r.i0 === 0 || r.j0 === 0 || r.i1 === nx || r.j1 === this.info.ny) this.updateWalls();
  }

  /** Theme changed: recolour the surface from the heights it shows. */
  recolor() {
    this.topColor = tokenColor(SIM_TOP);
    this.deepColor = tokenColor(SIM_DEEP);
    const { top, bottom } = this.info;
    const span = Math.max(top - bottom, 1e-6);
    const c = new THREE.Color();
    for (let k = 0; k < this.pos.length; k += 3) {
      c.copy(this.topColor).lerp(this.deepColor, Math.min(1, Math.max(0, (top - this.pos[k + 2]) / span)));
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
function toolMesh(t: Tool): THREE.Object3D {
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

function clear(g: THREE.Group) {
  for (const o of [...g.children]) {
    g.remove(o);
    o.traverse((x) => {
      const m = x as THREE.Mesh;
      m.geometry?.dispose();
      const mat = m.material as THREE.Material | THREE.Material[] | undefined;
      if (Array.isArray(mat)) mat.forEach((q) => q.dispose());
      else mat?.dispose();
    });
  }
}
