// The main window (M2 redesign plan §1–2): app bar; feature tree, viewport
// and inspector side by side; collapsible bottom dock. The side panels and
// the dock resize, and their sizes are saved.
//
// The project lives in the project store (project/store.ts). The viewport
// and the geometry, machine and tool-library panels are still the M2–M7 UI
// (legacy.ts), which fills the host elements rendered here once.

import { memo, useEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from "react";
import { AppBar, Button, Lockup, Panel, Seg, Spacer, StatusBadge, Tabs } from "../ui/components";
import { DialogHost } from "../ui/Dialog";
import { GcodeView } from "../ui/GcodeView";
import { MenuHost, openMenuAt, type MenuEntry } from "../ui/Menu";
import { estimateSummary } from "../library";
import { redo, undo } from "../project/actions";
import { legacy } from "../project/bridge";
import { FeatureTree } from "../project/FeatureTree";
import { newFile, open, openRecent, recentFiles, recentSupported, save } from "../project/files";
import { cancelGenerate, generate, post } from "../project/generate";
import { Inspector } from "../project/Inspector";
import { findMove, moveOfLine } from "../project/paths";
import { freshOutput, postBlocked, projectName, useProject } from "../project/store";
import { importModel } from "../models/importer";
import { useModels } from "../models/store";
import { Viewport } from "../viewport/Viewport";
import { useShell, type Mode } from "./store";
import { checkNow, startUpdateChecks, UpdateStatus } from "./UpdateNotice";

const MODES: { value: Mode; label: string; title: string }[] = [
  { value: "model", label: "Model", title: "Import geometry" },
  { value: "setup", label: "Setup", title: "Stock, machine, tools and operations" },
  { value: "simulate", label: "Simulate", title: "Generate, simulate and check" },
];

export function Shell({ onReady }: { onReady: () => void }) {
  const { layout, mode } = useShell();
  const ready = useRef(false);
  useEffect(() => {
    if (!ready.current) {
      ready.current = true;
      onReady();
      startUpdateChecks();
    }
  }, [onReady]);
  // Keep the saved sizes valid when the window changes size.
  useEffect(() => {
    const fit = () => useShell.getState().setLayout({});
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, []);
  useEffect(() => {
    window.addEventListener("keydown", globalKeys);
    return () => window.removeEventListener("keydown", globalKeys);
  }, []);

  const style = {
    "--sp-left": `${layout.left}px`,
    "--sp-right": `${layout.right}px`,
    "--sp-dock-h": `${layout.dock}px`,
  } as CSSProperties;
  return (
    <div className={`sp-shell${layout.dockOpen ? "" : " is-dock-closed"}`} data-mode={mode} style={style}>
      <TopBar />
      <div className="sp-main">
        <div className="sp-side">
          <Panel aria-label="Project" className="sp-legacy sp-left">
            <TreePanel />
            <LeftHosts />
          </Panel>
        </div>
        <Splitter
          label="Resize the project panel"
          axis="x"
          value={layout.left}
          onChange={(left) => useShell.getState().setLayout({ left })}
        />
        <main className="sp-viewport" aria-label="Viewport">
          <ViewportHosts />
        </main>
        <Splitter
          label="Resize the inspector"
          axis="x"
          invert
          value={layout.right}
          onChange={(right) => useShell.getState().setLayout({ right })}
        />
        <div className="sp-side">
          <Panel title="Inspector" aria-label="Inspector">
            <Inspector />
          </Panel>
        </div>
      </div>
      {layout.dockOpen ? (
        <Splitter
          label="Resize the bottom dock"
          axis="y"
          invert
          value={layout.dock}
          onChange={(dock) => useShell.getState().setLayout({ dock })}
        />
      ) : (
        <div />
      )}
      <div className="sp-dock-row">
        <Dock />
      </div>
      <DialogHost />
      <MenuHost />
    </div>
  );
}

/** Window-wide shortcuts. Text fields keep their own undo. */
function globalKeys(e: globalThis.KeyboardEvent) {
  const mod = e.ctrlKey || e.metaKey;
  if (!mod || e.altKey) return;
  const t = e.target;
  const typing = t instanceof Element && !!t.closest("input, textarea, select, [contenteditable]");
  const k = e.key.toLowerCase();
  if (k === "z" && !typing) e.shiftKey ? redo() : undo();
  else if (k === "y" && !typing) redo();
  else if (k === "s") void save(e.shiftKey);
  else if (k === "o") void open();
  else if (k === "n") void newFile();
  else if (k === "g") void generate();
  else return;
  e.preventDefault();
}

function TreePanel() {
  const path = useProject((s) => s.path);
  return <FeatureTree name={projectName(path)} />;
}

function TopBar() {
  const { mode, setMode, theme, setTheme } = useShell();
  const path = useProject((s) => s.path);
  const dirty = useProject((s) => s.dirty);
  const undoTop = useProject((s) => s.undoStack.at(-1)?.label ?? null);
  const redoTop = useProject((s) => s.redoStack.at(-1)?.label ?? null);
  const blocked = useProject((s) => postBlocked(s));
  const name = projectName(path);
  // Window title, as the desktop app shows it.
  useEffect(() => {
    document.title = `${name}${dirty ? " *" : ""} — StonePath`;
  }, [name, dirty]);
  const fileMenu = async (el: HTMLElement) => {
    const recent = (await recentSupported()) ? recentFiles() : [];
    const items: MenuEntry[] = [
      { label: "New", shortcut: "Ctrl+N", onSelect: () => void newFile() },
      { label: "Open…", shortcut: "Ctrl+O", onSelect: () => void open() },
      {
        label: "Open recent",
        disabled: !recent.length,
        title: recent.length ? undefined : "No recent files (the desktop app remembers them)",
        submenu: recent.map((p) => ({ label: projectName(p), title: p, onSelect: () => void openRecent(p) })),
      },
      "separator",
      { label: "Import model…", title: "STEP, STL, 3MF or OBJ", onSelect: () => void importModel() },
      { label: "Import DXF…", onSelect: () => legacy.importDxf() },
      "separator",
      { label: "Save", shortcut: "Ctrl+S", onSelect: () => void save(false) },
      { label: "Save as…", shortcut: "Ctrl+Shift+S", onSelect: () => void save(true) },
      "separator",
      { label: "Check for updates…", onSelect: () => void checkNow() },
    ];
    openMenuAt(el, items, "File");
  };
  return (
    <AppBar>
      <Lockup />
      <Button className="ss-btn-quiet" aria-haspopup="menu" onClick={(e) => void fileMenu(e.currentTarget)}>
        File
      </Button>
      <span className="sp-appbar-name" data-dirty={dirty} title={dirty ? `${name} (unsaved changes)` : name}>
        {name}
        {dirty && <span className="sp-visually-hidden"> (unsaved changes)</span>}
      </span>
      <Button className="ss-btn-quiet" onClick={undo} disabled={!undoTop} title={undoTop ? `Undo ${undoTop} (Ctrl+Z)` : "Nothing to undo"}>
        Undo
      </Button>
      <Button className="ss-btn-quiet" onClick={redo} disabled={!redoTop} title={redoTop ? `Redo ${redoTop} (Ctrl+Y)` : "Nothing to redo"}>
        Redo
      </Button>
      <Seg label="Workspace" options={MODES} value={mode} onChange={setMode} />
      <Spacer />
      <UpdateStatus />
      <ImportProgress />
      <GenerateControls />
      <Button
        className="ss-btn-quiet"
        onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
        title="Switch between the dark and light themes"
      >
        {theme === "dark" ? "Light theme" : "Dark theme"}
      </Button>
      <Button primary onClick={() => void post()} disabled={!!blocked} title={blocked ?? "Write the G-code for this setup"}>
        Post…
      </Button>
    </AppBar>
  );
}

/** A model import the user started: its file and stage. */
function ImportProgress() {
  const job = useModels((s) => s.importing);
  if (!job) return null;
  return (
    <div className="sp-progress" role="status" aria-live="polite">
      <span className="sp-spinner" aria-hidden="true" />
      <span title={job.name}>
        Importing {job.name}: {job.stage}
      </span>
    </div>
  );
}

function GenerateControls() {
  const job = useProject((s) => s.job);
  const auto = useProject((s) => s.autoGenerate);
  const setup = useProject((s) => s.project.setups[s.setupIndex]);
  const fresh = useProject((s) => !!freshOutput(s));
  const ops = setup?.operations.filter((o) => o.enabled).length ?? 0;
  if (job) {
    const cur = useProject.getState().project.setups[job.setup]?.operations.find((o) => o.id === job.current);
    return (
      <div className="sp-progress" role="status" aria-live="polite">
        <span className="sp-spinner" aria-hidden="true" />
        <span>
          {job.cancelling ? "Cancelling…" : `Generating ${Math.min(job.done + 1, job.total)} of ${job.total}`}
          {cur && !job.cancelling ? `: ${cur.name}` : ""}
        </span>
        <progress max={job.total} value={job.done} aria-label="Generation progress" />
        <Button onClick={() => void cancelGenerate()} disabled={job.cancelling}>
          Cancel
        </Button>
      </div>
    );
  }
  return (
    <>
      <Button
        className="ss-btn-quiet"
        aria-pressed={auto}
        onClick={() => useProject.getState().setAutoGenerate(!auto)}
        title="Generate the shown setup by itself after each change"
      >
        Auto-generate: {auto ? "on" : "off"}
      </Button>
      <Button
        onClick={() => void generate()}
        disabled={!ops}
        title={!setup ? "Create a setup first" : !ops ? "No operations to generate" : `Generate ${setup.name} (Ctrl+G)`}
      >
        {fresh ? "Generate" : "Generate…"}
      </Button>
    </>
  );
}

// The legacy UI owns these elements' children; memo keeps React away from them.

const LeftHosts = memo(function LeftHosts() {
  return (
    <>
      <section id="sec-geometry" />
      <section id="sec-machine" />
      <section id="sec-tools" />
    </>
  );
});

const ViewportHosts = memo(function ViewportHosts() {
  return (
    <>
      <Viewport />
      <div id="sim-bar" hidden />
      <div id="toast" role="status" aria-live="polite" />
    </>
  );
});

// ------------------------------------------------------------------ dock ----

type DockTab = "messages" | "gcode";

function Dock() {
  const { layout, setLayout } = useShell();
  const [tab, setTab] = useState<DockTab>("messages");
  const n = useProject((s) => s.output?.issues.length ?? 0);
  return (
    <section className={`ss-dock${layout.dockOpen ? "" : " is-collapsed"}`} aria-label="Bottom dock">
      <div className="ss-dock-head">
        <Tabs
          id="dock"
          label="Bottom dock"
          value={tab}
          onChange={(t) => {
            setTab(t);
            if (!layout.dockOpen) setLayout({ dockOpen: true });
          }}
          tabs={[
            { value: "messages", label: n ? `Messages (${n})` : "Messages" },
            { value: "gcode", label: "G-code" },
          ]}
        />
        <Button
          className="ss-btn-quiet"
          aria-expanded={layout.dockOpen}
          aria-controls="dock-panel"
          onClick={() => setLayout({ dockOpen: !layout.dockOpen })}
        >
          {layout.dockOpen ? "Hide dock" : "Show dock"}
        </Button>
      </div>
      {layout.dockOpen && (
        <div
          className="ss-dock-body"
          id="dock-panel"
          role="tabpanel"
          aria-labelledby={`dock-${tab}`}
          style={tab === "gcode" ? { padding: 0 } : undefined}
        >
          {tab === "messages" ? <Messages /> : <GcodeTab />}
        </div>
      )}
    </section>
  );
}

/** Select an operation and highlight (and frame) one of its moves. */
function showMove(opId: number, move: number | null, line: number | null) {
  const s = useProject.getState();
  s.select({ kind: "ops", ids: [opId] });
  const paths = s.output?.paths;
  const ref = paths && move !== null ? findMove(paths, opId, move) : null;
  if (ref) {
    const m = { ref, line, frame: (s.activeMove?.frame ?? 0) + 1 };
    s.setActiveMove(m);
    legacy.frameMove(m);
  }
}

function Messages() {
  const o = useProject((s) => s.output);
  const fresh = useProject((s) => !!freshOutput(s, s.output?.setup));
  const setupName = useProject((s) => (s.output ? s.project.setups[s.output.setup]?.name : null));
  if (!o) return <p className="sp-note">No messages yet. Generate toolpaths to check the setup.</p>;
  return (
    <>
      <p className="sp-note">
        {setupName}
        {o.estimate ? ` — ${estimateSummary(o.estimate)}` : ""}
      </p>
      {!fresh && <p className="sp-note">The project changed since these were generated. Generate again to update them.</p>}
      {o.issues.length === 0 ? (
        <p className="sp-note">No problems found.</p>
      ) : (
        <ul className="sp-messages">
          {o.issues.map((m, i) => (
            <li key={i}>
              <StatusBadge status={m.severity === "Error" ? "alarm" : "hold"}>{m.severity}</StatusBadge>
              {m.op_id !== null ? (
                <Button
                  className="ss-btn-quiet sp-msg-op"
                  onClick={() => showMove(m.op_id!, m.move_index, null)}
                  title={m.move_index !== null ? `Select ${m.op} and show move ${m.move_index}` : `Select ${m.op}`}
                >
                  {m.op}
                </Button>
              ) : (
                <span className="sp-msg-op">{m.op}</span>
              )}
              <span>
                {m.move_index !== null ? `Move ${m.move_index}: ` : ""}
                {m.message}
              </span>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function GcodeTab() {
  const o = useProject((s) => s.output);
  const active = useProject((s) => s.activeMove?.line ?? null);
  if (!o?.gcode)
    return (
      <p className="sp-note" style={{ padding: "var(--space-3)" }}>
        {o ? "No G-code: fix the errors in Messages, then generate again." : "Generate toolpaths to see the G-code."}
      </p>
    );
  return (
    <GcodeView
      text={o.gcode}
      label="Posted G-code"
      activeLine={active}
      onSelectLine={(line) => {
        const s = useProject.getState();
        const ref = o.paths ? moveOfLine(o.paths, line) : null;
        if (!ref) return s.setActiveMove(null);
        s.select({ kind: "ops", ids: [ref.op_id] });
        const m = { ref, line, frame: s.activeMove?.frame ?? 0 };
        s.setActiveMove(m);
      }}
    />
  );
}

// -------------------------------------------------------------- splitter ----

/** Keyboard step for a focused resize handle, px. */
const STEP = 16;

/** Resize handle in the gap between two areas: a button you drag, or focus
 *  and move with the arrow keys. `value` is the size of the panel it resizes;
 *  `invert` when that panel is after the handle (right or below). */
export function Splitter(props: {
  label: string;
  axis: "x" | "y";
  value: number;
  invert?: boolean;
  onChange: (v: number) => void;
}) {
  const [drag, setDrag] = useState<{ at: number; from: number } | null>(null);
  const sign = props.invert ? -1 : 1;
  const pos = (e: PointerEvent) => (props.axis === "x" ? e.clientX : e.clientY);
  const keys = props.axis === "x" ? ["ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"];
  return (
    <button
      type="button"
      className={`ss-split${props.axis === "y" ? " ss-split-h" : ""}${drag ? " is-dragging" : ""}`}
      aria-label={`${props.label} (${Math.round(props.value)} px; arrow keys change it)`}
      title={props.label}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag({ at: pos(e), from: props.value });
      }}
      onPointerMove={(e) => drag && props.onChange(drag.from + sign * (pos(e) - drag.at))}
      onPointerUp={() => setDrag(null)}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={(e: KeyboardEvent) => {
        const k = keys.indexOf(e.key);
        if (k < 0) return;
        e.preventDefault();
        props.onChange(props.value + (k === 1 ? 1 : -1) * sign * STEP);
      }}
    />
  );
}
