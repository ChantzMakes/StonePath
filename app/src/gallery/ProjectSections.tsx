// Gallery sections for the step 2 components: op status icons, the feature
// tree and inspector (live, on a demo project in the project store), menus,
// dialogs, SpecForm, the WCS picker and the heights diagram.

import { useState } from "react";
import { parseFields, toRaw, type FieldSpec, type RawValues } from "../forms";
import { newProject, toolFromValues, type Project, type ToolValues, type WcsOrigin } from "../model";
import { addOp, addTool, createSetup, setSuppressed } from "../project/commands";
import { FeatureTree, StatusIcon } from "../project/FeatureTree";
import { HeightsDiagram, Inspector, WcsPicker } from "../project/Inspector";
import { OP_KINDS, opFormValues } from "../project/opkinds";
import { setupFromForm, setupSpecs, toolSpecs } from "../project/specs";
import { STATUS_VIEW, type OpStatus } from "../project/status";
import { useProject } from "../project/store";
import { Button } from "../ui/components";
import { confirmDelete } from "../ui/Dialog";
import { openMenuAt } from "../ui/Menu";
import { SpecForm } from "../ui/SpecForm";
import { toast } from "../ui/toast";
import { Section } from "./Section";

/** Fill a form as a user would; a field error is a bug in the demo. */
function filled(specs: FieldSpec[], shown: object, typed: RawValues) {
  const r = parseFields(specs, { ...toRaw(specs, shown), ...typed });
  const errs = Object.entries(r.errors);
  if (errs.length) throw new Error(`demo project: ${errs.map(([k, e]) => `${k}: ${e}`).join(", ")}`);
  return r.values;
}

/** A setup, a tool and three operations (the last suppressed), built with the
 *  same forms and commands as the app. */
export function demoProject(): Project {
  let p = newProject();
  p = createSetup(p, setupFromForm(filled(setupSpecs, { name: "Setup 1" }, { wcs_origin: "StockTopFrontLeft", size_x: "60", size_y: "40", thickness: "8", min_x: "-5", min_y: "-5", top_above: "0", decimals: "3", post_kind: "Grbl", spin_up_secs: "0" })));
  const tool = filled(toolSpecs, {}, { number: "1", name: "6 mm flat", kind: "FlatEndmill", diameter: "6", flute_length: "20", stickout: "30", rpm: "10000", cut: "300", plunge: "100", ramp: "150" });
  p = addTool(p, toolFromValues(1, tool as unknown as ToolValues));
  const ids: number[] = [];
  const ops = [
    ["Face", { depth: "0.5", stepover: "4", overhang: "3" }],
    ["Pocket2D", { depth: "3", max_stepdown: "1", stepover: "2.5", ramp_size: "4", ramp_angle: "3", min_ramp_dia: "1" }],
    ["Contour2D", { depth: "8", max_stepdown: "2", lead_size: "1" }],
  ] as const;
  for (const [i, [type, typed]] of ops.entries()) {
    const n = i + 1;
    const k = OP_KINDS[type];
    const r = addOp(p, 0, k.build(opFormValues(filled(k.specs(p), k.initial(n, 1, [], p), typed)), []));
    p = r.project;
    ids.push(r.id);
  }
  return setSuppressed(p, [ids[2]], true);
}

/** Put the demo project in the store, with its pocket selected. */
export function loadDemo() {
  useProject.getState().load(demoProject(), "demo.stonepath.json");
  const pocket = useProject.getState().project.setups[0].operations[1];
  useProject.getState().select({ kind: "ops", ids: [pocket.id!] });
}

const STATUSES: OpStatus[] = ["UpToDate", "NeedsRegen", "Generating", "Warning", "Error", "Suppressed"];

const SAMPLE_SPECS: FieldSpec[] = [
  { key: "name", label: "Name", type: "text", required: true },
  { key: "depth", label: "Depth", type: "number", unit: "mm", gt: 0 },
  { key: "side", label: "Side", type: "select", options: [["Outside", "Outside"], ["Inside", "Inside"]] },
  { key: "tabs", label: "Tabs", type: "checkbox" },
];

export function ProjectSections({ theme }: { theme: "dark" | "light" }) {
  const id = (s: string) => `${theme}-${s}`;
  const [wcs, setWcs] = useState<WcsOrigin>("StockTopFrontLeft");
  const [sample, setSample] = useState({ name: "Outline", depth: 6, side: "Outside", tabs: false });
  const setup = useProject((s) => s.project.setups[0]);
  const op = setup?.operations[1];
  return (
    <>
      <Section title="Operation status (StatusIcon)" readme="Icon, word and tooltip; Generating spins. Suppressed rows are muted with a strikethrough.">
        <div className="gl-row">
          {STATUSES.map((s) => (
            <span key={s} className="gl-row" title={STATUS_VIEW[s].tip}>
              <StatusIcon status={s} /> {STATUS_VIEW[s].word}
            </span>
          ))}
        </div>
      </Section>

      {/* The live tree and inspector show the one project store: once per
          page (dark column), so element ids stay unique. */}
      {theme === "dark" ? (
        <>
          <Section title="Feature tree (live)" readme="The project store's demo project. Click, double-click to rename, right-click, drag, arrow keys.">
            <div className="gl-tree">{setup && <FeatureTree name="demo.stonepath.json" />}</div>
            <div className="gl-row">
              <Button onClick={loadDemo}>Reset demo</Button>
            </div>
          </Section>

          <Section title="Inspector (live)" readme="Properties of the tree's selection; every edit is one undoable command.">
            <div className="gl-inspector">
              <Inspector />
            </div>
          </Section>
        </>
      ) : (
        <Section title="Feature tree and inspector (live)" readme="Shown once, in the dark column: they are the live project store. Use the app's theme toggle to see them light.">
          <span />
        </Section>
      )}

      <Section title="Menu (live)" readme="openMenuAt: keyboard (arrows, Right/Left for submenus, Escape), checkable and disabled items.">
        <div className="gl-row">
          <Button
            onClick={(e) =>
              openMenuAt(
                e.currentTarget,
                [
                  { label: "New operation", submenu: [{ label: "2D Contour" }, { label: "2D Pocket" }, { label: "Drill" }] },
                  { label: "Generate", shortcut: "Ctrl+G", onSelect: () => toast("Generate") },
                  { label: "Auto-generate", checked: true },
                  "separator",
                  { label: "Post this setup…", disabled: true, title: "Generate first" },
                ],
                `Sample menu (${theme})`,
              )
            }
          >
            Open menu
          </Button>
        </div>
      </Section>

      <Section title="Dialog" readme="A modal <dialog>: focus moves in and back; Escape cancels. Deleting names the item.">
        <div className="gl-row">
          <Button onClick={() => void confirmDelete('operation "Pocket"', "Undo brings it back.").then((ok) => toast(ok ? "Deleted" : "Kept"))}>
            Delete…
          </Button>
        </div>
      </Section>

      <Section title="SpecForm" readme="Fields from specs. Live: commits on blur or Enter (selects at once); errors inline. Draft: commits on the button.">
        <div className="gl-stack">
          <SpecForm
            id={id("spec-live")}
            specs={SAMPLE_SPECS}
            values={sample}
            onCommit={(v) => {
              setSample(v as typeof sample);
              return null;
            }}
          />
          <SpecForm id={id("spec-draft")} specs={SAMPLE_SPECS} values={sample} submit="Add" onCommit={() => (toast("Added"), null)} />
        </div>
      </Section>

      <Section title="WCS picker" readme="Radio group over a stock diagram; the dot marks G54 zero.">
        <WcsPicker id={id("wcs")} value={wcs} onChange={setWcs} />
      </Section>

      <Section title="Heights diagram" readme="Side view of an operation's five heights against the stock, labelled in work Z.">
        {op && setup && <HeightsDiagram heights={op.heights} setup={setup} />}
      </Section>
    </>
  );
}
