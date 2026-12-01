// Gallery sections for the step 2 components: op status icons, the feature
// tree and inspector (live, on a demo project in the project store), menus,
// dialogs, SpecForm, the WCS picker and the heights diagram.

import { useState } from "react";
import { parseFields, toRaw, type FieldSpec, type RawValues } from "../forms";
import { newProject, toolFromValues, type ModelRef, type Project, type ToolValues, type WcsOrigin } from "../model";
import { addModel, addOp, addTool, createSetup, setSuppressed } from "../project/commands";
import { boxMesh } from "../models/boxmesh";
import { decodeMesh } from "../models/mesh";
import { useModels } from "../models/store";
import { ModelInspector, SetupModelSection } from "../project/ModelPanels";
import { ViewCube } from "../viewport/ViewCube";
import { MoveLegend, ViewToolbar } from "../viewport/ViewToolbar";
import { CompareKeys } from "../viewport/SimCompare";
import { UpdateBadge, UpdateNotes } from "../shell/UpdateNotice";
import { FeatureList } from "../project/FindFeatures";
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
  p = addModel(p, DEMO_MODEL).project;
  return setSuppressed(p, [ids[2]], true);
}

/** A 40 × 30 × 10 block, as if imported from an STL (its mesh is made here). */
const DEMO_MODEL: Omit<ModelRef, "id"> = {
  name: "demo-block.stl",
  path: "demo-block.stl",
  hash: "demo",
  kind: "Mesh",
  units: "mm",
  units_assumed: true,
  bbox: { min: { x: 0, y: 0, z: 0 }, max: { x: 40, y: 30, z: 10 } },
  visible: true,
};

/** Put the demo project in the store, with its pocket selected. */
export function loadDemo() {
  useModels.getState().set(1, { state: "ready", path: DEMO_MODEL.path, hash: DEMO_MODEL.hash, mesh: decodeMesh(boxMesh(40, 30, 10)) });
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

      <Section title="View cube" readme="Top right of the viewport; turns with the camera. Click a face for that view, Iso for isometric. The triad uses the axis tokens.">
        <div className="gl-viewport gl-viewport-cube">
          <ViewCube />
        </div>
      </Section>

      <Section title="Viewport toolbar and move legend" readme="Selection filter (Faces, Edges, Loops, Points), projection, Fit (F), Simulate; each move kind can be hidden, and All paths in the legend shows every operation's toolpaths, not only the selected ones'.">
        <div className="gl-viewport">
          <ViewToolbar />
          <MoveLegend />
        </div>
      </Section>

      <Section title="Find features" readme="What the placed model suggests, from the model's context menu. Each Create operation opens a new operation form with the selection filled in and nothing else.">
        <FeatureList
          features={[
            { type: "Pocket", floors: [{ face: 18, z: -5, area: 920 }, { face: 12, z: -10, area: 280 }] },
            { type: "Holes", diameter: 8, ids: [5, 9], through: 2, top: 0, bottom: -20, approximate: false },
            { type: "Outline", loops: 1 },
          ]}
          onCreate={(x) => toast(`Would open: New ${OP_KINDS[x.type].title}, ${x.label}`)}
        />
      </Section>

      <Section title="Stock against the model" readme="Simulate ▸ Compare with model: leftover in hold, gouges in alarm, matching in run, each named with its count and depth.">
        <div className="sp-compare">
          <CompareKeys r={{ nx: 450, ny: 300, delta: "", leftover_cells: 4210, gouge_cells: 0, max_leftover: 2, max_gouge: 0 }} />
        </div>
      </Section>

      <Section title="Updates" readme="App bar: Update available (with a run dot and the version) once a check finds one, then the download and restart. The dialog gives the running version, what's new and the start-up check option; Install and restart asks to save first.">
        <div className="sp-row">
          <UpdateBadge state={{ kind: "available", version: "0.2.0", current: "0.1.0", notes: "", date: null }} onOpen={() => toast("Would open the update dialog")} />
          <UpdateBadge state={{ kind: "downloading", version: "0.2.0", done: 9_000_000, total: 20_000_000 }} onOpen={() => {}} />
          <UpdateBadge state={{ kind: "restarting", version: "0.2.0" }} onOpen={() => {}} />
        </div>
        {theme === "dark" && (
          <div className="sp-update-sample">
            <UpdateNotes state={{ kind: "available", version: "0.2.0", current: "0.1.0", notes: "Find features now groups holes by diameter.\nFaster 2D Pocket on large drawings.", date: null }} />
          </div>
        )}
      </Section>

      {theme === "dark" && (
        <Section title="Model panels (live)" readme="A setup's Model section (which model, which way up, the stock around it) and a model's own inspector, on the demo block.">
          <div className="gl-inspector">
            <div className="sp-insp">{setup && <SetupModelSection index={0} />}</div>
            <ModelInspector id={1} />
          </div>
        </Section>
      )}
    </>
  );
}
