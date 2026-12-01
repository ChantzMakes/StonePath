// Backend access. In the Tauri window this is IPC to the Rust commands in
// src-tauri/src/lib.rs (which also own the file dialogs). In a plain browser
// (`npm run dev` + `npm run bridge`) it is HTTP to the dev bridge, which runs
// the same Rust command layer; file dialogs become <input type=file> and
// downloads.

import type { ToolLibrary } from "./library";
import type {
  Box3,
  Estimate,
  GenerateResponse,
  GeometryKind,
  GeometryRef,
  ImportResult,
  Issue,
  Machine,
  ModelKind,
  Outline,
  Profile,
  Project,
  SimFrame,
  SimInfo,
} from "./model";

export interface Imported {
  name: string;
  result: ImportResult;
}
export interface Opened {
  /** File path in the desktop app; file name in the browser. */
  path: string;
  project: Project;
}

export interface LoadedLibrary {
  /** Where the library is kept (shown to the user). */
  path: string;
  library: ToolLibrary;
}

/** A StoneSender machine profile offered for import. */
export interface SenderProfile {
  id: string;
  name: string;
  /** StoneSender's current profile. */
  active: boolean;
  /** Null when the profile can't be used (see `error`). tool_change_secs is 0. */
  machine: Machine | null;
  spin_up_secs: number;
  error: string | null;
}
export interface SenderProfiles {
  /** StoneSender's data folder (where StonePath looked). */
  dir: string;
  profiles: SenderProfile[];
}

/** One operation after a generate job. */
export interface OpReport {
  op_id: number;
  status: "ok" | "warning" | "error";
  /** Reused from an earlier job: its inputs had not changed. */
  cached: boolean;
}
export interface JobReport {
  ops: OpReport[];
  issues: Issue[];
  gcode: string | null;
  estimate: Estimate;
}
export interface JobStatus {
  id: number;
  state: "running" | "done" | "cancelled" | "failed";
  done: number;
  total: number;
  /** The operation being generated. */
  current: number | null;
  error: string | null;
  report: JobReport | null;
}

/** Where a model file comes from (stonepath-app models::Source). */
export type ModelSource = { path: string } | { name: string; bytes: number[] };
export type ModelUnits = "mm" | "inch";

/** The backend's ModelInfo (stonepath-model). */
export interface ModelInfo {
  name: string;
  hash: string;
  kind: ModelKind;
  units: string;
  units_assumed: boolean;
  bbox: Box3;
  face_count: number;
  edge_count: number;
  triangle_count: number;
}

export interface ModelImportStatus {
  id: number;
  state: "running" | "done" | "failed";
  /** What it is doing, for the progress line. */
  stage: string;
  error: string | null;
  info: ModelInfo | null;
  /** Saved in the project: a full path (desktop) or the file name (browser). */
  path: string;
}

/** A floor of a suggested pocket (stonepath_model::derive::PocketFloor). */
export interface PocketFloor {
  face: number;
  /** Setup Z. */
  z: number;
  area: number;
}

/** What "Find features" suggests (stonepath_model::derive::Feature). */
export type Feature =
  | { type: "Pocket"; floors: PocketFloor[] }
  | { type: "Holes"; diameter: number; ids: number[]; through: number; top: number; bottom: number; approximate: boolean }
  | { type: "Outline"; loops: number };

/** A selection to find again on a replacement model. */
export interface ResolveItem {
  ref: GeometryRef;
  transform: number[];
  /** For the message: "Pocket floor", "Drill holes", … */
  what: string;
}

/** Stock against the model (api::WireComparison); `delta` is base64 f32. */
export interface SimComparison {
  nx: number;
  ny: number;
  delta: string;
  leftover_cells: number;
  gouge_cells: number;
  max_leftover: number;
  max_gouge: number;
}

export interface Backend {
  readonly kind: "tauri" | "browser";
  importDxf(assumeInch: boolean): Promise<Imported | null>;
  openProject(): Promise<Opened | null>;
  /** Open a known file (recent files). Desktop app and dev bridge only. */
  openProjectPath(path: string): Promise<Project>;
  /** `path` null = ask where to save. Returns the path written, or null if cancelled. */
  saveProject(project: Project, path: string | null): Promise<string | null>;
  exportNc(gcode: string, defaultName: string): Promise<string | null>;
  outlines(profiles: Profile[]): Promise<Outline[]>;
  generate(project: Project, setup: number): Promise<GenerateResponse>;
  /** Start generating a setup off the UI thread; returns the job id.
   *  `force` = operation ids to regenerate even if cached. */
  generateStart(project: Project, setup: number, force?: number[]): Promise<number>;
  generateStatus(id: number): Promise<JobStatus>;
  /** Stops before the next operation. */
  generateCancel(id: number): Promise<void>;
  /** A finished job's toolpaths (see project/paths.ts). */
  generatePaths(id: number): Promise<ArrayBuffer>;
  simStart(project: Project, setup: number): Promise<SimInfo>;
  simSeek(t: number): Promise<SimFrame>;
  loadLibrary(): Promise<LoadedLibrary>;
  /** Rejects with the library's problems instead of saving a bad file. */
  saveLibrary(library: ToolLibrary): Promise<void>;
  importLibrary(): Promise<ToolLibrary | null>;
  exportLibrary(library: ToolLibrary): Promise<string | null>;
  /** The profiles StoneSender has saved on this computer. */
  stonesenderProfiles(): Promise<SenderProfiles>;
  /** Pick a profile file (an exported .cncprofile.json); null if cancelled. */
  importSenderProfile(): Promise<SenderProfile | null>;
  setTitle(title: string): void;
  /** Ask for a model file; null if cancelled. */
  pickModel(): Promise<ModelSource | null>;
  /** Start reading a model off the UI thread; returns the import id. */
  modelImportStart(source: ModelSource, units: ModelUnits): Promise<number>;
  modelImportStatus(id: number): Promise<ModelImportStatus>;
  /** A finished import's display mesh (models/mesh.ts decodes it). */
  modelMesh(id: number): Promise<ArrayBuffer>;
  /** A selection on an imported model → the reference an operation keeps. */
  modelDerive(hash: string, modelId: number, kind: GeometryKind, ids: number[], transform: number[]): Promise<GeometryRef>;
  /** "Find features": suggestions for the placed model. */
  modelFeatures(hash: string, transform: number[]): Promise<Feature[]>;
  /** Find selections again on a replacement model (already imported). */
  modelResolve(hash: string, name: string, items: ResolveItem[]): Promise<GeometryRef[]>;
  /** The running simulation's stock, as it is now, against the model. */
  simCompare(hash: string, transform: number[]): Promise<SimComparison>;
}

function isTauri(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

async function tauriBackend(): Promise<Backend> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  return {
    kind: "tauri",
    importDxf: (assumeInch) => invoke("open_dxf", { assumeInch }),
    openProject: () => invoke("open_project"),
    openProjectPath: (path) => invoke("open_project_path", { path }),
    saveProject: (project, path) => invoke("save_project", { project, path }),
    exportNc: (gcode, defaultName) => invoke("export_nc", { gcode, defaultName }),
    outlines: (profiles) => invoke("outlines", { profiles }),
    generate: (project, setup) => invoke("generate", { project, setup }),
    generateStart: (project, setup, force) => invoke("generate_start", { project, setup, opIds: force ?? null }),
    generateStatus: (id) => invoke("generate_status", { id }),
    generateCancel: (id) => invoke("generate_cancel", { id }),
    generatePaths: (id) => invoke<ArrayBuffer>("generate_paths", { id }),
    simStart: (project, setup) => invoke("sim_start", { project, setup }),
    simSeek: (t) => invoke("sim_seek", { t }),
    loadLibrary: () => invoke("load_library"),
    saveLibrary: (library) => invoke("save_library", { library }),
    importLibrary: () => invoke("import_library"),
    exportLibrary: (library) => invoke("export_library", { library }),
    stonesenderProfiles: () => invoke("stonesender_profiles"),
    importSenderProfile: () => invoke("import_sender_profile"),
    setTitle: (title) => void win.setTitle(title).catch(() => {}),
    async pickModel() {
      const path = await invoke<string | null>("pick_model");
      return path ? { path } : null;
    },
    modelImportStart: (source, units) => invoke("model_import_start", { args: { ...source, units } }),
    modelImportStatus: (id) => invoke("model_import_status", { id }),
    modelMesh: (id) => invoke<ArrayBuffer>("model_mesh", { id }),
    modelDerive: (hash, model_id, kind, ids, transform) => invoke("model_derive", { args: { hash, model_id, kind, ids, transform } }),
    modelFeatures: (hash, transform) => invoke("model_features", { args: { hash, transform } }),
    modelResolve: (hash, name, items) => invoke("model_resolve", { args: { hash, name, items } }),
    simCompare: (hash, transform) => invoke("sim_compare", { args: { hash, transform } }),
  };
}

async function call<T>(cmd: string, args: unknown): Promise<T> {
  const r = await fetch(`/api/${cmd}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args),
  });
  let body: unknown;
  try {
    body = await r.json();
  } catch {
    throw new Error(`dev bridge not reachable (${r.status}); run \`npm run bridge\``);
  }
  if (!r.ok) throw (body as { error?: string }).error ?? `HTTP ${r.status}`;
  return body as T;
}

async function callBinary(cmd: string, args: unknown): Promise<ArrayBuffer> {
  const r = await fetch(`/api/${cmd}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args),
  });
  if (!r.ok) {
    const body = (await r.json().catch(() => ({}))) as { error?: string };
    throw body.error ?? `HTTP ${r.status}`;
  }
  return r.arrayBuffer();
}

/** Wait for the user to pick a file in the page's hidden file input. */
function pickFile(accept: string): Promise<File | null> {
  const input = document.getElementById("file-input") as HTMLInputElement;
  input.accept = accept;
  input.value = "";
  return new Promise((resolve) => {
    const done = () => {
      input.removeEventListener("change", done);
      input.removeEventListener("cancel", done);
      resolve(input.files?.[0] ?? null);
    };
    input.addEventListener("change", done);
    input.addEventListener("cancel", done);
    input.click();
  });
}

declare global {
  interface Window {
    /** Browser mode only: the last "saved" file, for inspection in dev tools. */
    __stonepathLastSave?: { name: string; text: string };
  }
}

function download(name: string, text: string) {
  window.__stonepathLastSave = { name, text };
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

function browserBackend(): Backend {
  return {
    kind: "browser",
    async importDxf(assumeInch) {
      const f = await pickFile(".dxf");
      if (!f) return null;
      const bytes = Array.from(new Uint8Array(await f.arrayBuffer()));
      return { name: f.name, result: await call<ImportResult>("import_dxf", { bytes, assume_inch: assumeInch }) };
    },
    async openProject() {
      const f = await pickFile(".json");
      if (!f) return null;
      return { path: f.name, project: await call<Project>("parse_project", { text: await f.text() }) };
    },
    openProjectPath: (path) => call("open_project_path", { path }),
    async saveProject(project, path) {
      const name = path ?? "part.stonepath.json";
      download(name, await call<string>("project_json", { project }));
      return name;
    },
    async exportNc(gcode, defaultName) {
      download(defaultName, gcode);
      return defaultName;
    },
    outlines: (profiles) => call("outlines", { profiles }),
    generate: (project, setup) => call("generate", { project, setup }),
    generateStart: (project, setup, force) => call("generate_start", { project, setup, op_ids: force ?? null }),
    generateStatus: (id) => call("generate_status", { id }),
    generateCancel: (id) => call("generate_cancel", { id }),
    generatePaths: (id) => callBinary("generate_paths", { id }),
    simStart: (project, setup) => call("sim_start", { project, setup }),
    simSeek: (t) => call("sim_seek", { t }),
    loadLibrary: () => call("load_library", {}),
    saveLibrary: (library) => call("save_library", { library }),
    async importLibrary() {
      const f = await pickFile(".json");
      if (!f) return null;
      return call<ToolLibrary>("parse_library", { text: await f.text() });
    },
    async exportLibrary(library) {
      download("tool_library.json", await call<string>("library_json", { library }));
      return "tool_library.json";
    },
    // The bridge runs on this computer, so it reads StoneSender's folder too.
    stonesenderProfiles: () => call("stonesender_profiles", {}),
    async importSenderProfile() {
      const f = await pickFile(".json");
      if (!f) return null;
      return call<SenderProfile>("parse_sender_profile", { text: await f.text(), name: f.name });
    },
    setTitle: (title) => (document.title = title),
    async pickModel() {
      const f = await pickFile(".step,.stp,.stl,.3mf,.obj");
      if (!f) return null;
      return { name: f.name, bytes: Array.from(new Uint8Array(await f.arrayBuffer())) };
    },
    modelImportStart: (source, units) => call("model_import_start", { ...source, units }),
    modelImportStatus: (id) => call("model_import_status", { id }),
    modelMesh: (id) => callBinary("model_mesh", { id }),
    modelDerive: (hash, model_id, kind, ids, transform) => call("model_derive", { hash, model_id, kind, ids, transform }),
    modelFeatures: (hash, transform) => call("model_features", { hash, transform }),
    modelResolve: (hash, name, items) => call("model_resolve", { hash, name, items }),
    simCompare: (hash, transform) => call("sim_compare", { hash, transform }),
  };
}

export async function createBackend(): Promise<Backend> {
  return isTauri() ? tauriBackend() : browserBackend();
}

let instance: Promise<Backend> | null = null;

/** The one backend of this window (created on first use). */
export function backend(): Promise<Backend> {
  return (instance ??= createBackend());
}
