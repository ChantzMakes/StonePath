// The main window (M2 redesign plan §1): app bar; left panel, viewport and
// inspector side by side; collapsible bottom dock. The left and right panels
// and the dock resize, and their sizes are saved.
//
// Until steps 2–3, the panels host the M2–M7 UI (legacy.ts), which fills the
// #sec-* sections and the viewport elements rendered here once.

import { memo, useEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from "react";
import { AppBar, Button, Lockup, Panel, Seg, Spacer, StatusBadge, Tabs } from "../ui/components";
import { GcodeView } from "../ui/GcodeView";
import { postBlocked, useShell, type Mode } from "./store";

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
    }
  }, [onReady]);
  // Keep the saved sizes valid when the window changes size.
  useEffect(() => {
    const fit = () => useShell.getState().setLayout({});
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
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
          <Panel aria-label="Project" className="sp-legacy">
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
          <Panel title="Inspector" aria-label="Inspector" className="sp-legacy">
            <p className="sp-note">Properties of the selected item will show here.</p>
            <RightHosts />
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
    </div>
  );
}

function TopBar() {
  const { projectName, dirty, mode, setMode, theme, setTheme, output, post } = useShell();
  const blocked = post ? postBlocked(output) : "Starting…";
  return (
    <AppBar>
      <Lockup />
      <span className="sp-appbar-name" data-dirty={dirty} title={dirty ? `${projectName} (unsaved changes)` : projectName}>
        {projectName}
        {dirty && <span className="sp-visually-hidden"> (unsaved changes)</span>}
      </span>
      <Seg label="Workspace" options={MODES} value={mode} onChange={setMode} />
      <Spacer />
      <Button
        className="ss-btn-quiet"
        onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
        title="Switch between the dark and light themes"
      >
        {theme === "dark" ? "Light theme" : "Dark theme"}
      </Button>
      <Button primary onClick={() => post?.()} disabled={!!blocked} title={blocked ?? "Write the G-code for this setup"}>
        Post…
      </Button>
    </AppBar>
  );
}

// The legacy UI owns these elements' children; memo keeps React away from them.

const LeftHosts = memo(function LeftHosts() {
  return (
    <>
      <section id="sec-file" />
      <section id="sec-geometry" />
      <section id="sec-setup" />
      <section id="sec-machine" />
      <section id="sec-tools" />
      <section id="sec-ops" />
    </>
  );
});

const RightHosts = memo(function RightHosts() {
  return <section id="sec-generate" />;
});

const ViewportHosts = memo(function ViewportHosts() {
  return (
    <>
      <div id="viewer" />
      <div id="view-toolbar" />
      <div id="sim-bar" hidden />
      <div id="view-hint">Drag: rotate · Right-drag: pan · Wheel: zoom · Click an outline to select it</div>
      <div id="toast" role="status" aria-live="polite" />
    </>
  );
});

// ------------------------------------------------------------------ dock ----

type DockTab = "messages" | "gcode";

function Dock() {
  const { layout, setLayout, output } = useShell();
  const [tab, setTab] = useState<DockTab>("messages");
  const n = output.issues.length;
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

function Messages() {
  const o = useShell((s) => s.output);
  if (!o.generated) return <p className="sp-note">No messages yet. Generate toolpaths to check the setup.</p>;
  return (
    <>
      {o.stale && <p className="sp-note">The project changed since these were generated. Generate again to update them.</p>}
      {o.issues.length === 0 ? (
        <p className="sp-note">No problems found.</p>
      ) : (
        <ul className="sp-messages">
          {o.issues.map((m, i) => (
            <li key={i}>
              <StatusBadge status={m.severity === "Error" ? "alarm" : "hold"}>{m.severity}</StatusBadge>
              <span className="sp-msg-op">{m.op}</span>
              <span>{m.message}</span>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function GcodeTab() {
  const o = useShell((s) => s.output);
  if (!o.gcode)
    return (
      <p className="sp-note" style={{ padding: "var(--space-3)" }}>
        {o.generated ? "No G-code: fix the errors in Messages, then generate again." : "Generate toolpaths to see the G-code."}
      </p>
    );
  return <GcodeView text={o.gcode} label="Posted G-code" />;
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
