// three.js preview: stock box, profiles (clickable), toolpaths colored by
// MoveKind. Model coordinates, Z up, mm.

import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import type { MoveKind, Outline, P3, PreviewPath, Stock } from "./model";

export const KIND_COLORS: Record<MoveKind, number> = {
  Rapid: 0xe5484d,
  Retract: 0xf76b15,
  Plunge: 0xffd60a,
  Ramp: 0xffb224,
  LeadIn: 0x30a46c,
  Feed: 0x4cc2ff,
  LeadOut: 0x8e4ec6,
  Dwell: 0xffffff,
};

const PROFILE_COLOR = 0xc8ccd4;
const SELECTED_COLOR = 0xff5fd2;
const STOCK_COLOR = 0x6b7280;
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
  private stock = new THREE.Group();
  private wcs = new THREE.Group();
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
    this.renderer.setClearColor(0x161a21);
    host.append(this.renderer.domElement);

    this.camera = new THREE.OrthographicCamera(-1, 1, 1, -1, -10000, 10000);
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = false;
    this.controls.screenSpacePanning = true;
    this.controls.addEventListener("change", () => this.render());

    const axes = new THREE.AxesHelper(10);
    axes.position.z = 0.001;
    this.scene.add(this.stock, this.profiles, this.paths, this.wcs, axes);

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
      const line = new THREE.Line(g, new THREE.LineBasicMaterial({ color: PROFILE_COLOR }));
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
      m.color.setHex(sel ? SELECTED_COLOR : PROFILE_COLOR);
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
        new THREE.LineBasicMaterial({ color: STOCK_COLOR, transparent: true, opacity: 0.8 }),
      );
      const fill = new THREE.Mesh(
        box,
        // Pushed back in depth so profiles on the stock top (Z = 0) are not tinted.
        new THREE.MeshBasicMaterial({
          color: STOCK_COLOR,
          transparent: true,
          opacity: 0.08,
          depthWrite: false,
          polygonOffset: true,
          polygonOffsetFactor: 1,
          polygonOffsetUnits: 1,
        }),
      );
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
      const mk = (dx: number, dy: number, dz: number, color: number) => {
        const g = new THREE.BufferGeometry().setFromPoints([
          new THREE.Vector3(0, 0, 0),
          new THREE.Vector3(dx * size, dy * size, dz * size),
        ]);
        const l = new THREE.Line(g, new THREE.LineBasicMaterial({ color, depthTest: false }));
        l.renderOrder = 5;
        return l;
      };
      const t = new THREE.Group();
      t.add(mk(1, 0, 0, 0xff6b6b), mk(0, 1, 0, 0x51cf66), mk(0, 0, 1, 0x4dabf7));
      t.position.set(origin.x, origin.y, origin.z);
      this.wcs.add(t);
    }
    this.render();
  }

  setToolpaths(paths: PreviewPath[]) {
    clear(this.paths);
    for (const p of paths) {
      for (const run of p.runs) {
        const g = new THREE.BufferGeometry().setFromPoints(run.points.map((q) => new THREE.Vector3(q.x, q.y, q.z)));
        const color = KIND_COLORS[run.kind];
        const rapid = run.kind === "Rapid" || run.kind === "Retract";
        const mat = rapid
          ? new THREE.LineDashedMaterial({ color, dashSize: 1.5, gapSize: 1 })
          : new THREE.LineBasicMaterial({ color });
        const line = new THREE.Line(g, mat);
        if (rapid) line.computeLineDistances();
        line.userData.kind = run.kind;
        line.visible = !this.hidden.has(run.kind);
        line.raycast = () => {};
        this.paths.add(line);
      }
    }
    this.render();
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
    const hit = ray.intersectObjects([...this.profileLines.values()], false)[0];
    return hit ? (hit.object.userData.profileId as number) : null;
  }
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
