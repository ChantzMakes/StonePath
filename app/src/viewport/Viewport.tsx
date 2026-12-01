// The 3D viewport (M2 plan, step 3): models, stock, WCS, drawing outlines
// and toolpaths in setup coordinates (Z up, mm), with CAD-style navigation
// and picking.
//
// Navigation: middle-drag or Shift+right-drag orbits, right-drag pans, the
// wheel zooms to the cursor, F fits, and the view cube (top right) gives
// the standard views. Left click picks, filtered by the toolbar (faces,
// edges, loops, points); Shift adds, Ctrl removes, Esc clears.
//
// Rendering is on demand (nothing redraws while nothing changes). A model
// is one merged BufferGeometry with a BVH (three-mesh-bvh, kept in triangle
// order so a hit's triangle names its face); toolpaths are one LineSegments
// batch per operation and move kind.

import { Canvas, useThree } from "@react-three/fiber";
import { memo, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { MeshBVH, acceleratedRaycast } from "three-mesh-bvh";
import type { ModelPlacement, ModelRef, MoveKind, Outline, P3, Setup } from "../model";
import { wcsOrigin } from "../model";
import { edgeLoop, faceLoop, type ModelMesh } from "../models/mesh";
import { useModels } from "../models/store";
import { legacy } from "../project/bridge";
import { findOp } from "../project/commands";
import { runCount, runKind, type Paths } from "../project/paths";
import { samePick, useProject, type ModelPick, type ProjectState } from "../project/store";
import { useShell } from "../shell/store";
import { viewApi, type StandardView } from "./api";
import { KIND_TOKENS, TOKENS, tokenColor } from "./colors";
import { SimMesh, tagged, toolMesh } from "./sim";
import { CompareLegend, compareStale } from "./SimCompare";
import { useView, type Hover } from "./store";
import { ViewCube } from "./ViewCube";
import { MoveLegend, ViewToolbar } from "./ViewToolbar";

// The whole app works Z up.
THREE.Object3D.DEFAULT_UP.set(0, 0, 1);

/** Click-pick radius, screen pixels. */
const PICK_PX = 6;
/** A pointer that moves farther than this between down and up is a drag. */
const DRAG_PX = 4;
/** Other operations' toolpaths while some are selected and "All paths" is on. */
const DIMMED_OPACITY = 0.22;
const FOV = 35;

/** Stable empty lists: a selector must not return a new array each call. */
const NO_MODELS: ModelRef[] = [];
const NO_IDS: number[] = [];

const rendered = (s: ProjectState) => s.project.setups[s.setupIndex] ?? null;

/** The placement that applies to a model in the shown setup, if any. */
function placementOf(setup: Setup | null, id: number): ModelPlacement | null {
  const p = setup?.placement;
  return p && p.model_id === id ? p : null;
}

function matrixOf(p: ModelPlacement | null): THREE.Matrix4 {
  const m = new THREE.Matrix4();
  if (p) m.fromArray(p.transform);
  return m;
}

// ------------------------------------------------------------- registry ----

/** Pickable objects, by model id, filled in by the model components. */
interface ModelObj {
  mesh: THREE.Mesh;
  edges: THREE.LineSegments;
  data: ModelMesh;
}
const registry = {
  models: new Map<number, ModelObj>(),
  outlines: new Map<number, THREE.Line>(),
  content: null as THREE.Group | null,
  paths: null as Paths | null,
  gl: null as THREE.WebGLRenderer | null,
};

export function Viewport() {
  return (
    <div className="sp-viewport-inner">
      <Canvas
        frameloop="demand"
        gl={{ antialias: true, preserveDrawingBuffer: false }}
        dpr={[1, 2]}
        aria-label="3D view"
        tabIndex={0}
        role="application"
      >
        <Scene />
      </Canvas>
      <ViewToolbar />
      <MoveLegend />
      <ViewCube />
      <CompareLegend />
      <ViewHint />
    </div>
  );
}

function ViewHint() {
  const filter = useView((s) => s.filter);
  const hover = useView((s) => s.hover);
  const models = useProject((s) => (s.project.models ?? []).length);
  const request = useView((s) => s.request);
  const text = request
    ? `${request.prompt} · ${request.keep ? "Esc: done" : "Esc cancels"}`
    : hover
    ? hoverText(hover)
    : models
      ? `Middle-drag or Shift+right-drag: orbit · Right-drag: pan · Wheel: zoom · F: fit · ${filterVerb(filter)}`
      : "Middle-drag or Shift+right-drag: orbit · Right-drag: pan · Wheel: zoom · F: fit · Click an outline to pick it";
  return (
    <p className={request ? "sp-view-hint sp-view-request" : "sp-view-hint"} aria-live="polite">
      {text}
    </p>
  );
}

const filterVerb = (f: string) =>
  ({ faces: "Click: pick a face", edges: "Click: pick an edge", loops: "Click: pick a chain of edges", points: "Click: pick a point" })[f] ?? "";

function hoverText(h: Hover): string {
  const name = (id: number) => useProject.getState().project.models?.find((m) => m.id === id)?.name ?? "model";
  switch (h.kind) {
    case "face":
      return `${name(h.model)} · Face ${h.ids[0]}`;
    case "edge":
      return `${name(h.model)} · ${h.ids.length > 1 ? `Loop of ${h.ids.length} edges` : `Edge ${h.ids[0]}`}`;
    case "point": {
      const r = (v: number) => Math.round(v * 1000) / 1000;
      return `${name(h.model)} · X ${r(h.point.x)}  Y ${r(h.point.y)}  Z ${r(h.point.z)} mm`;
    }
    case "profile":
      return `Drawing profile #${h.id}`;
  }
}

// ---------------------------------------------------------------- scene ----

function Scene() {
  const theme = useShell((s) => s.theme);
  const { gl, scene, invalidate } = useThree();
  useEffect(() => {
    gl.setClearColor(tokenColor(TOKENS.background));
    // Materials tagged with a token follow the theme.
    scene.traverse((o) => {
      const mat = (o as THREE.Mesh).material as THREE.Material | THREE.Material[] | undefined;
      for (const m of Array.isArray(mat) ? mat : mat ? [mat] : []) {
        const token = m.userData.token as string | undefined;
        if (token && "color" in m) (m.color as THREE.Color).copy(tokenColor(token));
      }
    });
    invalidate();
  }, [theme, gl, scene, invalidate]);
  const content = useRef<THREE.Group>(null);
  useEffect(() => {
    registry.content = content.current;
    registry.gl = gl;
  });
  return (
    <>
      <CameraRig />
      <ambientLight intensity={1.1} />
      <hemisphereLight intensity={0.5} />
      <directionalLight position={[0.4, -0.7, 1]} intensity={1.6} />
      <group ref={content}>
        <Models />
        <StockBox />
        <Outlines />
        <Toolpaths />
      </group>
      <Wcs />
      <MoveMark />
      <SimLayer />
      <Picking />
    </>
  );
}

// --------------------------------------------------------------- camera ----

function contentBox(): THREE.Box3 {
  const b = new THREE.Box3();
  if (registry.content) b.expandByObject(registry.content);
  if (b.isEmpty()) b.set(new THREE.Vector3(-50, -50, -20), new THREE.Vector3(50, 50, 10));
  return b;
}

const VIEW_DIRS: Record<StandardView, THREE.Vector3> = {
  // Straight down/up is degenerate with Z up: a hair of tilt keeps X right
  // and Y up on screen.
  top: new THREE.Vector3(0, -1e-4, 1),
  bottom: new THREE.Vector3(0, -1e-4, -1),
  front: new THREE.Vector3(0, -1, 0),
  back: new THREE.Vector3(0, 1, 0),
  left: new THREE.Vector3(-1, 0, 0),
  right: new THREE.Vector3(1, 0, 0),
  iso: new THREE.Vector3(1, -1, 0.85),
};

function CameraRig() {
  const { gl, size, set, invalidate } = useThree();
  const projection = useView((s) => s.projection);
  const cams = useMemo(() => {
    const persp = new THREE.PerspectiveCamera(FOV, 1, 0.1, 100000);
    const ortho = new THREE.OrthographicCamera(-1, 1, 1, -1, -100000, 100000);
    persp.position.set(150, -180, 150);
    return { persp, ortho };
  }, []);
  // Made in an effect (not a memo) so StrictMode's remount gets live controls.
  const [controls, setControls] = useState<OrbitControls | null>(null);
  useEffect(() => {
    const c = new OrbitControls(cams.persp as THREE.Camera, gl.domElement);
    c.enableDamping = false;
    c.screenSpacePanning = true;
    c.zoomToCursor = true;
    // Left is for picking. Right pans; Shift+right orbits (OrbitControls
    // turns a modified pan into a rotate); middle orbits.
    c.mouseButtons = { LEFT: null as unknown as THREE.MOUSE, MIDDLE: THREE.MOUSE.ROTATE, RIGHT: THREE.MOUSE.PAN };
    const emit = () => {
      const cam = c.object as THREE.Camera;
      cam.updateMatrixWorld();
      viewApi.cameraChanged(new THREE.Matrix4().extractRotation(cam.matrixWorldInverse).elements);
    };
    c.addEventListener("change", () => {
      emit();
      invalidate();
    });
    setControls(c);
    return () => {
      c.dispose();
      setControls(null);
    };
  }, [cams, gl, invalidate]);

  // Keep both cameras' frustums matched to the canvas.
  useEffect(() => {
    const { persp, ortho } = cams;
    persp.aspect = size.width / Math.max(size.height, 1);
    persp.updateProjectionMatrix();
    Object.assign(ortho, { left: -size.width / 2, right: size.width / 2, top: size.height / 2, bottom: -size.height / 2 });
    ortho.updateProjectionMatrix();
    invalidate();
  }, [cams, size, invalidate]);

  // Switch projection, keeping the view: the orthographic zoom shows what
  // the perspective camera shows at the orbit target's distance.
  useEffect(() => {
    if (!controls) return;
    const { persp, ortho } = cams;
    const t = controls.target;
    const k = size.height / (2 * Math.tan(THREE.MathUtils.degToRad(FOV / 2)));
    if (projection === "orthographic" && controls.object === persp) {
      ortho.position.copy(persp.position);
      ortho.quaternion.copy(persp.quaternion);
      ortho.zoom = k / persp.position.distanceTo(t);
      ortho.updateProjectionMatrix();
      controls.object = ortho;
    } else if (projection === "perspective" && controls.object === ortho) {
      const dist = k / ortho.zoom;
      const dir = new THREE.Vector3().subVectors(ortho.position, t).normalize();
      persp.position.copy(t).addScaledVector(dir, dist);
      persp.quaternion.copy(ortho.quaternion);
      controls.object = persp;
    }
    set({ camera: controls.object as THREE.PerspectiveCamera });
    controls.update();
    invalidate();
  }, [projection, cams, controls, set, size, invalidate]);

  // Standard views and fitting.
  useEffect(() => {
    if (!controls) return;
    const look = (dir: THREE.Vector3, box: THREE.Box3) => {
      const c = box.getCenter(new THREE.Vector3());
      const r = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 1) * 1.1;
      const cam = controls.object as THREE.Camera;
      const d = dir.clone().normalize();
      if (cam === cams.persp) {
        const fit = Math.min(Math.tan(THREE.MathUtils.degToRad(FOV / 2)), Math.tan(THREE.MathUtils.degToRad(FOV / 2)) * cams.persp.aspect);
        cams.persp.position.copy(c).addScaledVector(d, r / fit);
      } else {
        cams.ortho.position.copy(c).addScaledVector(d, r * 4);
        cams.ortho.zoom = Math.min(size.width, size.height) / (2 * r);
        cams.ortho.updateProjectionMatrix();
      }
      controls.target.copy(c);
      cam.lookAt(c);
      controls.update();
      invalidate();
    };
    viewApi.view = (v) => look(VIEW_DIRS[v], contentBox());
    viewApi.fit = () => {
      const cam = controls.object as THREE.Camera;
      look(cam.position.clone().sub(controls.target), contentBox());
    };
    viewApi.frameVerts = (first, last) => {
      const p = registry.paths;
      if (!p) return;
      const box = new THREE.Box3();
      for (let v = first; v <= last; v++) box.expandByPoint(new THREE.Vector3(p.verts[v * 3], p.verts[v * 3 + 1], p.verts[v * 3 + 2]));
      box.expandByScalar(5);
      const cam = controls.object as THREE.Camera;
      look(cam.position.clone().sub(controls.target), box);
    };
    viewApi.redraw = () => invalidate();
  }, [cams, controls, size, invalidate]);

  // F fits, from anywhere but a text field.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const t = e.target;
      if (t instanceof Element && t.closest("input, textarea, select, [contenteditable]")) return;
      if (e.key === "f" || e.key === "F") {
        viewApi.fit();
        e.preventDefault();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  // First content: frame it from the top for a drawing, iso for a model.
  const hasModel = useProject((s) => (s.project.models ?? []).some((m) => m.visible));
  const hasContent = useProject((s) => s.project.geometry.length > 0 || s.project.setups.length > 0);
  const ready = useModels((s) => Object.values(s.entries).some((e) => e.state === "ready"));
  const framed = useRef("");
  useEffect(() => {
    const k = `${hasModel && ready}:${hasContent}`;
    if (k === framed.current) return;
    framed.current = k;
    const t = setTimeout(() => viewApi.view(hasModel && ready ? "iso" : "top"), 0);
    return () => clearTimeout(t);
  }, [hasModel, hasContent, ready]);
  return null;
}

// --------------------------------------------------------------- models ----

function Models() {
  const models = useProject((s) => s.project.models ?? NO_MODELS);
  const setup = useProject(rendered);
  const entries = useModels((s) => s.entries);
  return (
    <>
      {models.map((m) => {
        const e = entries[m.id];
        if (!m.visible || e?.state !== "ready") return null;
        return <ModelObject key={`${m.id}:${e.hash}`} model={m} data={e.mesh} placement={placementOf(setup, m.id)} />;
      })}
    </>
  );
}

const ModelObject = memo(function ModelObject(props: { model: ModelRef; data: ModelMesh; placement: ModelPlacement | null }) {
  const { data, model } = props;
  const invalidate = useThree((s) => s.invalidate);
  const built = useMemo(() => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(data.positions, 3));
    g.setAttribute("normal", new THREE.BufferAttribute(data.normals, 3));
    g.setIndex(new THREE.BufferAttribute(data.indices, 1));
    g.computeBoundingSphere();
    // Indirect: the index keeps triangle order, so a hit's faceIndex is the
    // display triangle and names its face.
    (g as THREE.BufferGeometry & { boundsTree?: MeshBVH }).boundsTree = new MeshBVH(g, { indirect: true });
    const mat = tagged(
      new THREE.MeshLambertMaterial({ polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }),
      TOKENS.model,
    );
    const mesh = new THREE.Mesh(g, mat);
    mesh.raycast = acceleratedRaycast;
    const eg = new THREE.BufferGeometry();
    eg.setAttribute("position", new THREE.BufferAttribute(data.edgePositions, 3));
    const edges = new THREE.LineSegments(eg, tagged(new THREE.LineBasicMaterial(), TOKENS.modelEdge));
    return { mesh, edges };
  }, [data]);
  useEffect(() => {
    registry.models.set(model.id, { ...built, data });
    invalidate();
    return () => {
      registry.models.delete(model.id);
      built.mesh.geometry.dispose();
      (built.mesh.material as THREE.Material).dispose();
      built.edges.geometry.dispose();
      (built.edges.material as THREE.Material).dispose();
    };
  }, [built, data, model.id, invalidate]);
  const matrix = useMemo(() => matrixOf(props.placement), [props.placement]);
  useEffect(() => invalidate(), [matrix, invalidate]);
  return (
    <group matrix={matrix} matrixAutoUpdate={false} name={`model-${model.id}`}>
      <primitive object={built.mesh} />
      <primitive object={built.edges} />
      <Highlights model={model.id} data={data} />
    </group>
  );
});

/** Overlays for the hovered and the selected faces, edges and points of a model. */
function Highlights({ model, data }: { model: number; data: ModelMesh }) {
  const picks = useProject((s) => s.modelPicks);
  const hover = useView((s) => s.hover);
  const mine = picks.filter((p) => p.model === model);
  const faces = mine.flatMap((p) => (p.kind === "face" ? [p.id] : []));
  const edges = mine.flatMap((p) => (p.kind === "edge" ? [p.id] : []));
  const points = mine.flatMap((p) => (p.kind === "point" ? [p.point] : []));
  const h = hover && "model" in hover && hover.model === model ? hover : null;
  return (
    <>
      {h?.kind === "face" && <FaceOverlay data={data} faces={h.ids} token={TOKENS.hover} order={2} />}
      {faces.length > 0 && <FaceOverlay data={data} faces={faces} token={TOKENS.selected} order={3} />}
      {h?.kind === "edge" && <EdgeOverlay data={data} edges={h.ids} token={TOKENS.selected} order={4} />}
      {edges.length > 0 && <EdgeOverlay data={data} edges={edges} token={TOKENS.selected} order={5} />}
      {h?.kind === "point" && <PointMarks points={[h.point]} token={TOKENS.hover} />}
      {points.length > 0 && <PointMarks points={points} token={TOKENS.selected} />}
    </>
  );
}

function FaceOverlay(props: { data: ModelMesh; faces: number[]; token: string; order: number }) {
  const { data, faces } = props;
  const invalidate = useThree((s) => s.invalidate);
  const key = faces.join(",");
  const obj = useMemo(() => {
    const tris: number[] = [];
    for (const f of faces) for (let k = data.faceTriStart[f]; k < data.faceTriStart[f + 1]; k++) tris.push(data.faceTris[k]);
    const pos = new Float32Array(tris.length * 9);
    tris.forEach((t, i) => {
      for (let c = 0; c < 3; c++) {
        const v = data.indices[t * 3 + c] * 3;
        pos.set(data.positions.subarray(v, v + 3), i * 9 + c * 3);
      }
    });
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    const m = tagged(new THREE.MeshBasicMaterial({ side: THREE.DoubleSide, transparent: true, opacity: 0.85, depthWrite: false }), props.token);
    const mesh = new THREE.Mesh(g, m);
    mesh.renderOrder = props.order;
    mesh.raycast = () => {};
    return mesh;
  }, [data, key, props.token, props.order]);
  useEffect(() => {
    invalidate();
    return () => {
      obj.geometry.dispose();
      (obj.material as THREE.Material).dispose();
      invalidate();
    };
  }, [obj, invalidate]);
  return <primitive object={obj} />;
}

function EdgeOverlay(props: { data: ModelMesh; edges: number[]; token: string; order: number }) {
  const { data, edges } = props;
  const invalidate = useThree((s) => s.invalidate);
  const key = edges.join(",");
  const obj = useMemo(() => {
    const segs: number[] = [];
    for (const e of edges) for (let k = data.edgeSegStart[e]; k < data.edgeSegStart[e + 1]; k++) segs.push(data.edgeSegs[k]);
    const pos = new Float32Array(segs.length * 6);
    segs.forEach((s, i) => pos.set(data.edgePositions.subarray(s * 6, s * 6 + 6), i * 6));
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    const l = new THREE.LineSegments(g, tagged(new THREE.LineBasicMaterial({ depthTest: false }), props.token));
    l.renderOrder = props.order;
    l.raycast = () => {};
    return l;
  }, [data, key, props.token, props.order]);
  useEffect(() => {
    invalidate();
    return () => {
      obj.geometry.dispose();
      (obj.material as THREE.Material).dispose();
      invalidate();
    };
  }, [obj, invalidate]);
  return <primitive object={obj} />;
}

/** Points are in setup coordinates: drawn outside the model's transform. */
function PointMarks({ points, token }: { points: P3[]; token: string }) {
  const invalidate = useThree((s) => s.invalidate);
  const obj = useMemo(() => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(points.flatMap((p) => [p.x, p.y, p.z])), 3));
    const pts = new THREE.Points(g, tagged(new THREE.PointsMaterial({ size: 9, sizeAttenuation: false, depthTest: false }), token));
    pts.renderOrder = 6;
    pts.raycast = () => {};
    return pts;
  }, [points, token]);
  useEffect(() => {
    invalidate();
    return () => {
      obj.geometry.dispose();
      (obj.material as THREE.Material).dispose();
      invalidate();
    };
  }, [obj, invalidate]);
  // Undo the model transform: points are stored in setup coordinates.
  return (
    <WorldSpace>
      <primitive object={obj} />
    </WorldSpace>
  );
}

/** Children in world (setup) coordinates even inside a transformed group. */
function WorldSpace({ children }: { children: ReactNode }) {
  const ref = useRef<THREE.Group>(null);
  useEffect(() => {
    const g = ref.current;
    if (!g?.parent) return;
    g.parent.updateMatrixWorld();
    g.matrix.copy(g.parent.matrixWorld).invert();
    g.matrixAutoUpdate = false;
  });
  return <group ref={ref}>{children}</group>;
}

// ---------------------------------------------------------------- stock ----

function StockBox() {
  const setup = useProject(rendered);
  const stock = setup?.stock;
  const invalidate = useThree((s) => s.invalidate);
  const obj = useMemo(() => {
    if (!stock) return null;
    const { size: s, min_corner: m } = stock;
    const box = new THREE.BoxGeometry(Math.max(s.x, 1e-6), Math.max(s.y, 1e-6), Math.max(s.z, 1e-6));
    const g = new THREE.Group();
    const edges = new THREE.LineSegments(new THREE.EdgesGeometry(box), tagged(new THREE.LineBasicMaterial({ transparent: true, opacity: 0.9 }), TOKENS.stock));
    const fill = new THREE.Mesh(
      box,
      tagged(new THREE.MeshBasicMaterial({ transparent: true, opacity: 0.08, depthWrite: false, polygonOffset: true, polygonOffsetFactor: 2, polygonOffsetUnits: 2 }), TOKENS.stock),
    );
    fill.name = "stock-fill";
    for (const o of [edges, fill]) {
      o.position.set(m.x + s.x / 2, m.y + s.y / 2, m.z + s.z / 2);
      o.raycast = () => {};
      g.add(o);
    }
    return g;
  }, [stock]);
  useEffect(() => {
    invalidate();
    return () => {
      obj?.traverse((o) => {
        (o as THREE.Mesh).geometry?.dispose();
        ((o as THREE.Mesh).material as THREE.Material | undefined)?.dispose();
      });
    };
  }, [obj, invalidate]);
  return obj ? <primitive object={obj} name="stock" /> : null;
}

// ------------------------------------------------------------------ WCS ----

function Wcs() {
  const setup = useProject(rendered);
  const origin = setup ? wcsOrigin(setup) : null;
  const key = origin ? `${origin.x},${origin.y},${origin.z}` : "";
  const invalidate = useThree((s) => s.invalidate);
  const obj = useMemo(() => {
    if (!origin) return null;
    const t = new THREE.Group();
    const size = 8;
    const mk = (d: [number, number, number], token: string) => {
      const g = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), new THREE.Vector3(...d).multiplyScalar(size)]);
      const l = new THREE.Line(g, tagged(new THREE.LineBasicMaterial({ depthTest: false }), token));
      l.renderOrder = 7;
      l.raycast = () => {};
      return l;
    };
    t.add(mk([1, 0, 0], "axis-x"), mk([0, 1, 0], "axis-y"), mk([0, 0, 1], "axis-z"));
    t.position.set(origin.x, origin.y, origin.z);
    return t;
  }, [key]);
  useEffect(() => invalidate(), [obj, invalidate]);
  return obj ? <primitive object={obj} name="wcs" /> : null;
}

// ------------------------------------------------------------- outlines ----

function currentProfilePicks(s: ProjectState): number[] {
  if (s.geometryEdit !== null) return findOp(s.project, s.geometryEdit)?.op.geometry_refs ?? NO_IDS;
  return s.picked;
}

function Outlines() {
  const outlines = useView((s) => s.outlines);
  const hidden = useProject((s) => s.outlinesHidden);
  const picks = useProject(currentProfilePicks);
  const hover = useView((s) => (s.hover?.kind === "profile" ? s.hover.id : null));
  const invalidate = useThree((s) => s.invalidate);
  const group = useMemo(() => buildOutlines(outlines), [outlines]);
  useEffect(() => {
    registry.outlines.clear();
    for (const l of group.children as THREE.Line[]) registry.outlines.set(l.userData.profileId as number, l);
    return () => {
      group.traverse((o) => {
        (o as THREE.Line).geometry?.dispose();
        ((o as THREE.Line).material as THREE.Material | undefined)?.dispose();
      });
    };
  }, [group]);
  useEffect(() => {
    const sel = new Set(picks);
    for (const l of group.children as THREE.Line[]) {
      const id = l.userData.profileId as number;
      const m = l.material as THREE.LineBasicMaterial;
      m.userData.token = sel.has(id) || hover === id ? TOKENS.selected : TOKENS.profile;
      m.color.copy(tokenColor(m.userData.token));
      l.renderOrder = sel.has(id) ? 2 : 1;
    }
    group.visible = !hidden;
    invalidate();
  }, [group, picks, hover, hidden, invalidate]);
  return <primitive object={group} name="outlines" />;
}

function buildOutlines(outlines: Outline[]): THREE.Group {
  const g = new THREE.Group();
  for (const o of outlines) {
    const geom = new THREE.BufferGeometry().setFromPoints(o.points.map((p) => new THREE.Vector3(p.x, p.y, 0)));
    const line = new THREE.Line(geom, tagged(new THREE.LineBasicMaterial(), TOKENS.profile));
    line.userData.profileId = o.id;
    g.add(line);
  }
  return g;
}

// ------------------------------------------------------------ toolpaths ----

function Toolpaths() {
  const paths = useProject((s) => (s.output && s.output.setup === s.setupIndex ? s.output.paths : null));
  const selected = useProject((s) => (s.selection.kind === "ops" ? s.selection.ids : null));
  const hidden = useView((s) => s.hiddenKinds);
  const hiddenOps = useView((s) => s.hiddenOps);
  const showAll = useView((s) => s.showAllPaths);
  const invalidate = useThree((s) => s.invalidate);
  const group = useMemo(() => buildPaths(paths), [paths]);
  useEffect(() => {
    registry.paths = paths;
    return () => {
      group.traverse((o) => {
        (o as THREE.Line).geometry?.dispose();
        ((o as THREE.Line).material as THREE.Material | undefined)?.dispose();
      });
    };
  }, [group, paths]);
  useEffect(() => {
    const lit = selected && selected.length ? new Set(selected) : null;
    for (const o of group.children as THREE.LineSegments[]) {
      const kind = o.userData.kind as MoveKind;
      const on = !lit || lit.has(o.userData.opId as number);
      const m = o.material as THREE.LineBasicMaterial;
      m.userData.token = lit && on && kind === "Feed" ? TOKENS.pathSelected : (m.userData.base as string);
      m.color.copy(tokenColor(m.userData.token));
      m.transparent = !on;
      m.opacity = on ? 1 : DIMMED_OPACITY;
      m.needsUpdate = true;
      o.renderOrder = on && lit ? 3 : 0;
      // Selected operations show alone unless "All paths" is on; an
      // operation's eye hides its paths whatever is selected.
      o.visible = !hidden.includes(kind) && !hiddenOps.includes(o.userData.opId as number) && (on || showAll);
    }
    invalidate();
  }, [group, selected, hidden, hiddenOps, showAll, invalidate]);
  return <primitive object={group} name="toolpaths" />;
}

/** One LineSegments per operation and move kind. */
function buildPaths(p: Paths | null): THREE.Group {
  const g = new THREE.Group();
  if (!p) return g;
  const groups = new Map<string, { op: number; kind: MoveKind; segs: number[] }>();
  const n = runCount(p);
  for (let i = 0; i < n; i++) {
    const op = p.runs[i * 4];
    const kind = runKind(p, i);
    const first = p.runs[i * 4 + 2];
    const count = p.runs[i * 4 + 3];
    const key = `${op}:${kind}`;
    let e = groups.get(key);
    if (!e) groups.set(key, (e = { op, kind, segs: [] }));
    for (let v = first; v + 1 < first + count; v++) e.segs.push(v, v + 1);
  }
  for (const e of groups.values()) {
    const pos = new Float32Array(e.segs.length * 3);
    e.segs.forEach((v, i) => pos.set(p.verts.subarray(v * 3, v * 3 + 3), i * 3));
    const geom = new THREE.BufferGeometry();
    geom.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    const token = KIND_TOKENS[e.kind];
    const rapid = e.kind === "Rapid" || e.kind === "Retract";
    const mat = rapid ? tagged(new THREE.LineDashedMaterial({ dashSize: 1.5, gapSize: 1 }), token) : tagged(new THREE.LineBasicMaterial(), token);
    mat.userData.base = token;
    const line = new THREE.LineSegments(geom, mat);
    if (rapid) line.computeLineDistances();
    line.userData.kind = e.kind;
    line.userData.opId = e.op;
    line.raycast = () => {};
    g.add(line);
  }
  return g;
}

function MoveMark() {
  const m = useProject((s) => s.activeMove);
  const paths = useProject((s) => (s.output && s.output.setup === s.setupIndex ? s.output.paths : null));
  const invalidate = useThree((s) => s.invalidate);
  const obj = useMemo(() => {
    const r = m?.ref;
    if (!r || r.first === null || r.last === null || !paths) return null;
    const g = new THREE.Group();
    const pts = paths.verts.slice(r.first * 3, (r.last + 1) * 3);
    const lg = new THREE.BufferGeometry();
    lg.setAttribute("position", new THREE.BufferAttribute(pts, 3));
    const line = new THREE.Line(lg, tagged(new THREE.LineBasicMaterial({ depthTest: false }), TOKENS.moveMark));
    line.renderOrder = 6;
    const end = new THREE.BufferGeometry();
    end.setAttribute("position", new THREE.BufferAttribute(paths.verts.slice(r.last * 3, r.last * 3 + 3), 3));
    const dot = new THREE.Points(end, tagged(new THREE.PointsMaterial({ size: 8, sizeAttenuation: false, depthTest: false }), TOKENS.moveMark));
    dot.renderOrder = 6;
    for (const o of [line, dot]) {
      o.raycast = () => {};
      g.add(o);
    }
    return g;
  }, [m, paths]);
  useEffect(() => invalidate(), [obj, invalidate]);
  return obj ? <primitive object={obj} /> : null;
}

// ----------------------------------------------------------- simulation ----

function SimLayer() {
  const { invalidate, scene } = useThree();
  const group = useMemo(() => new THREE.Group(), []);
  const marker = useMemo(() => new THREE.Group(), []);
  useEffect(() => {
    let sim: SimMesh | null = null;
    let markerKey = "";
    const stockFill = (visible: boolean) => {
      const f = scene.getObjectByName("stock-fill");
      if (f) f.visible = visible;
    };
    viewApi.setSim = (info) => {
      for (const o of [...group.children]) group.remove(o);
      sim = info ? new SimMesh(info) : null;
      if (sim) group.add(sim.top, sim.walls);
      // The transparent stock box would veil the simulated stock.
      stockFill(!info);
      if (!info) viewApi.setToolMarker(null, null);
      invalidate();
    };
    viewApi.applyPatch = (rect, z) => {
      const was = sim?.comparing;
      sim?.apply(rect, z);
      if (was && !sim?.comparing) compareStale();
      invalidate();
    };
    viewApi.setCompare = (delta) => {
      sim?.setCompare(delta);
      invalidate();
    };
    viewApi.setToolMarker = (pos, tool) => {
      const key = tool ? JSON.stringify([tool.kind, tool.diameter, tool.flute_length]) : "";
      if (key !== markerKey) {
        for (const o of [...marker.children]) marker.remove(o);
        markerKey = key;
        if (tool) marker.add(toolMesh(tool));
      }
      marker.visible = !!pos && !!tool;
      if (pos) marker.position.set(pos.x, pos.y, pos.z);
      invalidate();
    };
    const unsub = useShell.subscribe((a, b) => {
      if (a.theme !== b.theme) sim?.recolor();
    });
    return unsub;
  }, [group, marker, invalidate, scene]);
  return (
    <>
      <primitive object={group} />
      <primitive object={marker} />
    </>
  );
}

// -------------------------------------------------------------- picking ----

interface Hit {
  hover: Hover;
  pick: ModelPick[] | { profile: number };
}

function Picking() {
  const { gl, camera, size, invalidate } = useThree();
  const camRef = useRef(camera);
  camRef.current = camera;
  useEffect(() => {
    const el = gl.domElement;
    const raycaster = new THREE.Raycaster();
    (raycaster as THREE.Raycaster & { firstHitOnly?: boolean }).firstHitOnly = true;
    const ndc = new THREE.Vector2();

    const worldPerPx = (at: THREE.Vector3) => {
      const cam = camRef.current;
      if (cam instanceof THREE.OrthographicCamera) return 1 / cam.zoom;
      const d = cam.position.distanceTo(at);
      return (2 * d * Math.tan(THREE.MathUtils.degToRad(FOV / 2))) / size.height;
    };
    const toScreen = (p: THREE.Vector3) => {
      const v = p.clone().project(camRef.current);
      return new THREE.Vector2(((v.x + 1) / 2) * size.width, ((1 - v.y) / 2) * size.height);
    };

    const hitAt = (clientX: number, clientY: number): Hit | null => {
      const r = el.getBoundingClientRect();
      ndc.set(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
      raycaster.setFromCamera(ndc, camRef.current);
      const filter = useView.getState().filter;
      // Nearest model surface.
      let best: { id: number; obj: ModelObj; hit: THREE.Intersection } | null = null;
      for (const [id, obj] of registry.models) {
        const h = raycaster.intersectObject(obj.mesh, false)[0];
        if (h && (!best || h.distance < best.hit.distance)) best = { id, obj, hit: h };
      }
      const surface = best?.hit.distance ?? Infinity;
      const threshold = PICK_PX * worldPerPx(best?.hit.point ?? new THREE.Vector3());
      // Edges (when picking edges or loops), not hidden behind a surface.
      if (filter === "edges" || filter === "loops") {
        raycaster.params.Line = { threshold };
        let e: { id: number; obj: ModelObj; hit: THREE.Intersection } | null = null;
        for (const [id, obj] of registry.models) {
          for (const h of raycaster.intersectObject(obj.edges, false)) {
            if (h.distance > surface + threshold * 2) continue;
            if (!e || h.distance < e.hit.distance) e = { id, obj, hit: h };
          }
        }
        if (e) {
          const edge = e.obj.data.segEdge[(e.hit.index ?? 0) / 2];
          // A loop is the boundary of the face under the cursor through this edge.
          const face = best && best.id === e.id ? best.obj.data.triFace[best.hit.faceIndex ?? 0] : null;
          const ids = filter !== "loops" ? [edge] : face !== null ? faceLoop(e.obj.data, face, edge) : edgeLoop(e.obj.data, edge);
          return { hover: { kind: "edge", model: e.id, ids }, pick: ids.map((id) => ({ model: e!.id, kind: "edge", id })) };
        }
      }
      if (best && filter === "faces") {
        const face = best.obj.data.triFace[best.hit.faceIndex ?? 0];
        return { hover: { kind: "face", model: best.id, ids: [face] }, pick: [{ model: best.id, kind: "face", id: face }] };
      }
      if (best && filter === "points") {
        // Snap to the nearest corner of the hit triangle within the pick radius.
        const t = best.hit.faceIndex ?? 0;
        const d = best.obj.data;
        const mw = best.obj.mesh.matrixWorld;
        const at = toScreen(best.hit.point);
        let point = best.hit.point.clone();
        let near = PICK_PX * 2;
        for (let c = 0; c < 3; c++) {
          const v = d.indices[t * 3 + c] * 3;
          const w = new THREE.Vector3(d.positions[v], d.positions[v + 1], d.positions[v + 2]).applyMatrix4(mw);
          const dist = toScreen(w).distanceTo(at);
          if (dist < near) {
            near = dist;
            point = w;
          }
        }
        const r3 = (v: number) => Math.round(v * 1e6) / 1e6;
        const p = { x: r3(point.x), y: r3(point.y), z: r3(point.z) };
        return { hover: { kind: "point", model: best.id, point: p }, pick: [{ model: best.id, kind: "point", point: p }] };
      }
      // The drawing's outlines.
      if (registry.outlines.size && registry.content) {
        const lines = [...registry.outlines.values()].filter((l) => l.parent?.visible);
        raycaster.params.Line = { threshold: PICK_PX * worldPerPx(raycaster.ray.origin.clone().add(raycaster.ray.direction.clone().multiplyScalar(100))) };
        const h = raycaster.intersectObjects(lines, false).find((x) => x.distance <= surface + threshold * 2);
        if (h) {
          const id = h.object.userData.profileId as number;
          return { hover: { kind: "profile", id }, pick: { profile: id } };
        }
      }
      return null;
    };

    viewApi.toClient = (p) => {
      const r = el.getBoundingClientRect();
      const v = new THREE.Vector3(p.x, p.y, p.z).project(camRef.current);
      return { x: r.left + ((v.x + 1) / 2) * r.width, y: r.top + ((1 - v.y) / 2) * r.height };
    };
    let down: { x: number; y: number; button: number } | null = null;
    let frame = 0;
    let last: { x: number; y: number } | null = null;
    const hoverNow = () => {
      frame = 0;
      if (!last) return;
      const h = hitAt(last.x, last.y);
      const cur = useView.getState().hover;
      if (JSON.stringify(cur) !== JSON.stringify(h?.hover ?? null)) {
        useView.getState().setHover(h?.hover ?? null);
        invalidate();
      }
      el.style.cursor = h ? "pointer" : "";
    };
    const onMove = (e: PointerEvent) => {
      if (e.buttons) return;
      last = { x: e.clientX, y: e.clientY };
      if (!frame) frame = requestAnimationFrame(hoverNow);
    };
    const onLeave = () => {
      last = null;
      useView.getState().setHover(null);
      invalidate();
    };
    const onDown = (e: PointerEvent) => {
      down = { x: e.clientX, y: e.clientY, button: e.button };
      el.focus({ preventScroll: true });
    };
    const onUp = (e: PointerEvent) => {
      if (!down || down.button !== 0 || e.button !== 0) return;
      const moved = Math.hypot(e.clientX - down.x, e.clientY - down.y);
      down = null;
      if (moved > DRAG_PX) return;
      const h = hitAt(e.clientX, e.clientY);
      const add = e.shiftKey;
      const remove = e.ctrlKey || e.metaKey;
      if (h && "profile" in h.pick) {
        legacy.pickProfile(h.pick.profile, add || remove);
        return;
      }
      const req = useView.getState().request;
      if (req) {
        // Waiting for a pick of one kind: take it, leave the selection alone.
        const all = h && !("profile" in h.pick) ? (h.pick as ModelPick[]) : [];
        const want = req.filter === "faces" ? "face" : req.filter === "points" ? "point" : "edge";
        if (all.length && all.every((p) => p.kind === want)) {
          if (!req.keep) {
            // Ending the wait by taking the pick is not a cancel.
            useView.setState({ request: { ...req, cancelled: undefined } });
            useView.getState().requestPick(null);
          }
          req.done(all[0], all, { add, remove });
        }
        invalidate();
        return;
      }
      const s = useProject.getState();
      const picks = h ? (h.pick as ModelPick[]) : [];
      const has = (p: ModelPick) => s.modelPicks.some((q) => samePick(p, q));
      if (remove) s.setModelPicks(s.modelPicks.filter((q) => !picks.some((p) => samePick(p, q))));
      else if (add) s.setModelPicks([...s.modelPicks, ...picks.filter((p) => !has(p))]);
      else s.setModelPicks(picks);
      invalidate();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      const t = e.target;
      if (t instanceof Element && t.closest("input, textarea, select, dialog, [role=menu]")) return;
      if (useView.getState().request) {
        useView.getState().requestPick(null);
        return;
      }
      if (useProject.getState().modelPicks.length) {
        useProject.getState().setModelPicks([]);
        invalidate();
      }
    };
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerleave", onLeave);
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointerup", onUp);
    el.addEventListener("contextmenu", (e) => e.preventDefault());
    window.addEventListener("keydown", onKey);
    return () => {
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerleave", onLeave);
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointerup", onUp);
      window.removeEventListener("keydown", onKey);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [gl, size, invalidate]);
  return null;
}

/** Dev and test handle: pick what is under a client point, as a click would. */
export const pickingForTests = { registry };
// Dev only: end-to-end tests read the live registry here, since a module
// imported from the test page can be a second copy with an empty one.
if (import.meta.env.DEV) Object.assign(window, { __stonepathRegistry: registry });
