// The M2–M7 panels and viewer, hosted inside the React shell (shell/Shell.tsx)
// until later steps replace them (M2 redesign, decision D48). The project
// lives in the project store (project/store.ts); every change made here is
// a store command, so it can be undone. What is left here: the drawing (DXF
// import, picking profiles), machine limits, the tool library, the
// simulation and the three.js viewport.
import { backend as getBackend, type Backend, type SenderProfile } from "./backend";
import {
  addToLibrary,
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
import { renderForm, type FieldSpec, type FormHandle, type RawValues } from "./forms";
import { MOVE_KINDS, describeProfile, nextId, wcsOrigin, type Project, type SimInfo } from "./model";
import { legacy } from "./project/bridge";
import { clone, findOp, setGeometryRefs } from "./project/commands";
import { useProject, type ProjectState } from "./project/store";
import { useShell } from "./shell/store";
import { ask, confirmDelete } from "./ui/Dialog";
import { attempt, errText, toast } from "./ui/toast";
import { KIND_TOKENS, Viewer, decodeHeights } from "./viewer";

// ----------------------------------------------------------------- state ----

interface State {
  busy: boolean;
  /** Running simulation, if any. */
  sim: SimState | null;
  /** The user's tool library, loaded when the library panel first opens. */
  library: ToolLibrary | null;
  libraryPath: string;
  libraryOpen: boolean;
  /** Project tool being stored in the library (asks for a material). */
  toLibrary: number | null;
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
  busy: false,
  sim: null,
  library: null,
  libraryPath: "",
  libraryOpen: false,
  toLibrary: null,
};

let backend: Backend;
let viewer: Viewer;

const Q = () => useProject.getState();
const P = () => Q().project;

/** One undoable project change: `fn` edits a copy. */
function edit(label: string, fn: (q: Project) => void) {
  attempt(() =>
    Q().exec(label, (p) => {
      const q = clone(p);
      fn(q);
      return q;
    }),
  );
}

/** Unsaved form input, keyed by form, so re-renders never lose what the user typed. */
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

const round = (v: number) => Math.round(v * 1000) / 1000;

// -------------------------------------------------------------- drawing ----

async function refreshGeometry() {
  viewer.setOutlines(await backend.outlines(P().geometry));
  viewer.setOutlinesVisible(!Q().outlinesHidden);
}

async function importDxf() {
  await busy(async () => {
    const assumeInch = ($("assume-units") as HTMLSelectElement).value === "inch";
    const p = P();
    const hasRefs = p.setups.some((s) => s.operations.some((o) => o.geometry_refs.length));
    if (p.geometry.length) {
      const yes = await ask({
        title: "Replace the drawing?",
        body: hasRefs ? "Operations lose their selected geometry. You can undo this with Ctrl+Z." : "You can undo this with Ctrl+Z.",
        actions: [{ label: "Replace drawing", value: true, primary: true }],
      });
      if (!yes) return;
    }
    const r = await backend.importDxf(assumeInch);
    if (!r) return;
    edit(`Import ${r.name}`, (q) => {
      q.geometry = r.result.profiles;
      if (hasRefs) for (const s of q.setups) for (const o of s.operations) o.geometry_refs = [];
    });
    Q().setImportWarnings(r.result.warnings);
    Q().setPicked([]);
    await refreshGeometry();
    viewer.view("top");
    toast(`Imported ${r.result.profiles.length} profile(s) from ${r.name}`);
  });
}

/** Profiles shown as picked: the edited operation's, or the free picks. */
function currentPicks(s: ProjectState = Q()): number[] {
  if (s.geometryEdit !== null) return findOp(s.project, s.geometryEdit)?.op.geometry_refs ?? [];
  return s.picked;
}

function setPicks(ids: number[]) {
  const s = Q();
  const id = s.geometryEdit;
  if (id !== null) {
    const op = findOp(s.project, id)?.op;
    if (op) attempt(() => s.exec(`Edit ${op.name}: geometry`, (p) => setGeometryRefs(p, id, ids)));
  } else s.setPicked(ids);
}

function toggleSelect(id: number, additive: boolean) {
  const cur = new Set(currentPicks());
  if (additive) {
    if (cur.has(id)) cur.delete(id);
    else cur.add(id);
  } else if (cur.size === 1 && cur.has(id)) {
    cur.clear();
  } else {
    cur.clear();
    cur.add(id);
  }
  setPicks([...cur].sort((a, b) => a - b));
}

// -------------------------------------------------------------- render ----

function render() {
  renderGeometry();
  renderMachine();
  renderLibrary();
  renderSimBar();
}

function section(id: string, title: string, ...body: (Node | string | null | false)[]) {
  const el = $(id);
  el.replaceChildren(h("h2", { textContent: title }), ...body.filter((b): b is Node | string => !!b));
  return el;
}

function renderGeometry() {
  const g = P().geometry;
  const picks = new Set(currentPicks());
  const ge = Q().geometryEdit;
  const editing = ge !== null ? findOp(P(), ge)?.op : undefined;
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
    const cb = h("input", { type: "checkbox", checked: picks.has(p.id) });
    cb.addEventListener("change", () => toggleSelect(p.id, true));
    list.append(
      h(
        "li",
        { dataset: { profile: String(p.id) }, className: picks.has(p.id) ? "selected" : "" },
        h("label", {}, cb, h("span", { className: "pid", textContent: `#${p.id}` }), describeProfile(p)),
        p.layer ? h("span", { className: "layer", textContent: p.layer }) : null,
      ),
    );
  }
  section(
    "sec-geometry",
    "Drawing",
    h("div", { className: "buttons" }, button("Import DXF…", () => void importDxf(), { primary: g.length === 0 }), units),
    g.length
      ? h(
          "div",
          { className: "row-actions" },
          h("span", {
            className: "muted",
            textContent: editing
              ? `${picks.size} of ${g.length} in "${editing.name}" — click outlines to add or remove`
              : `${picks.size} of ${g.length} picked — new operations use them`,
          }),
          button("All", () => setPicks(g.map((p) => p.id))),
          button("None", () => setPicks([])),
        )
      : h("p", { className: "muted", textContent: "No geometry yet. Import a DXF drawing (mm or inch)." }),
    list,
    Q().importWarnings.length
      ? h("ul", { className: "warnings" }, ...Q().importWarnings.map((w) => h("li", { textContent: w })))
      : null,
  );
}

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
  const m = P().machine;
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
    const forSender = !!(pending && next.profile);
    senderPending = null;
    drafts.delete("machine");
    // The job is for StoneSender: post every setup in its flavour.
    edit(forSender ? `Machine from StoneSender "${next.profile}"` : "Machine limits", (q) => {
      q.machine = next;
      if (forSender) for (const st of q.setups) st.post = postForStoneSender(st.post, pending!.spin_up_secs);
    });
    let msg = "Machine limits saved — generate again to update the cycle time";
    if (pending && next.profile) {
      const n = P().setups.length;
      const pause = pending.spin_up_secs > 0 ? `, ${pending.spin_up_secs} s spin-up pause` : "";
      if (n) msg = `Machine set from "${next.profile}"; ${n === 1 ? "the setup posts" : `all ${n} setups post`} for StoneSender${pause}`;
    }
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
            senderPending = null;
            drafts.delete("machine");
            edit("Remove machine limits", (q) => {
              delete q.machine;
            });
          })
        : null,
    ),
  );
}

// --------------------------------------------------------- tool library ----

function renderLibrary() {
  const body: (Node | null)[] = [];
  if (S.toLibrary !== null) body.push(toLibraryEditor());
  if (S.libraryOpen) body.push(libraryPanel());
  body.push(
    h(
      "div",
      { className: "buttons" },
      button(S.libraryOpen ? "Close library" : "Open tool library…", () => {
        if (S.libraryOpen) {
          S.libraryOpen = false;
          render();
        } else void openLibrary();
      }),
    ),
  );
  section("sec-tools", "Tool library", ...body);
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
  const t = P().tools.find((x) => x.id === S.toLibrary);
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
      const tools = P().tools;
      const tool = toolFromLibrary(lt, preset, nextId(tools), freeToolNumber(tools, lt.number));
      edit(`Add T${tool.number} from the library`, (q) => {
        q.tools.push(tool);
      });
      toast(`Added T${tool.number} with ${preset.material} feeds${tool.number !== lt.number ? ` (T${lt.number} was taken)` : ""}`);
    };
    const del = () => {
      void confirmDelete(`${lt.name} from the tool library`, "This changes your library file, not the project, and cannot be undone.").then(
        (yes) => {
          if (yes) void saveLibrary({ ...lib, tools: lib.tools.filter((x) => x.id !== lt.id) });
        },
      );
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

// ---------------------------------------------------------- simulation ----

const SPEEDS = [1, 5, 20, 50, 200, 1000];
let simSeeking = false;
let simLast = 0;
let simBar: { slider: HTMLInputElement; time: HTMLElement; op: HTMLElement } | null = null;

async function startSim() {
  const s = P().setups[Q().setupIndex];
  if (!s?.operations.some((o) => o.enabled)) return toast("Nothing to simulate: add an operation to this setup", "error");
  stopSim();
  await busy(async () => {
    const info = await backend.simStart(P(), Q().setupIndex);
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
      viewer.setToolMarker(f.pos, P().tools.find((t) => t.id === f.tool_id) ?? null);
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
    button("Simulate", () => void startSim(), { title: "Remove stock along the toolpaths of the shown setup and play it back" }),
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

function baseName(p: string): string {
  return p.split(/[\\/]/).pop() ?? p;
}

/** Keep the view and the panels in step with the project store. */
function follow() {
  useProject.subscribe((s, b) => {
    const projectChanged = s.project !== b.project;
    if (projectChanged && S.sim) {
      // The simulation shows the project as it was: drop it.
      stopSim();
      renderSimBar();
    }
    if (s.project.geometry !== b.project.geometry) void refreshGeometry();
    const setup = s.project.setups[s.setupIndex] ?? null;
    const before = b.project.setups[b.setupIndex] ?? null;
    if (setup?.stock !== before?.stock || setup?.wcs_origin !== before?.wcs_origin) {
      viewer.setStock(setup?.stock ?? null);
      viewer.setWcs(setup ? wcsOrigin(setup) : null);
    }
    if (s.output !== b.output || s.setupIndex !== b.setupIndex)
      viewer.setPaths(s.output && s.output.setup === s.setupIndex ? s.output.paths : null);
    if (s.selection !== b.selection || s.output !== b.output || s.setupIndex !== b.setupIndex)
      viewer.highlightOps(s.selection.kind === "ops" ? s.selection.ids : null);
    if (s.activeMove !== b.activeMove || s.output !== b.output) {
      const m = s.activeMove?.ref;
      viewer.highlightMove(m && m.first !== null && m.last !== null ? [m.first, m.last] : null);
    }
    if (s.outlinesHidden !== b.outlinesHidden) viewer.setOutlinesVisible(!s.outlinesHidden);
    const picks = currentPicks(s);
    if (picks !== currentPicks(b)) viewer.setSelection(picks);
    if (projectChanged || s.picked !== b.picked || s.geometryEdit !== b.geometryEdit || s.importWarnings !== b.importWarnings)
      render();
    if (s.path !== b.path || s.dirty !== b.dirty)
      backend.setTitle(`${s.path ? baseName(s.path) : "Untitled"}${s.dirty ? " *" : ""} — StonePath`);
  });
}

/** Called once by the shell after it has rendered the host elements. */
export async function startLegacy() {
  backend = await getBackend();
  viewer = new Viewer($("viewer"));
  Object.assign(legacy, {
    importDxf: () => void importDxf(),
    openLibrary: () => void openLibrary(),
    toLibrary: (id: number) =>
      void openLibrary().then(() => {
        S.toLibrary = id;
        render();
        document.getElementById("sec-tools")?.scrollIntoView({ block: "nearest" });
      }),
    startSim: () => void startSim(),
    view: (k: "top" | "iso") => viewer.view(k),
    frameMove: (m: { ref: { first: number | null; last: number | null } }) => {
      if (m.ref.first !== null && m.ref.last !== null) viewer.frameVerts(m.ref.first, m.ref.last);
    },
  });
  // Colours come from the theme's CSS variables: redraw when it changes.
  useShell.subscribe((now, before) => {
    if (now.theme !== before.theme) viewer.applyTheme();
  });
  viewer.onPick = (id, additive) => {
    // Picking adds/removes by default while editing an op's geometry.
    toggleSelect(id, additive || Q().geometryEdit !== null);
  };
  follow();
  renderToolbar();
  render();
  const s = P().setups[Q().setupIndex];
  viewer.setStock(s?.stock ?? null);
  viewer.setWcs(s ? wcsOrigin(s) : null);
  await refreshGeometry();
  viewer.view("top");
  window.addEventListener("beforeunload", (e) => {
    if (Q().dirty) e.preventDefault();
  });
  document.body.dataset.backend = backend.kind;
  // Dev builds only: handle for inspecting state from the dev tools.
  if (import.meta.env.DEV) Object.assign(window, { __stonepath: { S, viewer, store: useProject } });
}

/** Show an error from starting up where the user sees messages. */
export function legacyStartFailed(e: unknown) {
  toast(errText(e), "error");
}
