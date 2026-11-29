// The M2–M7 panels and viewer, hosted inside the React shell (shell/Shell.tsx)
// until the feature tree and inspector replace them (M2 redesign, decision D45).
// The shell provides the elements this file fills (#sec-*, #viewer, #toast…);
// project name, generation output and the Post action go to the shell store.
import { useShell } from "./shell/store";
import { createBackend, type Backend, type SenderProfile } from "./backend";
import {
  addToLibrary,
  estimateSummary,
  fmtDuration,
  freeToolNumber,
  machineCheck,
  machineFromValues,
  machineToValues,
  materials,
  mergeLibraries,
  toolFromLibrary,
  type MachineValues,
  postForStoneSender,
  type ToolLibrary,
} from "./library";
import { renderForm, type FieldSpec, type FormHandle, type RawValues, type Values } from "./forms";
import {
  MOVE_KINDS,
  contourFormLimitations,
  contourFromValues,
  contourToValues,
  defaultContourValues,
  describeProfile,
  geometryBBox,
  isClosed,
  newProject,
  nextId,
  opTypeName,
  profileBBox,
  setupFromValues,
  setupToValues,
  stockAround,
  toolFromValues,
  toolToValues,
  wcsOrigin,
  type ContourOp,
  type ContourSide,
  type AdaptiveOp,
  type BoreOp,
  type ChamferOp,
  type ContourValues,
  type DrillOp,
  type EngraveOp,
  type FaceOp,
  type GenerateResponse,
  type Operation,
  type PocketOp,
  type Profile,
  type Project,
  type SetupValues,
  type SimInfo,
  type SlotOp,
  type Tool,
  type ToolValues,
  type TraceOp,
} from "./model";
import {
  adaptiveFormLimitations,
  adaptiveFromValues,
  adaptiveToValues,
  boreFromValues,
  boreToValues,
  chamferFromValues,
  chamferToValues,
  defaultAdaptiveValues,
  defaultBoreValues,
  defaultChamferValues,
  defaultEngraveValues,
  defaultPathValues,
  engraveFromValues,
  engraveToValues,
  m5FormLimitations,
  pathToValues,
  slotFromValues,
  traceFromValues,
  type AdaptiveValues,
  type BoreValues,
  type ChamferValues,
  type EngraveValues,
  type PathValues,
  defaultDrillValues,
  defaultFaceValues,
  defaultPocketValues,
  drillFormLimitations,
  drillFromValues,
  drillToValues,
  faceFormLimitations,
  faceFromValues,
  faceToValues,
  pocketFormLimitations,
  pocketFromValues,
  pocketToValues,
  type DrillValues,
  type FaceValues,
  type PocketValues,
} from "./opvalues";
import { KIND_TOKENS, Viewer, decodeHeights } from "./viewer";

// ----------------------------------------------------------------- state ----

interface State {
  project: Project;
  /** Where the project was opened from / saved to (desktop: full path). */
  path: string | null;
  dirty: boolean;
  selection: Set<number>;
  importWarnings: string[];
  generated: GenerateResponse | null;
  /** The project changed since the last generate. */
  stale: boolean;
  editingTool: number | "new" | null;
  editingOp: number | "new" | null;
  /** Type of the operation being created (editingOp === "new"). */
  newOpType: EditableType;
  /** Geometry refs of the op being edited. */
  editRefs: number[];
  activeOp: number | null;
  busy: boolean;
  /** Running simulation, if any. */
  sim: SimState | null;
  /** The user's tool library, loaded when the library panel first opens. */
  library: ToolLibrary | null;
  libraryPath: string;
  libraryOpen: boolean;
  /** Project tool being stored in the library (asks for a material). */
  toLibrary: number | null;
  /** Setup shown, edited, generated and simulated. */
  setupIndex: number;
}

interface SimState {
  info: SimInfo;
  /** Time shown and time wanted (seconds). */
  t: number;
  target: number;
  playing: boolean;
  /** Playback speed, × real time. */
  speed: number;
  /** Toolpath running at `t`. */
  path: number;
}

const S: State = {
  project: newProject(),
  path: null,
  dirty: false,
  selection: new Set(),
  importWarnings: [],
  generated: null,
  stale: false,
  editingTool: null,
  editingOp: null,
  newOpType: "Contour2D",
  editRefs: [],
  activeOp: null,
  busy: false,
  sim: null,
  library: null,
  libraryPath: "",
  libraryOpen: false,
  toLibrary: null,
  setupIndex: 0,
};

let backend: Backend;
let lastTitle = "";

/** Unsaved form input, keyed by form, so re-renders (e.g. picking geometry
 *  while editing an operation) never lose what the user typed. */
const drafts = new Map<string, RawValues>();

function draftForm(key: string, host: HTMLElement, specs: FieldSpec[], initial: object): FormHandle {
  const f = renderForm(host, specs, drafts.get(key) ?? initial);
  const keep = () => drafts.set(key, f.raw());
  host.addEventListener("input", keep);
  host.addEventListener("change", keep);
  return {
    ...f,
    set(k, v) {
      f.set(k, v);
      keep();
    },
  };
}
let viewer: Viewer;

const $ = (id: string) => document.getElementById(id)!;

function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> & { dataset?: Record<string, string> } = {},
  ...children: (Node | string | null | false)[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  const { dataset, ...rest } = props;
  Object.assign(el, rest);
  if (dataset) Object.assign(el.dataset, dataset);
  for (const c of children) if (c !== null && c !== false) el.append(c);
  return el;
}

function button(label: string, onClick: () => void, opts: { primary?: boolean; disabled?: boolean; title?: string } = {}) {
  const b = h("button", {
    type: "button",
    className: opts.primary ? "ss-btn ss-btn-primary" : "ss-btn",
    textContent: label,
    disabled: !!opts.disabled,
    title: opts.title ?? "",
  });
  b.addEventListener("click", onClick);
  return b;
}

let toastTimer = 0;
function toast(msg: string, kind: "info" | "error" = "info") {
  const t = $("toast");
  t.textContent = msg;
  t.className = `show ${kind}`;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (t.className = ""), kind === "error" ? 8000 : 3500);
}

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** Run an async action with the UI marked busy; errors become toasts. */
async function busy(fn: () => Promise<void>) {
  if (S.busy) return;
  S.busy = true;
  document.body.classList.add("busy");
  try {
    await fn();
  } catch (e) {
    toast(errText(e), "error");
  } finally {
    S.busy = false;
    document.body.classList.remove("busy");
  }
}

/** Call after every project edit. */
function changed() {
  stopSim();
  S.dirty = true;
  if (S.generated) S.stale = true;
  render();
}

const setup = () => S.project.setups[S.setupIndex] ?? null;

/** Show another setup: its operations, stock and toolpaths. */
function selectSetup(i: number) {
  S.setupIndex = i;
  S.generated = null;
  S.stale = false;
  S.editingOp = S.activeOp = null;
  stopSim();
  drafts.delete("setup");
  dropOpDrafts();
  viewer.setToolpaths([]);
  render();
}

// ------------------------------------------------------------- file ops ----

function confirmDiscard(): boolean {
  return !S.dirty || confirm("Discard unsaved changes to this project?");
}

async function loadProject(p: Project, path: string | null) {
  S.project = p;
  S.path = path;
  S.dirty = false;
  S.selection.clear();
  S.importWarnings = [];
  S.generated = null;
  S.stale = false;
  S.editingTool = S.editingOp = S.activeOp = S.toLibrary = null;
  S.setupIndex = 0;
  stopSim();
  drafts.clear();
  await refreshGeometry();
  render();
  viewer.view("top");
}

async function refreshGeometry() {
  viewer.setOutlines(await backend.outlines(S.project.geometry));
}

function fileActions() {
  return {
    newProject: () => {
      if (confirmDiscard()) busy(() => loadProject(newProject(), null));
    },
    open: () =>
      busy(async () => {
        if (!confirmDiscard()) return;
        const r = await backend.openProject();
        if (r) {
          await loadProject(r.project, r.path);
          toast(`Opened ${baseName(r.path)}`);
        }
      }),
    save: (as: boolean) =>
      busy(async () => {
        const path = await backend.saveProject(S.project, as ? null : S.path);
        if (path) {
          S.path = path;
          S.dirty = false;
          render();
          toast(`Saved ${baseName(path)}`);
        }
      }),
  };
}

function baseName(p: string): string {
  return p.split(/[\\/]/).pop() ?? p;
}

async function importDxf() {
  await busy(async () => {
    const assumeInch = ($("assume-units") as HTMLSelectElement).value === "inch";
    const hasRefs = S.project.setups.some((s) => s.operations.some((o) => o.geometry_refs.length));
    if (S.project.geometry.length && !confirm("Replace the current geometry? Operations will lose their selections.")) return;
    const r = await backend.importDxf(assumeInch);
    if (!r) return;
    S.project.geometry = r.result.profiles;
    if (hasRefs) for (const s of S.project.setups) for (const o of s.operations) o.geometry_refs = [];
    S.importWarnings = r.result.warnings;
    S.selection.clear();
    if (!setup()) drafts.delete("setup");
    await refreshGeometry();
    changed();
    viewer.view("top");
    toast(`Imported ${r.result.profiles.length} profile(s) from ${r.name}`);
  });
}

// -------------------------------------------------------------- render ----

function render() {
  renderFileSection();
  renderGeometry();
  renderSetup();
  renderMachine();
  renderTools();
  renderOps();
  renderGenerate();
  renderSimBar();
  const s = setup();
  viewer.setStock(s?.stock ?? null);
  viewer.setWcs(s ? wcsOrigin(s) : null);
  viewer.setSelection(S.editingOp !== null ? S.editRefs : S.selection);
}

function section(id: string, title: string, ...body: (Node | string | null | false)[]) {
  const el = $(id);
  el.replaceChildren(h("h2", { textContent: title }), ...body.filter((b): b is Node | string => !!b));
  return el;
}

function renderFileSection() {
  const f = fileActions();
  const name = S.path ? baseName(S.path) : "Untitled";
  useShell.getState().setProject(name, S.dirty);
  const title = `${name}${S.dirty ? " •" : ""} — StonePath`;
  if (title !== lastTitle) backend.setTitle((lastTitle = title));
  section(
    "sec-file",
    "Project",
    h(
      "div",
      { className: "buttons" },
      button("New", f.newProject),
      button("Open…", f.open),
      button("Save", () => f.save(S.path === null || backend.kind === "browser")),
      button("Save as…", () => f.save(true)),
    ),
  );
}

function renderGeometry() {
  const g = S.project.geometry;
  const units = h(
    "select",
    { id: "assume-units", title: "Used only when the DXF does not state its units ($INSUNITS)" },
    h("option", { value: "mm", textContent: "Unitless DXF = mm" }),
    h("option", { value: "inch", textContent: "Unitless DXF = inch" }),
  );
  const prev = document.getElementById("assume-units") as HTMLSelectElement | null;
  if (prev) units.value = prev.value;

  const list = h("ul", { className: "profile-list" });
  for (const p of g) {
    const cb = h("input", { type: "checkbox", checked: S.selection.has(p.id) });
    cb.addEventListener("change", () => toggleSelect(p.id, true));
    list.append(
      h(
        "li",
        { dataset: { profile: String(p.id) }, className: S.selection.has(p.id) ? "selected" : "" },
        h("label", {}, cb, h("span", { className: "pid", textContent: `#${p.id}` }), describeProfile(p)),
        p.layer ? h("span", { className: "layer", textContent: p.layer }) : null,
      ),
    );
  }
  section(
    "sec-geometry",
    "Geometry",
    h("div", { className: "buttons" }, button("Import DXF…", importDxf, { primary: g.length === 0 }), units),
    g.length
      ? h(
          "div",
          { className: "row-actions" },
          h("span", { className: "muted", textContent: `${S.selection.size} of ${g.length} selected — click outlines in the view or tick here` }),
          button("All", () => setSelection(g.map((p) => p.id))),
          button("None", () => setSelection([])),
        )
      : h("p", { className: "muted", textContent: "No geometry yet. Import a DXF drawing (mm or inch)." }),
    list,
    S.importWarnings.length
      ? h("ul", { className: "warnings" }, ...S.importWarnings.map((w) => h("li", { textContent: w })))
      : null,
  );
}

function setSelection(ids: number[]) {
  if (S.editingOp !== null) S.editRefs = [...ids];
  else S.selection = new Set(ids);
  S.activeOp = null;
  render();
}

function toggleSelect(id: number, additive: boolean) {
  const cur = new Set(S.editingOp !== null ? S.editRefs : S.selection);
  if (additive) {
    if (cur.has(id)) cur.delete(id);
    else cur.add(id);
  } else if (cur.size === 1 && cur.has(id)) {
    cur.clear();
  } else {
    cur.clear();
    cur.add(id);
  }
  setSelection([...cur].sort((a, b) => a - b));
}

// --------------------------------------------------------------- setup ----

const setupSpecs: FieldSpec[] = [
  { key: "name", label: "Name", type: "text", required: true },
  {
    key: "wcs_origin",
    label: "WCS zero (G54)",
    type: "select",
    options: [
      ["StockTopFrontLeft", "Stock top, front-left corner"],
      ["StockTopCenter", "Stock top, center"],
      ["StockBottomFrontLeft", "Stock bottom, front-left corner"],
      ["ModelOrigin", "Drawing origin"],
    ],
  },
  { key: "size_x", label: "Stock X", type: "number", unit: "mm", gt: 0 },
  { key: "size_y", label: "Stock Y", type: "number", unit: "mm", gt: 0 },
  { key: "thickness", label: "Stock thickness", type: "number", unit: "mm", gt: 0 },
  { key: "min_x", label: "Stock min X", type: "number", unit: "mm" },
  { key: "min_y", label: "Stock min Y", type: "number", unit: "mm" },
  {
    key: "top_above",
    label: "Stock top above drawing",
    type: "number",
    unit: "mm",
    min: 0,
    hint: "0 = the drawing is the stock's top face",
  },
  {
    key: "decimals",
    label: "G-code decimals",
    type: "select",
    options: [
      ["3", "3"],
      ["4", "4"],
      ["2", "2"],
    ],
  },
  {
    key: "post_kind",
    label: "G-code for",
    type: "select",
    options: [
      ["Grbl", "GRBL, any sender (M0 tool changes)"],
      ["StoneSender", "GRBL for StoneSender (guided tool changes)"],
    ],
  },
  {
    key: "spin_up_secs",
    label: "Spindle spin-up pause",
    type: "number",
    unit: "s",
    min: 0,
    optional: true,
    hint: "G4 pause after each spindle start; blank or 0 = none",
  },
];

let setupForm: FormHandle | null = null;

function renderSetup() {
  const s = setup();
  const bb = geometryBBox(S.project.geometry);
  const host = h("div", { className: "form" });
  const initial: Partial<SetupValues> = s
    ? setupToValues(s)
    : {
        name: "Setup 1",
        wcs_origin: "StockTopFrontLeft",
        top_above: 0,
        decimals: 3,
        post_kind: S.project.setups[0]?.post.kind ?? "Grbl",
        spin_up_secs: S.project.setups[0]?.post.spin_up_secs ?? 0,
      };
  const margin = h("input", { type: "text", value: "5", className: "short", inputMode: "decimal", id: "stock-margin" });
  margin.setAttribute("aria-label", "Stock margin");
  const fit = () => {
    const b = geometryBBox(S.project.geometry);
    const m = Number(margin.value);
    if (!b || !(m >= 0)) return toast("Enter a margin ≥ 0 and import geometry first", "error");
    const raw = setupForm!.raw();
    const t = Number(raw.thickness);
    const stock = stockAround(b, m, t > 0 ? t : 1, Number(raw.top_above) || 0);
    setupForm!.set("size_x", String(round(stock.size.x)));
    setupForm!.set("size_y", String(round(stock.size.y)));
    setupForm!.set("min_x", String(round(stock.min_corner.x)));
    setupForm!.set("min_y", String(round(stock.min_corner.y)));
  };
  const save = () => {
    const v = setupForm!.read();
    if (!v) return;
    const vals = { ...(v as unknown as SetupValues), decimals: Number(v.decimals) };
    if (Number.isNaN(vals.spin_up_secs)) vals.spin_up_secs = 0;
    S.project.setups[s ? S.setupIndex : 0] = setupFromValues(vals, s?.operations ?? []);
    drafts.delete("setup");
    changed();
    if (!s) viewer.view("top");
    toast(s ? "Setup updated" : "Setup created");
  };
  section(
    "sec-setup",
    "Setup",
    !s && !bb ? h("p", { className: "muted", textContent: "Import geometry first." }) : null,
    s ? setupPicker() : null,
    host,
    h(
      "div",
      { className: "buttons" },
      h("span", { className: "inline" }, "Fit stock to geometry, margin ", margin, " mm"),
      button("Fit", fit, { disabled: !bb }),
    ),
    h("div", { className: "buttons" }, button(s ? "Apply setup" : "Create setup", save, { primary: !s })),
  );
  const fresh = !drafts.has("setup");
  setupForm = draftForm("setup", host, setupSpecs, initial);
  if (!s && bb && fresh) fit();
}

/** Choose, add and delete setups (each has its own stock, WCS, operations
 *  and G-code file). */
function setupPicker(): HTMLElement {
  const setups = S.project.setups;
  const sel = h("select", { id: "setup-select" });
  sel.setAttribute("aria-label", "Setup");
  setups.forEach((x, i) => sel.append(h("option", { value: String(i), textContent: x.name, selected: i === S.setupIndex })));
  sel.addEventListener("change", () => selectSetup(Number(sel.value)));
  const add = () => {
    const cur = setup()!;
    const n = setups.length + 1;
    let name = `Setup ${n}`;
    for (let k = n; setups.some((x) => x.name === name); k++) name = `Setup ${k + 1}`;
    // Same stock and WCS to start with; the user changes what differs.
    setups.push({ ...structuredClone(cur), name, operations: [] });
    S.dirty = true;
    selectSetup(setups.length - 1);
    toast(`${name} added — same stock and origin as ${cur.name}; edit them below`);
  };
  const del = () => {
    const cur = setup()!;
    const n = cur.operations.length;
    if (!confirm(`Delete setup "${cur.name}"${n ? ` and its ${n} operation(s)` : ""}?`)) return;
    setups.splice(S.setupIndex, 1);
    S.dirty = true;
    selectSetup(Math.max(0, S.setupIndex - 1));
  };
  return h(
    "div",
    { className: "buttons setup-picker" },
    h("span", { className: "inline" }, "Setup ", sel),
    button("Add setup", add, { title: "A new setup (e.g. the part flipped) with its own operations" }),
    button("Delete setup", del, { disabled: setups.length < 2 }),
  );
}

const round = (v: number) => Math.round(v * 1000) / 1000;

// -------------------------------------------------------------- machine ----

const machineSpecs: FieldSpec[] = [
  { key: "rapid_xy", label: "Rapid X / Y", type: "number", unit: "mm/min", gt: 0, hint: "GRBL $110 / $111" },
  { key: "rapid_z", label: "Rapid Z", type: "number", unit: "mm/min", gt: 0, hint: "GRBL $112" },
  {
    key: "accel_xy",
    label: "Acceleration X / Y",
    type: "number",
    unit: "mm/s²",
    min: 0,
    hint: "GRBL $120 / $121 — 0 for both X/Y and Z ignores acceleration",
  },
  { key: "accel_z", label: "Acceleration Z", type: "number", unit: "mm/s²", min: 0, hint: "GRBL $122" },
  { key: "junction_deviation", label: "Junction deviation", type: "number", unit: "mm", min: 0, hint: "GRBL $11" },
  {
    key: "tool_change_secs",
    label: "Tool change time",
    type: "number",
    unit: "s",
    min: 0,
    hint: "Allowed for each manual tool change",
  },
  { key: "travel_x", label: "Travel X", type: "number", unit: "mm", gt: 0, optional: true, hint: "Blank = job size not checked" },
  { key: "travel_y", label: "Travel Y", type: "number", unit: "mm", gt: 0, optional: true },
  { key: "travel_z", label: "Travel Z", type: "number", unit: "mm", gt: 0, optional: true },
];

/** A StoneSender profile filled into the machine form, not yet saved. */
let senderPending: SenderProfile | null = null;

function renderMachine() {
  const m = S.project.machine;
  const host = h("div", { className: "form" });
  const form = draftForm("machine", host, machineSpecs, machineToValues(m));
  const chooser = h("div", { className: "chooser" });
  const save = () => {
    const v = form.read() as unknown as MachineValues | null;
    if (!v) return;
    const pending = senderPending;
    const from = pending?.machine ? { ...pending.machine, profile: pending.name } : m;
    const next = machineFromValues(v, from);
    const err = machineCheck(next);
    if (err) return toast(err, "error");
    S.project.machine = next;
    senderPending = null;
    drafts.delete("machine");
    let msg = "Machine limits saved — generate again to update the cycle time";
    if (pending && next.profile) {
      // The job is for StoneSender: post every setup in its flavour.
      for (const st of S.project.setups) st.post = postForStoneSender(st.post, pending.spin_up_secs);
      const n = S.project.setups.length;
      const pause = pending.spin_up_secs > 0 ? `, ${pending.spin_up_secs} s spin-up pause` : "";
      if (n) msg = `Machine set from "${next.profile}"; ${n === 1 ? "the setup posts" : `all ${n} setups post`} for StoneSender${pause}`;
    }
    changed();
    toast(msg);
  };
  const use = (p: SenderProfile) => {
    if (!p.machine) return;
    const v = machineToValues(p.machine);
    for (const k of ["rapid_xy", "rapid_z", "accel_xy", "accel_z", "junction_deviation", "travel_x", "travel_y", "travel_z"] as const)
      form.set(k, String(v[k]));
    senderPending = p;
    chooser.replaceChildren();
    const tc = Number(form.raw().tool_change_secs);
    toast(
      tc >= 0 && form.raw().tool_change_secs !== ""
        ? `Filled from "${p.name}" — check the values, then save`
        : `Filled from "${p.name}" — enter a tool change time (StoneSender has none), then save`,
    );
  };
  const row = (p: SenderProfile) =>
    h(
      "div",
      { className: "chooser-row" },
      h("span", { textContent: p.name + (p.active ? " (current in StoneSender)" : "") }),
      p.machine ? button("Use", () => use(p)) : h("span", { className: "note", textContent: p.error ?? "" }),
    );
  const fromFile = async () => {
    try {
      const p = await backend.importSenderProfile();
      if (!p) return;
      if (!p.machine) return toast(p.error ?? "Not a usable StoneSender profile", "error");
      use(p);
    } catch (e) {
      toast(String(e), "error");
    }
  };
  const fileButton = button("From a file…", () => void fromFile(), {
    title: "A profile exported from StoneSender (.cncprofile.json)",
  });
  const openChooser = async () => {
    try {
      const r = await backend.stonesenderProfiles();
      chooser.replaceChildren(
        r.profiles.length
          ? h("p", { className: "note", textContent: "StoneSender profiles on this computer:" })
          : h("p", {
              className: "note",
              textContent: `No StoneSender profiles found${r.dir ? ` in ${r.dir}` : ""}. Export one from StoneSender and pick the file.`,
            }),
        ...r.profiles.map(row),
        h("div", { className: "buttons" }, fileButton, button("Cancel", () => chooser.replaceChildren())),
      );
    } catch (e) {
      toast(String(e), "error");
    }
  };
  const note = m?.profile
    ? `From StoneSender profile "${m.profile}". Used for the cycle-time estimate, simulation speed and the job-size check.`
    : m
      ? "Used for the cycle-time estimate, simulation speed and (with the travel set) the job-size check."
      : "Not set: cycle time covers cutting only. Import your StoneSender profile or copy your controller's settings — StonePath has no defaults.";
  section(
    "sec-machine",
    "Machine",
    h("p", { className: "note", textContent: note }),
    h("div", { className: "buttons" }, button("Import from StoneSender…", () => void openChooser())),
    chooser,
    host,
    h(
      "div",
      { className: "buttons" },
      button(m ? "Apply machine limits" : "Save machine limits", save),
      m
        ? button("Remove", () => {
            delete S.project.machine;
            senderPending = null;
            drafts.delete("machine");
            changed();
          })
        : null,
    ),
  );
}

// --------------------------------------------------------------- tools ----

const toolSpecs: FieldSpec[] = [
  { key: "number", label: "Tool number", type: "number", int: true, min: 1 },
  { key: "name", label: "Description", type: "text", required: true },
  {
    key: "kind",
    label: "Type",
    type: "select",
    options: [
      ["FlatEndmill", "Flat endmill"],
      ["BallEndmill", "Ball endmill"],
      ["Drill", "Drill"],
      ["VBit", "V-bit (engraving)"],
      ["Chamfer", "Chamfer mill"],
    ],
  },
  {
    key: "point_angle",
    label: "Point angle",
    type: "number",
    unit: "°",
    gt: 0,
    when: (r) => r.kind === "Drill",
  },
  {
    key: "angle",
    label: "Included angle",
    type: "number",
    unit: "°",
    gt: 0,
    when: (r) => r.kind === "VBit" || r.kind === "Chamfer",
    hint: "Full angle of the V (90° = 45° walls)",
  },
  {
    key: "tip_dia",
    label: "Tip diameter",
    type: "number",
    unit: "mm",
    min: 0,
    when: (r) => r.kind === "VBit",
    hint: "Flat at the tip; 0 for a sharp point",
  },
  { key: "diameter", label: "Diameter", type: "number", unit: "mm", gt: 0 },
  { key: "flute_length", label: "Flute length", type: "number", unit: "mm", gt: 0 },
  { key: "stickout", label: "Stickout", type: "number", unit: "mm", gt: 0, hint: "Length out of the holder" },
  { key: "rpm", label: "Spindle speed", type: "number", unit: "rpm", gt: 0 },
  { key: "cut", label: "Cutting feed", type: "number", unit: "mm/min", gt: 0 },
  { key: "plunge", label: "Plunge feed", type: "number", unit: "mm/min", gt: 0 },
  { key: "ramp", label: "Ramp feed", type: "number", unit: "mm/min", gt: 0, hint: "Helix / zigzag entries and tab ramps" },
];

function renderTools() {
  const tools = S.project.tools;
  const list = h("ul", { className: "item-list" });
  for (const t of tools) {
    list.append(
      h(
        "li",
        { dataset: { tool: String(t.id) } },
        h("span", { className: "grow", textContent: `T${t.number}  Ø${round(t.diameter)} — ${t.name}` }),
        button("Edit", () => {
          S.editingTool = t.id;
          render();
        }),
        button(
          "→ Library",
          () =>
            void openLibrary().then(() => {
              S.toLibrary = t.id;
              render();
            }),
          { title: "Store this tool and its feeds in your tool library" },
        ),
        button("Delete", () => deleteTool(t.id)),
      ),
    );
  }
  const body: (Node | null)[] = [list];
  if (S.toLibrary !== null) body.push(toLibraryEditor());
  if (S.libraryOpen) body.push(libraryPanel());
  if (S.editingTool !== null) {
    const editing = S.editingTool === "new" ? null : (tools.find((t) => t.id === S.editingTool) ?? null);
    const host = h("div", { className: "form" });
    const form = draftForm(
      `tool:${S.editingTool}`,
      host,
      toolSpecs,
      editing
        ? toolToValues(editing)
        : { number: tools.reduce((m, t) => Math.max(m, t.number), 0) + 1, name: "Flat endmill", kind: "FlatEndmill" },
    );
    const save = () => {
      const v = form.read() as unknown as ToolValues | null;
      if (!v) return;
      if (tools.some((t) => t.number === v.number && t.id !== editing?.id)) return toast(`T${v.number} already exists`, "error");
      const tool = toolFromValues(editing?.id ?? nextId(tools), v, editing ?? undefined);
      if (editing) Object.assign(editing, tool);
      else tools.push(tool);
      drafts.delete(`tool:${S.editingTool}`);
      S.editingTool = null;
      changed();
    };
    body.push(
      h(
        "div",
        { className: "editor" },
        h("h3", { textContent: editing ? `Edit T${editing.number}` : "New tool" }),
        h("p", {
          className: "note",
          textContent: "StonePath has no built-in feeds and speeds. Enter values for your machine, tool and material.",
        }),
        host,
        h(
          "div",
          { className: "buttons" },
          button(editing ? "Apply" : "Add tool", save, { primary: true }),
          button("Cancel", () => {
            drafts.delete(`tool:${S.editingTool}`);
            S.editingTool = null;
            render();
          }),
        ),
      ),
    );
  } else {
    body.push(
      h(
        "div",
        { className: "buttons" },
        button("Add tool…", () => {
          S.editingTool = "new";
          render();
        }),
        button(S.libraryOpen ? "Close library" : "Tool library…", () => {
          if (S.libraryOpen) {
            S.libraryOpen = false;
            render();
          } else void openLibrary();
        }),
      ),
    );
  }
  section("sec-tools", "Tools", ...body);
}

async function openLibrary() {
  if (!S.library)
    await busy(async () => {
      const r = await backend.loadLibrary();
      S.library = r.library;
      S.libraryPath = r.path;
    });
  if (!S.library) return;
  S.libraryOpen = true;
  render();
}

/** Persist a changed library (refused with the problems if it is invalid). */
async function saveLibrary(next: ToolLibrary) {
  await busy(async () => {
    await backend.saveLibrary(next);
    S.library = next;
    render();
  });
}

function toLibraryEditor(): HTMLElement {
  const t = S.project.tools.find((x) => x.id === S.toLibrary);
  const known = S.library ? materials(S.library) : [];
  const host = h("div", { className: "form" });
  const key = `lib:${S.toLibrary}`;
  const form = draftForm(
    key,
    host,
    [
      {
        key: "material",
        label: "Material",
        type: "text",
        required: true,
        hint: known.length ? `In the library: ${known.join(", ")}` : "e.g. MDF, 6061 aluminium",
      },
    ],
    { material: "" },
  );
  const close = () => {
    drafts.delete(key);
    S.toLibrary = null;
    render();
  };
  const save = () => {
    const v = form.read();
    if (!v || !t || !S.library) return;
    const next = addToLibrary(S.library, t, String(v.material));
    void saveLibrary(next).then(() => {
      if (S.library === next) {
        toast(`Saved T${t.number} feeds for ${String(v.material).trim()} in the library`);
        close();
      }
    });
  };
  return h(
    "div",
    { className: "editor" },
    h("h3", { textContent: t ? `Store T${t.number} in the library` : "Tool not found" }),
    h("p", {
      className: "note",
      textContent:
        "Its RPM and feeds become the preset for this material (replacing an existing preset for it on the same tool).",
    }),
    host,
    h("div", { className: "buttons" }, button("Save to library", save, { primary: true }), button("Cancel", close)),
  );
}

function libraryPanel(): HTMLElement {
  const lib = S.library!;
  const list = h("ul", { className: "item-list library" });
  for (const lt of lib.tools) {
    const pick = h(
      "select",
      { title: "Feeds preset" },
      ...lt.presets.map((p, i) => h("option", { value: String(i), textContent: p.material })),
    );
    const add = () => {
      const preset = lt.presets[Number(pick.value)];
      if (!preset) return toast("This tool has no presets", "error");
      const tools = S.project.tools;
      const tool = toolFromLibrary(lt, preset, nextId(tools), freeToolNumber(tools, lt.number));
      tools.push(tool);
      changed();
      toast(`Added T${tool.number} with ${preset.material} feeds${tool.number !== lt.number ? ` (T${lt.number} was taken)` : ""}`);
    };
    const del = () => {
      if (!confirm(`Remove ${lt.name} from the tool library?`)) return;
      void saveLibrary({ ...lib, tools: lib.tools.filter((x) => x.id !== lt.id) });
    };
    const presets = h(
      "ul",
      { className: "presets" },
      ...lt.presets.map((p, i) =>
        h(
          "li",
          {},
          h("span", {
            className: "grow",
            textContent: `${p.material}: S${p.feeds.rpm} · F${p.feeds.cut} · plunge ${p.feeds.plunge} · ramp ${p.feeds.ramp}${p.notes ? ` — ${p.notes}` : ""}`,
          }),
          button("×", () => {
            const next = structuredClone(lib);
            next.tools.find((x) => x.id === lt.id)!.presets.splice(i, 1);
            void saveLibrary(next);
          }),
        ),
      ),
    );
    list.append(
      h(
        "li",
        { className: "lib-tool" },
        h(
          "div",
          { className: "lib-head" },
          h("span", { className: "grow", textContent: `T${lt.number}  Ø${round(lt.diameter)} — ${lt.name}` }),
          lt.presets.length ? pick : null,
          button("Add to project", add, { disabled: !lt.presets.length }),
          button("Delete", del),
        ),
        presets,
      ),
    );
  }
  return h(
    "div",
    { className: "editor" },
    h("h3", { textContent: "Tool library" }),
    h("p", { className: "note", textContent: `Kept in ${S.libraryPath}` }),
    lib.tools.length
      ? list
      : h("p", {
          className: "muted",
          textContent: "Empty. Use “→ Library” on a project tool to store it with its feeds for a material, or import a library file.",
        }),
    h(
      "div",
      { className: "buttons" },
      button("Import…", () =>
        busy(async () => {
          const l = await backend.importLibrary();
          if (!l) return;
          await backend.saveLibrary(mergeLibraries(lib, l));
          S.library = mergeLibraries(lib, l);
          toast(`Imported ${l.tools.length} tool(s)`);
          render();
        }),
      ),
      button("Export…", () =>
        busy(async () => {
          const p = await backend.exportLibrary(lib);
          if (p) toast(`Exported ${baseName(p)}`);
        }),
      ),
    ),
  );
}

function deleteTool(id: number) {
  const users = S.project.setups.flatMap((s) => s.operations).filter((o) => o.tool_id === id);
  if (users.length) return toast(`Tool is used by: ${users.map((o) => o.name).join(", ")}`, "error");
  S.project.tools = S.project.tools.filter((t) => t.id !== id);
  changed();
}

// ---------------------------------------------------------- operations ----

const toolField = (fits: (t: Tool) => boolean = () => true): FieldSpec => ({
  key: "tool_id",
  label: "Tool",
  type: "select",
  options: S.project.tools.filter(fits).map((t) => [String(t.id), `T${t.number} Ø${round(t.diameter)} ${t.name}`]),
});

/** Engrave and 2D Chamfer cut with the tool's cone. */
const isCone = (t: Tool) => t.kind.type === "VBit" || t.kind.type === "Chamfer";

const heightFields: FieldSpec[] = [
  { key: "clearance", label: "Clearance above stock", type: "number", unit: "mm", min: 0 },
  { key: "retract", label: "Retract above stock", type: "number", unit: "mm", min: 0 },
  { key: "feed_height", label: "Feed height above stock", type: "number", unit: "mm", min: 0 },
];

const directionField: FieldSpec = {
  key: "direction",
  label: "Direction",
  type: "select",
  options: [
    ["Climb", "Climb"],
    ["Conventional", "Conventional"],
  ],
};

const leadFields: FieldSpec[] = [
  {
    key: "lead",
    label: "Lead in/out",
    type: "select",
    options: [
      ["Arc", "Tangent arc (90°)"],
      ["Line", "Tangent line"],
      ["None", "None"],
    ],
  },
  {
    key: "lead_size",
    label: "Lead radius / length",
    type: "number",
    unit: "mm",
    gt: 0,
    when: (r) => r.lead !== "None",
  },
];

const stayDownField: FieldSpec = {
  key: "stay_down_distance",
  label: "Stay down within",
  type: "number",
  unit: "mm",
  min: 0,
  hint: "Feed across at depth instead of retracting when the next entry is this close and the way is already cut. 0 = always retract.",
};

const finishingFields: FieldSpec[] = [
  { key: "finishing_passes", label: "Finishing passes", type: "number", int: true, min: 0 },
  {
    key: "finishing_stepover",
    label: "Finishing stepover",
    type: "number",
    unit: "mm",
    gt: 0,
    when: (r) => Number(r.finishing_passes) > 0,
  },
];

function contourSpecs(): FieldSpec[] {
  const tabs = (r: RawValues) => r.tabs === true;
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(),
    {
      key: "side",
      label: "Side",
      type: "select",
      options: [
        ["Outside", "Outside the profile"],
        ["Inside", "Inside the profile"],
        ["On", "On the line (tool center)"],
      ],
    },
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    ...finishingFields,
    ...leadFields,
    { key: "tabs", label: "Tabs", type: "checkbox", hint: "Leave bridges that hold the part on the deepest passes" },
    {
      key: "tab_placement",
      label: "Tab placement",
      type: "select",
      options: [
        ["Count", "Number of tabs per profile"],
        ["Spacing", "Approximate spacing"],
      ],
      when: tabs,
    },
    {
      key: "tab_count",
      label: "Tabs per profile",
      type: "number",
      int: true,
      gt: 0,
      when: (r) => tabs(r) && r.tab_placement === "Count",
    },
    {
      key: "tab_spacing",
      label: "Tab spacing",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => tabs(r) && r.tab_placement === "Spacing",
    },
    {
      key: "tab_width",
      label: "Tab width",
      type: "number",
      unit: "mm",
      gt: 0,
      when: tabs,
      hint: "Narrowest width of the bridge; the raised section is this plus the tool diameter.",
    },
    { key: "tab_height", label: "Tab height", type: "number", unit: "mm", gt: 0, when: tabs, hint: "Above the floor" },
    {
      key: "tab_shape",
      label: "Tab shape",
      type: "select",
      options: [
        ["Rectangular", "Rectangular (step up and down)"],
        ["Triangular", "Triangular (ramp up and down)"],
      ],
      when: tabs,
    },
    stayDownField,
    ...heightFields,
  ];
}

function pocketSpecs(): FieldSpec[] {
  const ramps = (r: RawValues) => r.ramp !== "Plunge";
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(),
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "max_stepdown", label: "Max stepdown", type: "number", unit: "mm", gt: 0 },
    { key: "stepover", label: "Stepover", type: "number", unit: "mm", gt: 0, hint: "At most the tool diameter" },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    {
      key: "rest_machining",
      label: "Rest machining",
      type: "checkbox",
      hint: "Only clear what the pockets before this one in the setup (larger tools) could not reach, e.g. corners",
    },
    ...finishingFields,
    {
      key: "ramp",
      label: "Entry",
      type: "select",
      options: [
        ["Helix", "Helix (falls back to zigzag, then plunge)"],
        ["Zigzag", "Zigzag (falls back to plunge)"],
        ["Plunge", "Plunge"],
      ],
    },
    {
      key: "ramp_size",
      label: "Helix diameter / zigzag length",
      type: "number",
      unit: "mm",
      gt: 0,
      when: ramps,
      hint: "Of the tool center path",
    },
    { key: "ramp_angle", label: "Ramp angle", type: "number", unit: "°", gt: 0, when: ramps },
    {
      key: "min_ramp_dia",
      label: "Smallest ramp",
      type: "number",
      unit: "mm",
      gt: 0,
      when: ramps,
      hint: "Helix diameter / zigzag length below which the next fallback is used",
    },
    stayDownField,
    ...leadFields.map((f) => (f.key === "lead" ? { ...f, label: "Finishing lead in/out" } : f)),
    ...heightFields,
  ];
}

function drillSpecs(): FieldSpec[] {
  const pecks = (r: RawValues) => r.cycle !== "Simple";
  const filter = (r: RawValues) => r.use_filter === true;
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(),
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0, hint: "Tool tip depth" },
    {
      key: "cycle",
      label: "Cycle",
      type: "select",
      options: [
        ["Simple", "Simple (one plunge)"],
        ["Peck", "Peck (full retract)"],
        ["ChipBreak", "Chip break (short retract)"],
      ],
    },
    { key: "q", label: "Peck depth", type: "number", unit: "mm", gt: 0, when: pecks },
    {
      key: "chip_retract",
      label: "Chip-break retract",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.cycle === "ChipBreak",
    },
    { key: "dwell", label: "Dwell at bottom", type: "number", unit: "s", min: 0 },
    { key: "use_filter", label: "Only holes in a diameter range", type: "checkbox" },
    { key: "filter_min", label: "Min diameter", type: "number", unit: "mm", min: 0, when: filter },
    { key: "filter_max", label: "Max diameter", type: "number", unit: "mm", min: 0, when: filter },
    ...heightFields,
  ];
}

function faceSpecs(): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(),
    {
      key: "pattern",
      label: "Pattern",
      type: "select",
      options: [
        ["Raster", "Raster (zigzag lines)"],
        ["Spiral", "Spiral (rings outside-in)"],
      ],
    },
    directionField,
    {
      key: "depth",
      label: "Face down to",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "Below the drawing top; 0 = the drawing top",
    },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    { key: "stepover", label: "Stepover", type: "number", unit: "mm", gt: 0, hint: "At most the tool diameter" },
    {
      key: "overhang",
      label: "Overhang",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "How far the tool center goes past the stock edge; at least the tool radius clears the edges",
    },
    { key: "angle", label: "Raster angle", type: "number", unit: "°", when: (r) => r.pattern === "Raster" },
    ...heightFields,
  ];
}

function boreSpecs(): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField((t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill"),
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    {
      key: "pitch",
      label: "Helix pitch",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Z drop per revolution; at most the flute length",
    },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "finishing_pass", label: "Finishing pass", type: "checkbox", hint: "A last ring at full depth" },
    {
      key: "finishing_stepover",
      label: "Finishing stepover",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.finishing_pass === true,
    },
    ...heightFields,
  ];
}

/** Slot and Trace: tool center on the line. */
function pathSpecs(): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(),
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    ...heightFields,
  ];
}

function engraveSpecs(): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(isCone),
    {
      key: "target",
      label: "Size by",
      type: "select",
      options: [
        ["Width", "Width at the surface"],
        ["Depth", "Depth"],
      ],
    },
    {
      key: "width",
      label: "Cut width",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.target === "Width",
      hint: "The depth follows from the V angle and tip",
    },
    {
      key: "engrave_depth",
      label: "Depth below drawing",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.target === "Depth",
    },
    { key: "multiple_depths", label: "Multiple depths", type: "checkbox" },
    {
      key: "max_stepdown",
      label: "Max stepdown",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => r.multiple_depths === true,
    },
    ...heightFields,
  ];
}

function chamferSpecs(): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField(isCone),
    directionField,
    {
      key: "chamfer_width",
      label: "Chamfer width",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Measured across the top; the depth follows from the tool angle",
    },
    {
      key: "tip_offset",
      label: "Tip offset",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "Extra depth so the tip runs below the chamfer's lower edge (0 = tip on the edge)",
    },
    ...heightFields,
  ];
}

function adaptiveSpecs(): FieldSpec[] {
  return [
    { key: "name", label: "Name", type: "text", required: true },
    toolField((t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill"),
    directionField,
    { key: "depth", label: "Depth below drawing", type: "number", unit: "mm", gt: 0 },
    { key: "max_stepdown", label: "Max stepdown", type: "number", unit: "mm", gt: 0 },
    {
      key: "optimal_load",
      label: "Optimal load",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Radial engagement to hold (less than the tool diameter); from your tool maker's data",
    },
    {
      key: "min_cutting_radius",
      label: "Min cutting radius",
      type: "number",
      unit: "mm",
      min: 0,
      hint: "Tightest turn into the material (0 = any)",
    },
    { key: "stock_to_leave_wall", label: "Wall stock to leave", type: "number", unit: "mm", min: 0 },
    { key: "stock_to_leave_floor", label: "Floor stock to leave", type: "number", unit: "mm", min: 0 },
    {
      key: "helix_dia",
      label: "Helix diameter",
      type: "number",
      unit: "mm",
      gt: 0,
      hint: "Largest entry helix (tool center path); smaller where there is less room",
    },
    { key: "helix_angle", label: "Helix angle", type: "number", unit: "°", gt: 0, hint: "From horizontal, under 90" },
    stayDownField,
    ...heightFields,
  ];
}

type EditableType =
  | "Adaptive2D"
  | "Contour2D"
  | "Pocket2D"
  | "Drill"
  | "Face"
  | "Bore"
  | "Slot"
  | "Trace"
  | "Engrave"
  | "Chamfer2D";

interface OpKind {
  title: string;
  specs(): FieldSpec[];
  initial(n: number, tool_id: number, refs: number[]): object;
  toValues(op: Operation): object;
  build(v: Values, refs: number[], base?: Operation): Operation;
  limits(op: Operation): string[];
  /** Note shown above the form about which geometry the op uses. */
  geometry: "profiles" | "circles" | "none";
  /** What to click in the view, for the geometry note. */
  pick?: string;
  /** Extra line for the geometry note. */
  note?: string;
  /** Tools this op can use (all if absent), and what to say if none can. */
  tools?: { fits(t: Tool): boolean; missing: string };
  check?(v: Values): string | null;
}

function stepoverCheck(v: Values): string | null {
  const t = S.project.tools.find((x) => x.id === v.tool_id);
  return t && Number(v.stepover) > t.diameter ? `Stepover must be at most the tool diameter (${round(t.diameter)} mm)` : null;
}

const OP_KINDS: Record<EditableType, OpKind> = {
  Adaptive2D: {
    title: "2D Adaptive",
    specs: adaptiveSpecs,
    initial: (n, tool) => defaultAdaptiveValues(`Adaptive ${n}`, tool),
    toValues: (op) => adaptiveToValues(op as AdaptiveOp),
    build: (v, refs, base) => adaptiveFromValues(v as unknown as AdaptiveValues, refs, base as AdaptiveOp | undefined),
    limits: (op) => adaptiveFormLimitations(op as AdaptiveOp),
    geometry: "profiles",
    pick: "closed outlines (inner ones are islands)",
    note: "Holds the load at every point; enters by helix, then a last pass along the walls.",
    tools: {
      fits: (t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill",
      missing: "2D Adaptive needs an endmill — add one first",
    },
    check: (v) => {
      const t = S.project.tools.find((x) => x.id === v.tool_id);
      if (t && Number(v.optimal_load) >= t.diameter)
        return `Optimal load must be less than the tool diameter (${round(t.diameter)} mm)`;
      return Number(v.helix_angle) >= 90 ? "Helix angle must be under 90°" : null;
    },
  },
  Contour2D: {
    title: "2D Contour",
    specs: contourSpecs,
    initial: (n, tool, refs) => defaultContourValues(`Contour ${n}`, tool, suggestedSide(refs)),
    toValues: (op) => contourToValues(op as ContourOp),
    build: (v, refs, base) => contourFromValues(v as unknown as ContourValues, refs, base as ContourOp | undefined),
    limits: (op) => contourFormLimitations(op as ContourOp),
    geometry: "profiles",
  },
  Pocket2D: {
    title: "2D Pocket",
    specs: pocketSpecs,
    initial: (n, tool) => defaultPocketValues(`Pocket ${n}`, tool),
    toValues: (op) => pocketToValues(op as PocketOp),
    build: (v, refs, base) => pocketFromValues(v as unknown as PocketValues, refs, base as PocketOp | undefined),
    limits: (op) => pocketFormLimitations(op as PocketOp),
    geometry: "profiles",
    check: stepoverCheck,
  },
  Drill: {
    title: "Drill",
    specs: drillSpecs,
    initial: (n, tool) => defaultDrillValues(`Drill ${n}`, tool),
    toValues: (op) => drillToValues(op as DrillOp),
    build: (v, refs, base) => drillFromValues(v as unknown as DrillValues, refs, base as DrillOp | undefined),
    limits: (op) => drillFormLimitations(op as DrillOp),
    geometry: "circles",
    check: (v) =>
      v.use_filter === true && Number(v.filter_min) > Number(v.filter_max) ? "Min diameter is above max diameter" : null,
  },
  Face: {
    title: "Face",
    specs: faceSpecs,
    initial: (n, tool) => defaultFaceValues(`Face ${n}`, tool),
    toValues: (op) => faceToValues(op as FaceOp),
    build: (v, _refs, base) => faceFromValues(v as unknown as FaceValues, base as FaceOp | undefined),
    limits: (op) => faceFormLimitations(op as FaceOp),
    geometry: "none",
    check: stepoverCheck,
  },
  Bore: {
    title: "Bore",
    specs: boreSpecs,
    initial: (n, tool) => defaultBoreValues(`Bore ${n}`, tool),
    toValues: (op) => boreToValues(op as BoreOp),
    build: (v, refs, base) => boreFromValues(v as unknown as BoreValues, refs, base as BoreOp | undefined),
    limits: m5FormLimitations,
    geometry: "circles",
    pick: "circles to bore",
    note: "Helical ramp down the hole, then a ring at full depth.",
    tools: {
      fits: (t) => t.kind.type === "FlatEndmill" || t.kind.type === "BallEndmill",
      missing: "Bore needs an endmill — add one first",
    },
    check: (v) => {
      const t = S.project.tools.find((x) => x.id === v.tool_id);
      return t && Number(v.pitch) > t.flute_length
        ? `Pitch must be at most the flute length (${round(t.flute_length)} mm)`
        : null;
    },
  },
  Slot: {
    title: "Slot",
    specs: pathSpecs,
    initial: (n, tool) => defaultPathValues(`Slot ${n}`, tool),
    toValues: (op) => pathToValues(op as SlotOp),
    build: (v, refs, base) => slotFromValues(v as unknown as PathValues, refs, base as SlotOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "slot outlines (as wide as the tool) or center lines",
    note: "Full-width cut along the slot's center line.",
  },
  Trace: {
    title: "Trace",
    specs: pathSpecs,
    initial: (n, tool) => defaultPathValues(`Trace ${n}`, tool),
    toValues: (op) => pathToValues(op as TraceOp),
    build: (v, refs, base) => traceFromValues(v as unknown as PathValues, refs, base as TraceOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "lines or outlines",
    note: "Tool center follows the geometry exactly (no offset).",
  },
  Engrave: {
    title: "Engrave",
    specs: engraveSpecs,
    initial: (n, tool) => defaultEngraveValues(`Engrave ${n}`, tool),
    toValues: (op) => engraveToValues(op as EngraveOp),
    build: (v, refs, base) => engraveFromValues(v as unknown as EngraveValues, refs, base as EngraveOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "lines or outlines",
    note: "V-bit on the geometry; the cut is as wide as the V at the surface.",
    tools: { fits: isCone, missing: "Engraving needs a V-bit or chamfer mill — add one first" },
  },
  Chamfer2D: {
    title: "2D Chamfer",
    specs: chamferSpecs,
    initial: (n, tool) => defaultChamferValues(`Chamfer ${n}`, tool),
    toValues: (op) => chamferToValues(op as ChamferOp),
    build: (v, refs, base) => chamferFromValues(v as unknown as ChamferValues, refs, base as ChamferOp | undefined),
    limits: m5FormLimitations,
    geometry: "profiles",
    pick: "closed outlines",
    note: "Outside outer outlines, inside holes (decided by nesting).",
    tools: { fits: isCone, missing: "2D Chamfer needs a chamfer mill or V-bit — add one first" },
  },
};

const isEditable = (t: Operation["type"]): t is EditableType => t in OP_KINDS;

/** A profile counts as a hole if a different closed profile encloses its bbox. */
function looksLikeHole(p: Profile, all: Profile[]): boolean {
  const b = profileBBox(p);
  return all.some((q) => {
    if (q.id === p.id || !isClosed(q)) return false;
    const c = profileBBox(q);
    return c.min.x < b.min.x && c.min.y < b.min.y && c.max.x > b.max.x && c.max.y > b.max.y;
  });
}

function suggestedSide(refs: number[]): ContourSide {
  const ps = refs.map((id) => S.project.geometry.find((p) => p.id === id)).filter((p): p is Profile => !!p);
  if (ps.some((p) => !isClosed(p))) return "On";
  if (ps.length && ps.every((p) => looksLikeHole(p, S.project.geometry))) return "Inside";
  return "Outside";
}

function crossCheckHeights(v: Values): string | null {
  const [c, r, f] = [Number(v.clearance), Number(v.retract), Number(v.feed_height)];
  if (!(c >= r && r >= f)) return "Heights must satisfy clearance ≥ retract ≥ feed height";
  if (!S.project.tools.some((t) => t.id === v.tool_id)) return "Choose a tool";
  return null;
}

function renderOps() {
  const s = setup();
  if (!s) {
    section("sec-ops", "Operations", h("p", { className: "muted", textContent: "Create a setup first." }));
    return;
  }
  const ops = s.operations;
  const list = h("ul", { className: "item-list ops" });
  ops.forEach((op, i) => {
    const en = h("input", { type: "checkbox", checked: op.enabled, title: "Enabled" });
    en.addEventListener("change", () => {
      op.enabled = en.checked;
      changed();
    });
    const tool = S.project.tools.find((t) => t.id === op.tool_id);
    const row = h(
      "li",
      { dataset: { op: String(i) }, className: S.activeOp === i ? "active" : "" },
      en,
      h("span", {
        className: "grow clickable",
        textContent: `${op.name} — ${opTypeName(op)}${"side" in op ? ` ${String(op.side).toLowerCase()}` : ""}, T${tool?.number ?? "?"}, ${op.geometry_refs.length} profile(s)`,
      }),
      button("↑", () => moveOp(i, -1), { disabled: i === 0, title: "Move up" }),
      button("↓", () => moveOp(i, 1), { disabled: i === ops.length - 1, title: "Move down" }),
      isEditable(op.type)
        ? button("Edit", () => {
            S.editingOp = i;
            S.editRefs = [...op.geometry_refs];
            S.activeOp = i;
            render();
          })
        : null,
      button("Delete", () => {
        if (!confirm(`Delete operation "${op.name}"?`)) return;
        ops.splice(i, 1);
        dropOpDrafts();
        if (S.editingOp !== null && S.editingOp !== "new") S.editingOp = null;
        S.activeOp = null;
        changed();
      }),
    );
    row.querySelector(".clickable")!.addEventListener("click", () => {
      S.activeOp = i;
      S.selection = new Set(op.geometry_refs);
      render();
    });
    list.append(row);
  });

  const body: (Node | null)[] = [list];
  const add = (type: EditableType, label: string) =>
    button(
      label,
      () => {
        if (!S.project.tools.length) return toast("Add a tool first", "error");
        const need = OP_KINDS[type].tools;
        if (need && !S.project.tools.some(need.fits)) return toast(need.missing, "error");
        S.editingOp = "new";
        S.newOpType = type;
        S.editRefs = type === "Face" ? [] : [...S.selection];
        render();
      },
      { primary: ops.length === 0 && type === "Contour2D" },
    );
  if (S.editingOp !== null) body.push(opEditor(ops));
  else
    body.push(
      h(
        "div",
        { className: "buttons" },
        add("Face", "Add Face…"),
        add("Pocket2D", "Add Pocket…"),
        add("Adaptive2D", "Add 2D Adaptive…"),
        add("Drill", "Add Drill…"),
        add("Contour2D", "Add 2D Contour…"),
        add("Bore", "Add Bore…"),
        add("Slot", "Add Slot…"),
        add("Trace", "Add Trace…"),
        add("Engrave", "Add Engrave…"),
        add("Chamfer2D", "Add 2D Chamfer…"),
      ),
    );
  section("sec-ops", "Operations", ...body);
}

function opDraftKey(): string {
  return S.editingOp === "new" ? `op:new:${S.newOpType}` : `op:${S.editingOp}`;
}

function geometryNote(kind: OpKind, refs: number[]): HTMLElement {
  if (kind.geometry === "none")
    return h("p", { className: "note", textContent: "Geometry: none needed — faces the stock outline." });
  const what = kind.pick ?? (kind.geometry === "circles" ? "circles to drill" : "outlines");
  return h(
    "p",
    { className: refs.length ? "note" : "note warn" },
    refs.length
      ? `Geometry: ${refs.map((r) => `#${r}`).join(", ")} — click ${what} in the view to change.`
      : `Geometry: none — click ${what} in the view (Shift/Ctrl adds).`,
    kind.note ? h("br") : null,
    kind.note ?? null,
  );
}

function opEditor(ops: Operation[]): HTMLElement {
  const editing = S.editingOp === "new" ? null : ops[S.editingOp!];
  const type = editing && isEditable(editing.type) ? editing.type : S.newOpType;
  const kind = OP_KINDS[type];
  const host = h("div", { className: "form" });
  const n = ops.length + 1;
  const firstTool = S.project.tools.find(kind.tools?.fits ?? (() => true));
  const initial = editing ? kind.toValues(editing) : kind.initial(n, firstTool?.id ?? 0, S.editRefs);
  const key = opDraftKey();
  const form = draftForm(key, host, kind.specs(), initial);
  const refs = S.editRefs;
  const limits = editing ? kind.limits(editing) : [];
  const save = () => {
    const v = form.read();
    if (!v) return;
    const vals: Values = { ...v, tool_id: Number(v.tool_id) };
    const err = crossCheckHeights(vals) ?? kind.check?.(vals) ?? null;
    if (err) return toast(err, "error");
    if (kind.geometry !== "none" && !refs.length)
      return toast("Select at least one profile (click it in the view)", "error");
    const op = kind.build(vals, refs, editing ?? undefined);
    if (editing) ops[S.editingOp as number] = op;
    else ops.push(op);
    S.activeOp = editing ? (S.editingOp as number) : ops.length - 1;
    S.selection = new Set(refs);
    drafts.delete(key);
    S.editingOp = null;
    changed();
  };
  return h(
    "div",
    { className: "editor" },
    h("h3", { textContent: editing ? `Edit ${editing.name}` : `New ${kind.title}` }),
    geometryNote(kind, refs),
    limits.length ? h("p", { className: "note warn", textContent: `Saving from this form will reset: ${limits.join("; ")}.` }) : null,
    host,
    h(
      "div",
      { className: "buttons" },
      button(editing ? "Apply" : "Add operation", save, { primary: true }),
      button("Cancel", () => {
        drafts.delete(key);
        S.editingOp = null;
        render();
      }),
    ),
  );
}

/** Op drafts are keyed by index; drop them when indices shift. */
function dropOpDrafts() {
  for (const k of [...drafts.keys()]) if (k.startsWith("op:")) drafts.delete(k);
}

function moveOp(i: number, d: number) {
  dropOpDrafts();
  if (S.editingOp !== "new") S.editingOp = null;
  const ops = setup()!.operations;
  const [op] = ops.splice(i, 1);
  ops.splice(i + d, 0, op);
  S.activeOp = i + d;
  changed();
}

// ------------------------------------------------------------ generate ----

async function generate() {
  await busy(async () => {
    const r = await backend.generate(S.project, S.setupIndex);
    S.generated = r;
    S.stale = false;
    viewer.setToolpaths(r.paths);
    render();
    if (!r.gcode) toast("Validation found errors — export is blocked until they are fixed", "error");
  });
}

function renderGenerate() {
  const s = setup();
  const g = S.generated;
  useShell.getState().setOutput({
    gcode: g?.gcode ?? null,
    issues: g?.issues ?? [],
    stale: S.stale,
    generated: !!g,
  });
  const enabled = s?.operations.filter((o) => o.enabled).length ?? 0;
  const body: (Node | null)[] = [
    h(
      "div",
      { className: "buttons" },
      button("Generate toolpaths", generate, { primary: true, disabled: !s || enabled === 0 }),
      button("Export G-code…", exportNc, {
        disabled: !g?.gcode || S.stale,
        title: S.stale ? "Generate again first" : g && !g.gcode ? "Fix the errors first" : "",
      }),
      button(S.sim ? "Restart simulation" : "Simulate", startSim, {
        disabled: !s || enabled === 0,
        title: "Remove stock along the toolpaths and play it back",
      }),
    ),
  ];
  if (!s) body.push(h("p", { className: "muted", textContent: "Create a setup and an operation first." }));
  if (g) {
    const errors = g.issues.filter((i) => i.severity === "Error").length;
    const warns = g.issues.length - errors;
    body.push(
      h("p", {
        className: `status ${errors ? "bad" : "good"}`,
        textContent: errors
          ? `${errors} error(s), ${warns} warning(s) — G-code blocked.`
          : `OK — ${g.paths.length} toolpath(s), ${g.gcode!.split("\n").length - 1} lines of G-code${warns ? `, ${warns} warning(s)` : ""}.`,
      }),
    );
    if (S.stale) body.push(h("p", { className: "note warn", textContent: "The project changed since this was generated." }));
    const e = g.estimate;
    body.push(
      h(
        "details",
        { className: "estimate" },
        h("summary", { textContent: estimateSummary(e) }),
        h(
          "ul",
          {},
          ...e.ops.map((o) => h("li", { textContent: `${o.op_name}: ${fmtDuration(o.secs)}` })),
          e.dwell_secs ? h("li", { textContent: `Dwells: ${fmtDuration(e.dwell_secs)}` }) : null,
          e.rapid_known && e.tool_changes
            ? h("li", { textContent: `Tool changes: ${e.tool_changes} × ${round(e.tool_change_secs / e.tool_changes)} s` })
            : null,
          h("li", {
            className: "muted",
            textContent: `Path: ${round(e.cut_length / 1000)} m cutting, ${round(e.rapid_length / 1000)} m rapid. Per-op times include their rapids${e.rapid_known ? "" : " (unknown)"}.`,
          }),
        ),
      ),
    );
    if (g.issues.length)
      body.push(
        h(
          "ul",
          { className: "issues" },
          ...g.issues.map((i) =>
            h(
              "li",
              { className: i.severity.toLowerCase() },
              h("b", { textContent: `${i.severity}: ` }),
              `[${i.op}]${i.move_index !== null ? ` move ${i.move_index}` : ""} ${i.message}`,
            ),
          ),
        ),
      );
  }
  section("sec-generate", "Generate & export", ...body);
}

async function exportNc() {
  const g = S.generated;
  if (!g?.gcode || S.stale) return;
  const stem = S.path ? baseName(S.path).replace(/\.stonepath\.json$|\.json$/i, "") : "part";
  // One file per setup: name it after the setup when there are several.
  const s = setup();
  const base =
    S.project.setups.length > 1 && s ? `${stem}-${s.name.replace(/[^\w.-]+/g, "_")}` : stem;
  await busy(async () => {
    const p = await backend.exportNc(g.gcode!, `${base}.nc`);
    if (p) toast(`Exported ${baseName(p)}`);
  });
}

// ---------------------------------------------------------- simulation ----

const SPEEDS = [1, 5, 20, 50, 200, 1000];
let simSeeking = false;
let simLast = 0;
let simBar: { slider: HTMLInputElement; time: HTMLElement; op: HTMLElement } | null = null;

async function startSim() {
  stopSim();
  await busy(async () => {
    const info = await backend.simStart(S.project, S.setupIndex);
    S.sim = { info, t: 0, target: 0, playing: false, speed: 50, path: 0 };
    viewer.setSim(info);
    render();
    viewer.view("iso");
  });
  await simSeekNow();
}

function stopSim() {
  if (!S.sim) return;
  S.sim = null;
  viewer.setSim(null);
}

/** Bring the view to `S.sim.target`, catching up with later targets. */
async function simSeekNow() {
  const s = S.sim;
  if (!s || simSeeking) return;
  simSeeking = true;
  try {
    for (;;) {
      const want = s.target;
      const f = await backend.simSeek(want);
      if (S.sim !== s) return;
      if (f.patch) viewer.applyPatch(f.patch.rect, decodeHeights(f.patch.z));
      s.t = f.t;
      s.path = f.path;
      viewer.setToolMarker(f.pos, S.project.tools.find((t) => t.id === f.tool_id) ?? null);
      viewer.render();
      updateSimBar();
      if (s.target === want) break;
    }
  } catch (e) {
    toast(errText(e), "error");
    stopSim();
    render();
  } finally {
    simSeeking = false;
  }
}

function simTick(ts: number) {
  const s = S.sim;
  if (!s?.playing) return;
  const dt = simLast ? (ts - simLast) / 1000 : 0;
  simLast = ts;
  s.target = Math.min(s.info.duration, s.target + dt * s.speed);
  if (s.target >= s.info.duration) {
    s.playing = false;
    renderSimBar();
  }
  void simSeekNow();
  if (s.playing) requestAnimationFrame(simTick);
}

function togglePlay() {
  const s = S.sim;
  if (!s) return;
  s.playing = !s.playing;
  if (s.playing && s.target >= s.info.duration) s.target = 0;
  simLast = 0;
  if (s.playing) requestAnimationFrame(simTick);
  renderSimBar();
}

function seekTo(t: number) {
  const s = S.sim;
  if (!s) return;
  s.target = Math.min(Math.max(t, 0), s.info.duration);
  void simSeekNow();
}

function renderSimBar() {
  const bar = $("sim-bar");
  const s = S.sim;
  bar.hidden = !s;
  if (!s) {
    bar.replaceChildren();
    simBar = null;
    return;
  }
  const slider = h("input", { type: "range", min: "0", max: String(s.info.duration), step: "any", className: "grow" });
  slider.value = String(s.target);
  slider.setAttribute("aria-label", "Simulation time");
  slider.addEventListener("input", () => {
    s.playing = false;
    seekTo(Number(slider.value));
  });
  const speed = h(
    "select",
    { title: "Playback speed" },
    ...SPEEDS.map((v) => h("option", { value: String(v), textContent: `${v}×`, selected: v === s.speed })),
  );
  speed.addEventListener("change", () => (s.speed = Number(speed.value)));
  const time = h("span", { className: "sim-time" });
  const op = h("span", { className: "sim-op" });
  bar.replaceChildren(
    button(s.playing ? "Pause" : "Play", togglePlay, { primary: true }),
    button("⏮", () => seekTo(0), { title: "Back to start" }),
    button("⏭", () => seekTo(s.info.duration), { title: "Jump to the end (finished part)" }),
    slider,
    time,
    speed,
    op,
    button("Close", () => {
      stopSim();
      render();
    }),
  );
  simBar = { slider, time, op };
  updateSimBar();
}

function updateSimBar() {
  const s = S.sim;
  if (!s || !simBar) return;
  if (document.activeElement !== simBar.slider) simBar.slider.value = String(s.t);
  simBar.time.textContent = `${fmtDuration(s.t)} / ${fmtDuration(s.info.duration)}`;
  simBar.op.textContent = s.info.ops[s.path] ?? "";
}

// ------------------------------------------------------------- toolbar ----

function renderToolbar() {
  const bar = $("view-toolbar");
  bar.replaceChildren(
    button("Top", () => viewer.view("top")),
    button("Iso", () => viewer.view("iso")),
    h("span", { className: "sep" }),
    ...MOVE_KINDS.map((k) => {
      const cb = h("input", { type: "checkbox", checked: true });
      cb.addEventListener("change", () => viewer.setKindVisible(k, cb.checked));
      const sw = h("span", { className: "swatch" });
      sw.style.background = `var(--${KIND_TOKENS[k]})`;
      return h("label", { className: "legend" }, cb, sw, k);
    }),
  );
}

// ---------------------------------------------------------------- boot ----

/** Called once by the shell after it has rendered the host elements. */
export async function startLegacy() {
  backend = await createBackend();
  viewer = new Viewer($("viewer"));
  useShell.getState().setPost(() => void exportNc());
  // Colours come from the theme's CSS variables: redraw when it changes.
  useShell.subscribe((now, before) => {
    if (now.theme !== before.theme) viewer.applyTheme();
  });
  viewer.onPick = (id, additive) => {
    // Picking adds/removes by default while editing an op's geometry.
    toggleSelect(id, additive || S.editingOp !== null);
  };
  renderToolbar();
  render();
  viewer.view("top");
  window.addEventListener("beforeunload", (e) => {
    if (S.dirty) e.preventDefault();
  });
  document.body.dataset.backend = backend.kind;
  // Dev builds only: handle for inspecting state from the dev tools.
  if (import.meta.env.DEV) Object.assign(window, { __stonepath: { S, viewer } });
}

/** Show an error from starting up where the user sees messages. */
export function legacyStartFailed(e: unknown) {
  toast(errText(e), "error");
}
