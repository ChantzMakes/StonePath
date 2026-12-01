// Dev-only component gallery (/gallery): every component in both themes, side
// by side. Not part of production builds (main.tsx loads it only when
// import.meta.env.DEV). Add a section here for every new component.

import { useEffect, useState } from "react";
import "./gallery.css";
import { Splitter } from "../shell/Shell";
import { AppBar, Button, Chip, Field, Label, Lockup, Panel, Seg, Spacer, StatusBadge, Tabs } from "../ui/components";
import { DialogHost } from "../ui/Dialog";
import { GcodeView } from "../ui/GcodeView";
import { MenuHost } from "../ui/Menu";
import { loadDemo, ProjectSections } from "./ProjectSections";
import { Section } from "./Section";

const SAMPLE_GCODE = Array.from({ length: 2000 }, (_, i) =>
  i === 0 ? "G21 G90 G94 G17" : i % 7 === 0 ? "G0 Z5.000" : `G1 X${(i * 0.35).toFixed(3)} Y${(-i * 0.12).toFixed(3)} F1200`,
).join("\n");

function Components({ theme }: { theme: "dark" | "light" }) {
  const [seg, setSeg] = useState<"model" | "setup" | "simulate">("setup");
  const [tab, setTab] = useState<"tool" | "geometry" | "heights">("tool");
  const [depth, setDepth] = useState("6");
  const [size, setSize] = useState(160);
  const id = (s: string) => `${theme}-${s}`;
  const depthErr = Number(depth) > 0 ? null : "Enter a depth above 0 mm.";
  return (
    <div className="gl-col" data-theme={theme}>
      <h1 className="gl-heading">{theme === "dark" ? "Dark" : "Light"}</h1>

      <Section title="AppBar" readme="Lockup, project name, workspace switcher, spacer, then the one primary action.">
        <AppBar label={`App bar sample (${theme})`}>
          <Lockup />
          <span className="sp-appbar-name">bracket.stonepath.json</span>
          <Spacer />
          <Button primary>Post…</Button>
        </AppBar>
      </Section>

      <Section title="Button" readme="Default, primary (once per panel), disabled (45 %, label kept).">
        <div className="gl-row">
          <Button primary>Generate</Button>
          <Button>Import model…</Button>
          <Button disabled>Post…</Button>
          <Button className="ss-btn-quiet">Light theme</Button>
        </div>
      </Section>

      <Section title="StatusBadge" readme="Always a dot and a word.">
        <div className="gl-row">
          <StatusBadge status="run">Up to date</StatusBadge>
          <StatusBadge status="hold">Needs regenerate</StatusBadge>
          <StatusBadge status="alarm">Error</StatusBadge>
          <StatusBadge status="idle">Suppressed</StatusBadge>
          <StatusBadge status="offline">Not generated</StatusBadge>
        </div>
      </Section>

      <Section title="Seg" readme="Segmented control; the pressed segment has aria-pressed.">
        <Seg
          label="Workspace"
          value={seg}
          onChange={setSeg}
          options={[
            { value: "model", label: "Model" },
            { value: "setup", label: "Setup" },
            { value: "simulate", label: "Simulate" },
          ]}
        />
      </Section>

      <Section title="Label and Panel" readme="Panels: surface-raised, line hairline, radius-lg, space-4 padding.">
        <Panel title="Setup 1" actions={<Button className="ss-btn-quiet">Rename</Button>}>
          <Label>Stock</Label>
          <p className="sp-note">120 × 90 × 10.5 mm, top at Z 0.</p>
        </Panel>
      </Section>

      <Section title="Tree" readme="Rows control-h tall; selected: brand-soft with a 3px brand bar.">
        {/* ARIA tree pattern: rows are treeitems (focusable, arrow keys in step 2). */}
        <ul className="ss-tree" role="tree" aria-label={`Sample tree (${theme})`}>
          <li className="ss-tree-row" role="treeitem" aria-expanded="true" aria-selected="false" tabIndex={-1}>
            <span className="ss-tree-twisty" aria-hidden="true">▾</span>
            <span className="ss-tree-name">Setup 1</span>
          </li>
          <li className="ss-tree-row" role="treeitem" aria-selected="true" tabIndex={0} style={{ ["--depth" as string]: 1 }}>
            <span className="ss-tree-twisty" />
            <span className="ss-tree-name">2D Pocket</span>
            <StatusBadge status="run">Up to date</StatusBadge>
          </li>
          <li className="ss-tree-row" role="treeitem" aria-selected="false" tabIndex={-1} style={{ ["--depth" as string]: 1 }}>
            <span className="ss-tree-twisty" />
            <span className="ss-tree-name">2D Contour</span>
            <StatusBadge status="hold">Needs regen</StatusBadge>
          </li>
          <li
            className="ss-tree-row is-suppressed"
            role="treeitem"
            aria-selected="false"
            tabIndex={-1}
            style={{ ["--depth" as string]: 1 }}
          >
            <span className="ss-tree-twisty" />
            <span className="ss-tree-name">Face</span>
            <span className="ss-tree-meta">Suppressed</span>
          </li>
        </ul>
      </Section>

      <Section title="Field and input" readme="surface-sunken, line-strong border, mono value, unit in ink-muted, error inline.">
        <div className="gl-stack">
          <Field id={id("depth")} label="Depth" unit="mm" value={depth} onChange={setDepth} error={depthErr} />
          <Field id={id("feed")} label="Feed rate" unit="mm/min" value="1200" onChange={() => {}} hint="Placeholder — set for your material" />
        </div>
      </Section>

      <Section title="Chip" readme="A selected face, edge or hole: mono label, × removes it. A selection that is gone has an alarm border and says Missing: in words.">
        <div className="sp-chips">
          <Chip removeLabel="Remove Face 14" onRemove={() => {}}>
            Face 14 · Z −6.000 mm
          </Chip>
          <Chip removeLabel="Remove hole" onRemove={() => {}}>
            Hole Ø8.000 · through · Z 0.000 mm to −20.000
          </Chip>
          <Chip problem="Pocket floor no longer found in bracket.step. Reselect the face.">Face 12 · Z −10.000 mm</Chip>
        </div>
      </Section>

      <Section title="Tabs" readme="Inspector tabs; arrow keys move between them.">
        <Tabs
          id={id("tabs")}
          label="Operation"
          value={tab}
          onChange={setTab}
          tabs={[
            { value: "tool", label: "Tool" },
            { value: "geometry", label: "Geometry" },
            { value: "heights", label: "Heights" },
          ]}
        />
        <div role="tabpanel" id={`${id("tabs")}-panel`} aria-labelledby={`${id("tabs")}-${tab}`} className="gl-tabpanel">
          {tab} settings
        </div>
      </Section>

      <Section title="Menu" readme="Context menus: menuitems control-h tall, separators in line.">
        <div className="ss-menu" role="menu" aria-label={`Sample menu (${theme})`}>
          <button type="button" role="menuitem">
            Generate <span className="ss-menu-key">Ctrl+G</span>
          </button>
          <button type="button" role="menuitem">
            Duplicate
          </button>
          <div role="separator" />
          <button type="button" role="menuitem" disabled>
            Post this setup…
          </button>
        </div>
      </Section>

      <Section title="Toolbar" readme="Viewport tools on surface-raised.">
        <div className="ss-toolbar" role="toolbar" aria-label={`Sample toolbar (${theme})`}>
          <Button className="ss-btn-quiet">Top</Button>
          <Button className="ss-btn-quiet">Iso</Button>
          <span className="ss-toolbar-sep" />
          <Button className="ss-btn-quiet">Fit</Button>
        </div>
      </Section>

      <Section title="Dock and resize handle" readme="Dock with tabs; the handle is a button (drag, or arrow keys).">
        <div className="gl-split" style={{ gridTemplateRows: `${size}px var(--space-6)` }}>
          <section className="ss-dock" aria-label={`Sample dock (${theme})`}>
            <div className="ss-dock-head">
              <div className="ss-tabs" role="tablist" aria-label="Dock">
                <button type="button" role="tab" aria-selected="true">
                  Messages
                </button>
                <button type="button" role="tab" aria-selected="false" tabIndex={-1}>
                  G-code
                </button>
              </div>
              <Button className="ss-btn-quiet">Hide dock</Button>
            </div>
            <div className="ss-dock-body">
              <ul className="sp-messages">
                <li>
                  <StatusBadge status="hold">Warning</StatusBadge>
                  <span className="sp-msg-op">Pocket</span>
                  <span>Rest material left in 2 corners.</span>
                </li>
              </ul>
            </div>
          </section>
          <Splitter label="Resize the sample dock" axis="y" value={size} onChange={(v) => setSize(Math.max(100, Math.min(320, v)))} />
        </div>
      </Section>

      <Section title="GcodeView" readme="Virtualised (2,000 lines here); active line brand-soft with a brand bar; done lines ink-muted.">
        <div className="gl-code">
          <GcodeView text={SAMPLE_GCODE} activeLine={12} doneBefore={12} label={`Sample G-code (${theme})`} />
        </div>
      </Section>

      <ProjectSections theme={theme} />
    </div>
  );
}

export function Gallery() {
  useEffect(loadDemo, []);
  return (
    <div className="gl-page">
      <Components theme="dark" />
      <Components theme="light" />
      <DialogHost />
      <MenuHost />
    </div>
  );
}
