// Backend access. In the Tauri window this is IPC to the Rust commands in
// src-tauri/src/lib.rs (which also own the file dialogs). In a plain browser
// (`npm run dev` + `npm run bridge`) it is HTTP to the dev bridge, which runs
// the same Rust command layer; file dialogs become <input type=file> and
// downloads.

import type { ToolLibrary } from "./library";
import type { GenerateResponse, ImportResult, Machine, Outline, Profile, Project, SimFrame, SimInfo } from "./model";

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

export interface Backend {
  readonly kind: "tauri" | "browser";
  importDxf(assumeInch: boolean): Promise<Imported | null>;
  openProject(): Promise<Opened | null>;
  /** `path` null = ask where to save. Returns the path written, or null if cancelled. */
  saveProject(project: Project, path: string | null): Promise<string | null>;
  exportNc(gcode: string, defaultName: string): Promise<string | null>;
  outlines(profiles: Profile[]): Promise<Outline[]>;
  generate(project: Project, setup: number): Promise<GenerateResponse>;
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
    saveProject: (project, path) => invoke("save_project", { project, path }),
    exportNc: (gcode, defaultName) => invoke("export_nc", { gcode, defaultName }),
    outlines: (profiles) => invoke("outlines", { profiles }),
    generate: (project, setup) => invoke("generate", { project, setup }),
    simStart: (project, setup) => invoke("sim_start", { project, setup }),
    simSeek: (t) => invoke("sim_seek", { t }),
    loadLibrary: () => invoke("load_library"),
    saveLibrary: (library) => invoke("save_library", { library }),
    importLibrary: () => invoke("import_library"),
    exportLibrary: (library) => invoke("export_library", { library }),
    stonesenderProfiles: () => invoke("stonesender_profiles"),
    importSenderProfile: () => invoke("import_sender_profile"),
    setTitle: (title) => void win.setTitle(title).catch(() => {}),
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
  };
}

export async function createBackend(): Promise<Backend> {
  return isTauri() ? tauriBackend() : browserBackend();
}
