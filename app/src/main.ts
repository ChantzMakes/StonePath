import "./style.css";
import { createBackend, type Backend } from "./backend";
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
  type ContourValues,
  type GenerateResponse,
  type Profile,
  type Project,
  type SetupValues,
  type ToolValues,
} from "./model";
import { KIND_COLORS, Viewer } from "./viewer";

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
  /** Geometry refs of the op being edited. */
  editRefs: number[];
  activeOp: number | null;
  busy: boolean;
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
  editRefs: [],
  activeOp: null,
  busy: false,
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
  const b = h("button", { textContent: label, disabled: !!opts.disabled, title: opts.title ?? "" });
  if (opts.primary) b.classList.add("primary");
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
  S.dirty = true;
  if (S.generated) S.stale = true;
  render();
}

const setup = () => S.project.setups[0] ?? null;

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
  S.editingTool = S.editingOp = S.activeOp = null;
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
  renderTools();
  renderOps();
  renderGenerate();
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
  $("file-status").textContent = `${name}${S.dirty ? " •" : ""}`;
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
];

let setupForm: FormHandle | null = null;

function renderSetup() {
  const s = setup();
  const bb = geometryBBox(S.project.geometry);
  const host = h("div", { className: "form" });
  const initial: Partial<SetupValues> = s
    ? setupToValues(s)
    : { name: "Setup 1", wcs_origin: "StockTopFrontLeft", top_above: 0, decimals: 3 };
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
    S.project.setups[0] = setupFromValues(vals, s?.operations ?? []);
    drafts.delete("setup");
    changed();
    if (!s) viewer.view("top");
    toast(s ? "Setup updated" : "Setup created");
  };
  section(
    "sec-setup",
    "Setup",
    !s && !bb ? h("p", { className: "muted", textContent: "Import geometry first." }) : null,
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

const round = (v: number) => Math.round(v * 1000) / 1000;

// --------------------------------------------------------------- tools ----

const toolSpecs: FieldSpec[] = [
  { key: "number", label: "Tool number", type: "number", int: true, min: 1 },
  { key: "name", label: "Description", type: "text", required: true },
  { key: "diameter", label: "Diameter", type: "number", unit: "mm", gt: 0 },
  { key: "flute_length", label: "Flute length", type: "number", unit: "mm", gt: 0 },
  { key: "stickout", label: "Stickout", type: "number", unit: "mm", gt: 0, hint: "Length out of the holder" },
  { key: "rpm", label: "Spindle speed", type: "number", unit: "rpm", gt: 0 },
  { key: "cut", label: "Cutting feed", type: "number", unit: "mm/min", gt: 0 },
  { key: "plunge", label: "Plunge feed", type: "number", unit: "mm/min", gt: 0 },
  { key: "ramp", label: "Ramp feed", type: "number", unit: "mm/min", gt: 0, hint: "Used by ramp entries (coming in M3)" },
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
        button("Delete", () => deleteTool(t.id)),
      ),
    );
  }
  const body: (Node | null)[] = [list];
  if (S.editingTool !== null) {
    const editing = S.editingTool === "new" ? null : (tools.find((t) => t.id === S.editingTool) ?? null);
    const host = h("div", { className: "form" });
    const form = draftForm(
      `tool:${S.editingTool}`,
      host,
      toolSpecs,
      editing ? toolToValues(editing) : { number: tools.reduce((m, t) => Math.max(m, t.number), 0) + 1, name: "Flat endmill" },
    );
    const save = () => {
      const v = form.read() as unknown as ToolValues | null;
      if (!v) return;
      if (tools.some((t) => t.number === v.number && t.id !== editing?.id)) return toast(`T${v.number} already exists`, "error");
      const tool = toolFromValues(editing?.id ?? nextId(tools), v);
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
        h("h3", { textContent: editing ? `Edit T${editing.number}` : "New tool (flat endmill)" }),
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
      ),
    );
  }
  section("sec-tools", "Tools", ...body);
}

function deleteTool(id: number) {
  const users = S.project.setups.flatMap((s) => s.operations).filter((o) => o.tool_id === id);
  if (users.length) return toast(`Tool is used by: ${users.map((o) => o.name).join(", ")}`, "error");
  S.project.tools = S.project.tools.filter((t) => t.id !== id);
  changed();
}

// ---------------------------------------------------------- operations ----

function contourSpecs(): FieldSpec[] {
  const n = (k: string) => (raw: Record<string, string | boolean>) => raw[k] as string;
  return [
    { key: "name", label: "Name", type: "text", required: true },
    {
      key: "tool_id",
      label: "Tool",
      type: "select",
      options: S.project.tools.map((t) => [String(t.id), `T${t.number} Ø${round(t.diameter)} ${t.name}`]),
    },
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
    {
      key: "direction",
      label: "Direction",
      type: "select",
      options: [
        ["Climb", "Climb"],
        ["Conventional", "Conventional"],
      ],
    },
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
    { key: "finishing_passes", label: "Finishing passes", type: "number", int: true, min: 0 },
    {
      key: "finishing_stepover",
      label: "Finishing stepover",
      type: "number",
      unit: "mm",
      gt: 0,
      when: (r) => Number(n("finishing_passes")(r)) > 0,
    },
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
    { key: "clearance", label: "Clearance above stock", type: "number", unit: "mm", min: 0 },
    { key: "retract", label: "Retract above stock", type: "number", unit: "mm", min: 0 },
    { key: "feed_height", label: "Feed height above stock", type: "number", unit: "mm", min: 0 },
  ];
}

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

function crossCheckContour(v: ContourValues): string | null {
  if (!(v.clearance >= v.retract && v.retract >= v.feed_height))
    return "Heights must satisfy clearance ≥ retract ≥ feed height";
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
      op.type === "Contour2D"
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
  if (S.editingOp !== null) body.push(contourEditor(ops));
  else
    body.push(
      h(
        "div",
        { className: "buttons" },
        button(
          "Add 2D Contour…",
          () => {
            if (!S.project.tools.length) return toast("Add a tool first", "error");
            S.editingOp = "new";
            S.editRefs = [...S.selection];
            render();
          },
          { primary: ops.length === 0 },
        ),
      ),
    );
  section("sec-ops", "Operations", ...body);
}

function contourEditor(ops: Project["setups"][number]["operations"]): HTMLElement {
  const editing = S.editingOp === "new" ? null : (ops[S.editingOp!] as ContourOp);
  const host = h("div", { className: "form" });
  const side = suggestedSide(S.editRefs);
  const n = ops.length + 1;
  const initial = editing
    ? contourToValues(editing)
    : defaultContourValues(`Contour ${n}`, S.project.tools[0]?.id ?? 0, side);
  const form = draftForm(`op:${S.editingOp}`, host, contourSpecs(), initial);
  const refs = S.editRefs;
  const limits = editing ? contourFormLimitations(editing) : [];
  const save = () => {
    const v = form.read();
    if (!v) return;
    const vals = { ...(v as unknown as ContourValues), tool_id: Number((v as Values).tool_id) };
    const err = crossCheckContour(vals);
    if (err) return toast(err, "error");
    if (!refs.length) return toast("Select at least one profile (click it in the view)", "error");
    const op = contourFromValues(vals, refs, editing ?? undefined);
    if (editing) ops[S.editingOp as number] = op;
    else ops.push(op);
    S.activeOp = editing ? (S.editingOp as number) : ops.length - 1;
    S.selection = new Set(refs);
    drafts.delete(`op:${S.editingOp}`);
    S.editingOp = null;
    changed();
  };
  return h(
    "div",
    { className: "editor" },
    h("h3", { textContent: editing ? `Edit ${editing.name}` : "New 2D Contour" }),
    h(
      "p",
      { className: refs.length ? "note" : "note warn" },
      refs.length
        ? `Geometry: ${refs.map((r) => `#${r}`).join(", ")} — click outlines in the view to change.`
        : "Geometry: none — click outlines in the view (Shift/Ctrl adds).",
    ),
    limits.length ? h("p", { className: "note warn", textContent: `Saving from this form will reset: ${limits.join("; ")}.` }) : null,
    host,
    h(
      "div",
      { className: "buttons" },
      button(editing ? "Apply" : "Add operation", save, { primary: true }),
      button("Cancel", () => {
        drafts.delete(`op:${S.editingOp}`);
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
    const r = await backend.generate(S.project, 0);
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
  const base = S.path ? baseName(S.path).replace(/\.stonepath\.json$|\.json$/i, "") : "part";
  await busy(async () => {
    const p = await backend.exportNc(g.gcode!, `${base}.nc`);
    if (p) toast(`Exported ${baseName(p)}`);
  });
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
      sw.style.background = `#${KIND_COLORS[k].toString(16).padStart(6, "0")}`;
      return h("label", { className: "legend" }, cb, sw, k);
    }),
  );
}

// ---------------------------------------------------------------- boot ----

async function main() {
  backend = await createBackend();
  viewer = new Viewer($("viewer"));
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

main().catch((e) => toast(errText(e), "error"));
