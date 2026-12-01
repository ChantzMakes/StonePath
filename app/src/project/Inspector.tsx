// The inspector (M2 redesign plan §2): properties of what the tree selects.
// Setup: origin picker with a stock diagram, stock, post options. Tool: type,
// size and feeds (the user's own values). Operation: tabs Tool · Geometry ·
// Heights · Passes · Linking, with a side view of its heights.
// Every change is one undoable command; a bad value shows its error under
// the field and changes nothing.

import { useEffect, useId, useMemo, useState } from "react";
import type { Values } from "../forms";
import {
  geometryBBox,
  setupToValues,
  stockAround,
  toolFromValues,
  toolToValues,
  nextId,
  type HeightRef,
  type Heights,
  type Operation,
  type Setup,
  type SetupValues,
  type ToolValues,
  type WcsOrigin,
} from "../model";
import { Button, Chip, Label, StatusBadge, Tabs } from "../ui/components";
import { SpecForm } from "../ui/SpecForm";
import { attempt, toast } from "../ui/toast";
import { addOperation, deleteSelected, describe, duplicateSelected, generateOps, toggleSuppress } from "./actions";
import { legacy } from "./bridge";
import { addTool, createSetup, editOp, editSetup, editTool, findOp, setGeometryRefs, toolUsers } from "./commands";
import { toolLabel } from "./FeatureTree";
import { OP_KINDS, OP_TABS, crossCheckHeights, fieldsOn, kindOf, opFormValues, type EditableType, type OpTab } from "./opkinds";
import { ModelInspector, ModelList, SetupModelSection, pickWcsPoint } from "./ModelPanels";
import { FEED_HINT, FEED_KEYS, setupFromForm, setupSpecs, toolSpecs } from "./specs";
import { STATUS_VIEW, opProblem } from "./status";
import { ModelGeometry } from "./ModelGeometry";
import { chipsOf, setupModel } from "./modelgeom";
import { statuses, useProject, type NewOpFrom } from "./store";

const round = (v: number) => Math.round(v * 1000) / 1000;
const st = () => useProject.getState();

export function Inspector() {
  const sel = useProject((s) => s.selection);
  const project = useProject((s) => s.project);
  switch (sel.kind) {
    case "setup":
      return project.setups[sel.index] ? <SetupInspector index={sel.index} /> : null;
    case "newsetup":
      return <NewSetupInspector />;
    case "tool":
      return <ToolInspector id={sel.id} />;
    case "newtool":
      return <NewToolInspector />;
    case "newop":
      return project.setups[sel.setup] ? <NewOpInspector key={sel.from ? "model" : "plain"} type={sel.type} setup={sel.setup} after={sel.after} from={sel.from} /> : null;
    case "ops":
      return sel.ids.length === 1 ? <OpInspector id={sel.ids[0]} /> : <MultiOpInspector ids={sel.ids} />;
    case "models":
      return <ModelsInspector />;
    case "model":
      return project.models?.some((m) => m.id === sel.id) ? <ModelInspector id={sel.id} /> : null;
    default:
      return <ProjectInspector />;
  }
}

function Head(props: { kind: string; title: string; children?: React.ReactNode }) {
  return (
    <header className="sp-insp-head">
      <Label>{props.kind}</Label>
      <h2 className="sp-insp-title">{props.title}</h2>
      {props.children}
    </header>
  );
}

// --------------------------------------------------------------- project ----

function ProjectInspector() {
  const p = useProject((s) => s.project);
  const ops = p.setups.reduce((n, s) => n + s.operations.length, 0);
  const next = !p.geometry.length
    ? "Import a DXF drawing (Model workspace, or Models in the tree)."
    : !p.setups.length
      ? "Create a setup: right-click Setups in the tree."
      : !p.tools.length
        ? "Add a tool: right-click Tools in the tree."
        : !ops
          ? "Add an operation: right-click the setup in the tree."
          : "Select an item in the tree to see its properties.";
  return (
    <div className="sp-insp">
      <Head kind="Project" title={`${p.setups.length} setup(s), ${p.tools.length} tool(s), ${ops} operation(s)`} />
      <p className="sp-note">{next}</p>
      <dl className="sp-facts">
        <dt>Units</dt>
        <dd>{p.units === "Mm" ? "mm" : "inch"}</dd>
        <dt>Drawing</dt>
        <dd>{p.geometry.length} profile(s)</dd>
        <dt>Machine</dt>
        <dd>{p.machine ? (p.machine.profile ?? "Limits set") : "Not set"}</dd>
      </dl>
    </div>
  );
}

function ModelsInspector() {
  const p = useProject((s) => s.project);
  const hidden = useProject((s) => s.outlinesHidden);
  const warnings = useProject((s) => s.importWarnings);
  return (
    <div className="sp-insp">
      <Head kind="Models" title={`${(p.models ?? []).length} model(s), ${p.geometry.length ? `drawing of ${p.geometry.length} profiles` : "no drawing"}`} />
      <Label as="h3">3D models</Label>
      <ModelList />
      <Label as="h3">2D drawing</Label>
      <div className="sp-row">
        <Button primary={!p.geometry.length} onClick={() => legacy.importDxf()}>
          Import DXF…
        </Button>
        <Button aria-pressed={!hidden} disabled={!p.geometry.length} onClick={() => st().setOutlinesHidden(!hidden)}>
          {hidden ? "Show drawing" : "Hide drawing"}
        </Button>
      </div>
      {warnings.length > 0 && (
        <ul className="sp-messages">
          {warnings.map((w, i) => (
            <li key={i}>
              <StatusBadge status="hold">Warning</StatusBadge>
              <span>{w}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

// ----------------------------------------------------------------- setup ----

type WcsChoice = { value: WcsOrigin; label: string; at: [number, number] };
const WCS: WcsChoice[] = [
  { value: "StockTopFrontLeft", label: "Stock top, front-left corner", at: [30, 70] },
  { value: "StockTopCenter", label: "Stock top, centre", at: [75, 52] },
  { value: "StockBottomFrontLeft", label: "Stock bottom, front-left corner", at: [30, 100] },
  { value: "ModelOrigin", label: "Drawing origin", at: [52, 62] },
];
/** With a placed 3D model. The art marks them inside the stock's top. */
const WCS_MODEL: WcsChoice[] = [
  { value: "ModelTopFrontLeft", label: "Model top, front-left corner", at: [42, 64] },
  { value: "ModelTopCenter", label: "Model top, centre", at: [80, 55] },
  { value: "Point", label: "Picked point", at: [100, 85] },
];

/** WCS zero: a stock block with the chosen point marked, and a radio choice.
 *  `model`: the setup holds a 3D model, so its corner, centre and a picked
 *  point are offered too (`onPickPoint` starts picking the point). */
export function WcsPicker(props: { value: WcsOrigin; onChange: (v: WcsOrigin) => void; id: string; model?: boolean; onPickPoint?: () => void }) {
  const choices = props.model ? WCS.concat(WCS_MODEL) : WCS.concat(WCS_MODEL.filter((w) => w.value === props.value));
  const cur = choices.find((w) => w.value === props.value) ?? WCS[0];
  return (
    <div className="sp-wcs">
      <svg viewBox="0 0 150 120" className="sp-wcs-art" aria-hidden="true">
        {/* Stock block in a simple oblique view. */}
        <polygon points="30,70 110,70 130,40 50,40" className="sp-art-face" />
        <polygon points="30,70 110,70 110,100 30,100" className="sp-art-side" />
        <polygon points="110,70 130,40 130,70 110,100" className="sp-art-side" />
        {choices.map((w) => (
          <circle key={w.value} cx={w.at[0]} cy={w.at[1]} r={3} className="sp-art-dot" />
        ))}
        <circle cx={cur.at[0]} cy={cur.at[1]} r={6} className="sp-art-pick" />
        <path d={`M${cur.at[0]} ${cur.at[1]} h18`} className="sp-art-axis-x" />
        <path d={`M${cur.at[0]} ${cur.at[1]} l10 -14`} className="sp-art-axis-y" />
        <path d={`M${cur.at[0]} ${cur.at[1]} v-18`} className="sp-art-axis-z" />
      </svg>
      <div role="radiogroup" aria-label="WCS zero (G54)" className="sp-wcs-choices">
        {choices.map((w) => (
          <button
            key={w.value}
            type="button"
            role="radio"
            id={`${props.id}-${w.value}`}
            aria-checked={w.value === props.value}
            className="ss-btn sp-radio"
            onClick={() => (w.value === "Point" && props.onPickPoint ? props.onPickPoint() : props.onChange(w.value))}
          >
            {w.label}
          </button>
        ))}
      </div>
    </div>
  );
}

function setupCommit(index: number, label: string, values: Values): string | null {
  const s = st().project.setups[index];
  const next = setupFromForm(values, s.operations);
  // The form doesn't hold these: keep them.
  if (s.placement) next.placement = s.placement;
  if (s.wcs_point) next.wcs_point = s.wcs_point;
  return attempt(() => st().exec(`Edit ${s.name}: ${label}`, (p) => editSetup(p, index, next))) ? null : "Not applied";
}

const labelOf = (key: string | null) => setupSpecs.concat(toolSpecs).find((s) => s.key === key)?.label ?? "settings";

function SetupInspector({ index }: { index: number }) {
  const s = useProject((x) => x.project.setups[index]);
  const geometry = useProject((x) => x.project.geometry);
  const values = useMemo(() => setupToValues(s), [s]);
  const [margin, setMargin] = useState("5");
  const fit = () => {
    const b = geometryBBox(geometry);
    const m = Number(margin);
    if (!b) return toast("Import a drawing first", "error");
    if (!(m >= 0) || margin.trim() === "") return toast("The margin must be a number ≥ 0", "error");
    const stock = stockAround(b, m, s.stock.size.z, values.top_above);
    attempt(() => st().exec(`Fit ${s.name} stock to the drawing`, (p) => editSetup(p, index, { ...s, stock })));
  };
  const setWcs = (wcs_origin: WcsOrigin) =>
    attempt(() => st().exec(`Edit ${s.name}: WCS zero`, (p) => editSetup(p, index, { ...p.setups[index], wcs_origin })));
  return (
    <div className="sp-insp">
      <Head kind="Setup" title={s.name}>
        <p className="sp-note">{s.operations.length} operation(s). Right-click it in the tree to add one.</p>
      </Head>
      <section className="sp-insp-group" aria-labelledby={`setup-${index}-wcs`}>
        <Label as="h3" id={`setup-${index}-wcs`}>
          WCS zero (G54)
        </Label>
        <WcsPicker id={`setup-${index}-wcs`} value={s.wcs_origin} onChange={setWcs} model={!!s.placement} onPickPoint={() => pickWcsPoint(index)} />
        {s.wcs_origin === "Point" && s.wcs_point && (
          <p className="sp-note">
            At X {round(s.wcs_point.x)} Y {round(s.wcs_point.y)} Z {round(s.wcs_point.z)} mm.{" "}
            <button type="button" className="ss-btn ss-btn-quiet" onClick={() => pickWcsPoint(index)}>
              Pick again
            </button>
          </p>
        )}
      </section>
      <SetupModelSection index={index} />
      <section className="sp-insp-group" aria-labelledby={`setup-${index}-stock`} hidden={!!s.placement}>
        <Label as="h3" id={`setup-${index}-stock`}>
          Stock
        </Label>
        <SpecForm
          id={`setup-${index}`}
          specs={setupSpecs}
          values={values}
          show={["size_x", "size_y", "thickness", "min_x", "min_y", "top_above"]}
          onCommit={(v, key) => setupCommit(index, labelOf(key), v)}
        />
        <div className="sp-row">
          <label htmlFor={`setup-${index}-margin`} className="sp-note">
            Fit to drawing, margin
          </label>
          <input
            id={`setup-${index}-margin`}
            className="ss-input sp-short"
            inputMode="decimal"
            value={margin}
            onChange={(e) => setMargin(e.target.value)}
          />
          <span className="ss-field-unit">mm</span>
          <Button onClick={fit} disabled={!geometry.length}>
            Fit stock
          </Button>
        </div>
      </section>
      <section className="sp-insp-group" aria-labelledby={`setup-${index}-post`}>
        <Label as="h3" id={`setup-${index}-post`}>
          Post
        </Label>
        <SpecForm
          id={`setup-${index}-p`}
          specs={setupSpecs}
          values={values}
          show={["name", "post_kind", "decimals", "spin_up_secs"]}
          onCommit={(v, key) => setupCommit(index, labelOf(key), v)}
        />
      </section>
    </div>
  );
}

function NewSetupInspector() {
  const p = useProject((x) => x.project);
  const b = geometryBBox(p.geometry);
  const initial = useMemo<Partial<SetupValues>>(() => {
    const stock = b ? stockAround(b, 5, 1, 0) : null;
    return {
      name: "Setup 1",
      wcs_origin: "StockTopFrontLeft",
      size_x: stock ? round(stock.size.x) : NaN,
      size_y: stock ? round(stock.size.y) : NaN,
      min_x: stock ? round(stock.min_corner.x) : NaN,
      min_y: stock ? round(stock.min_corner.y) : NaN,
      thickness: NaN,
      top_above: 0,
      decimals: 3,
      post_kind: "Grbl",
      spin_up_secs: 0,
    };
    // Fit once, when the form opens.
  }, [!!b]);
  return (
    <div className="sp-insp">
      <Head kind="New setup" title="Stock, origin and post">
        <p className="sp-note">
          {b ? "Stock fitted to the drawing with a 5 mm margin. Enter the stock thickness." : "Import a drawing first to fit the stock to it."}
        </p>
      </Head>
      <SpecForm
        id="newsetup"
        specs={setupSpecs}
        values={initial}
        submit="Create setup"
        onCommit={(v) => {
          const setup = setupFromForm(v);
          const ok = attempt(() => st().exec(`Create ${setup.name}`, (q) => createSetup(q, setup), { kind: "setup", index: p.setups.length }));
          return ok ? null : "Not created";
        }}
      />
    </div>
  );
}

// ------------------------------------------------------------------ tool ----

function FeedsNote() {
  return <p className="sp-note sp-feeds-note">{FEED_HINT}. StonePath has no built-in feeds and speeds.</p>;
}

function ToolInspector({ id }: { id: number }) {
  const tool = useProject((x) => x.project.tools.find((t) => t.id === id));
  const project = useProject((x) => x.project);
  const values = useMemo(() => (tool ? toolToValues(tool) : null), [tool]);
  if (!tool || !values) return null;
  const users = toolUsers(project, id);
  const commit = (v: Values, key: string | null) => {
    const next = toolFromValues(id, v as unknown as ToolValues, tool);
    return attempt(() => st().exec(`Edit T${tool.number}: ${labelOf(key)}`, (p) => editTool(p, next))) ? null : "Not applied";
  };
  const shape = toolSpecs.filter((s) => !FEED_KEYS.includes(s.key)).map((s) => s.key);
  return (
    <div className="sp-insp">
      <Head kind="Tool" title={`${toolLabel(tool)} — ${tool.name}`}>
        <p className="sp-note">
          {users.length ? `Used by ${users.map((o) => o.name).join(", ")}.` : "Not used by any operation."} Editing it marks those operations
          for regeneration.
        </p>
      </Head>
      <section className="sp-insp-group">
        <Label as="h3">Type and size</Label>
        <SpecForm id={`tool-${id}`} specs={toolSpecs} values={values} show={shape} onCommit={commit} />
      </section>
      <section className="sp-insp-group">
        <Label as="h3">Feeds</Label>
        <FeedsNote />
        <SpecForm id={`tool-${id}-f`} specs={toolSpecs} values={values} show={FEED_KEYS} onCommit={commit} />
      </section>
      <div className="sp-row">
        <Button onClick={() => legacy.toLibrary(id)}>Store in tool library…</Button>
        <Button onClick={() => void deleteSelected({ kind: "tool", id })} disabled={users.length > 0} title={users.length ? "In use" : undefined}>
          Delete tool
        </Button>
      </div>
    </div>
  );
}

function NewToolInspector() {
  const tools = useProject((x) => x.project.tools);
  const initial = useMemo(
    () => ({ number: tools.reduce((m, t) => Math.max(m, t.number), 0) + 1, name: "Flat endmill", kind: "FlatEndmill" }),
    [tools],
  );
  return (
    <div className="sp-insp">
      <Head kind="New tool" title="Type, size and feeds" />
      <FeedsNote />
      <SpecForm
        id="newtool"
        specs={toolSpecs}
        values={initial}
        submit="Add tool"
        onCommit={(v) => {
          const t = toolFromValues(nextId(tools), v as unknown as ToolValues);
          return attempt(() => st().exec(`Add T${t.number}`, (p) => addTool(p, t), { kind: "tool", id: t.id })) ? null : "Not added";
        }}
        after={{ rpm: undefined }}
      />
      <p className="sp-note">Or add a tool with its feeds from your tool library (left panel).</p>
    </div>
  );
}

// ------------------------------------------------------------- operation ----

/** The form for a new operation: added only once every field is filled in
 *  (depths, stepovers and the like have no defaults to invent). */
function NewOpInspector(props: { type: EditableType; setup: number; after?: number; from?: NewOpFrom }) {
  const project = useProject((x) => x.project);
  const picked = useProject((x) => x.picked);
  const kind = OP_KINDS[props.type];
  const specs = useMemo(() => kind.specs(project), [kind, project]);
  // Opened once per type and setup: picking in the view must not reset what was typed.
  const initial = useMemo(() => {
    const p = st().project;
    const tool = p.tools.find(kind.tools?.fits ?? (() => true));
    const v = kind.initial(p.setups[props.setup].operations.length + 1, tool?.id ?? 0, st().picked, p);
    return props.from ? { ...v, ...props.from.values } : v;
  }, [props.type, props.setup, props.from]);
  const fromModel = props.from?.refs ?? [];
  const sm = setupModel(project, props.setup);
  if (fromModel.length)
    return (
      <div className="sp-insp">
        <Head kind={`New ${kind.title}`} title={project.setups[props.setup].name}>
          <p className="sp-note">Fill in every field; the operation is added when you press Add.</p>
        </Head>
        <div className="sp-chips" role="list" aria-label="Geometry from the model">
          {fromModel.flatMap((r) => (typeof sm === "string" ? [] : chipsOf(r, sm.transform))).map((c, i) => (
            <span role="listitem" key={i}>
              <Chip>{c.label}</Chip>
            </span>
          ))}
        </div>
        <SpecForm
          id={`newop-${props.type}-${props.setup}-model`}
          specs={specs}
          values={initial}
          submit="Add operation"
          onCommit={(v) => addOperation(props.type, props.setup, props.after, v, fromModel)}
        />
      </div>
    );
  const what = kind.pick ?? (kind.geometry === "circles" ? "circles" : "outlines");
  return (
    <div className="sp-insp">
      <Head kind={`New ${kind.title}`} title={project.setups[props.setup].name}>
        <p className="sp-note">Fill in every field; the operation is added when you press Add.</p>
      </Head>
      {kind.geometry === "none" ? (
        <p className="sp-note">No geometry needed: faces the whole stock outline.</p>
      ) : (
        <p className={picked.length ? "sp-note" : "sp-note sp-warn"}>
          {picked.length ? `Uses the ${picked.length} picked profile(s).` : `Nothing picked: click ${what} in the view, now or later on the Geometry tab.`}
          {kind.note ? ` ${kind.note}` : ""}
        </p>
      )}
      <SpecForm
        id={`newop-${props.type}-${props.setup}`}
        specs={specs}
        values={initial}
        submit="Add operation"
        onCommit={(v) => addOperation(props.type, props.setup, props.after, v)}
      />
    </div>
  );
}

function absZ(r: HeightRef, s: Setup): number {
  const top = s.stock.min_corner.z + s.stock.size.z;
  switch (r.from) {
    case "StockTop":
      return top + r.offset;
    case "StockBottom":
      return s.stock.min_corner.z + r.offset;
    case "ModelTop":
      return r.offset;
    default:
      return top + r.offset;
  }
}

/** Side view of an operation's five heights over the stock. */
export function HeightsDiagram({ heights, setup }: { heights: Heights; setup: Setup }) {
  const descId = useId();
  const lines = (
    [
      ["Clearance", heights.clearance],
      ["Retract", heights.retract],
      ["Feed", heights.feed],
      ["Top", heights.top],
      ["Bottom", heights.bottom],
    ] as const
  ).map(([name, r]) => ({ name, z: absZ(r, setup) }));
  const stockTop = setup.stock.min_corner.z + setup.stock.size.z;
  const stockBot = setup.stock.min_corner.z;
  const zs = [...lines.map((l) => l.z), stockTop, stockBot];
  const hi = Math.max(...zs);
  const lo = Math.min(...zs);
  const H = 150;
  const pad = 12;
  const y = (z: number) => pad + ((hi - z) / Math.max(hi - lo, 1e-6)) * (H - 2 * pad);
  // Keep labels apart.
  const ys: number[] = [];
  for (const l of lines) {
    let v = y(l.z);
    for (const u of ys) if (Math.abs(v - u) < 12) v = u + 12;
    ys.push(v);
  }
  return (
    <figure className="sp-heights" aria-label="Heights, side view">
      <svg viewBox={`0 0 260 ${H}`} role="img" aria-labelledby={descId}>
        <desc id={descId}>
          {lines.map((l) => `${l.name} at Z ${round(l.z)} mm`).join(", ")}; stock from Z {round(stockBot)} to {round(stockTop)} mm.
        </desc>
        <rect x={20} y={y(stockTop)} width={110} height={Math.max(y(stockBot) - y(stockTop), 1)} className="sp-art-side" />
        <path d={`M75 ${y(heights.clearance ? lines[0].z : stockTop)} V${y(lines[4].z)}`} className="sp-art-tool" />
        {lines.map((l, i) => (
          <g key={l.name}>
            <path d={`M10 ${y(l.z)} H150`} className={`sp-art-line sp-art-${l.name.toLowerCase()}`} />
            <path d={`M150 ${y(l.z)} L160 ${ys[i]}`} className="sp-art-leader" />
            <text x={164} y={ys[i] + 4} className="sp-art-text">
              {l.name} {round(l.z)}
            </text>
          </g>
        ))}
      </svg>
      <figcaption className="sp-note">Z in mm, work coordinates before the WCS shift. Stock shaded.</figcaption>
    </figure>
  );
}

function OpInspector({ id }: { id: number }) {
  const project = useProject((x) => x.project);
  const gen = useProject((x) => x.gen);
  const job = useProject((x) => x.job);
  const geometryEdit = useProject((x) => x.geometryEdit);
  const picked = useProject((x) => x.picked);
  const [tab, setTab] = useState<OpTab>("Tool");
  const f = findOp(project, id);
  const kind = f ? kindOf(f.op) : null;
  // View picks edit this operation's geometry while its Geometry tab is open.
  useEffect(() => {
    st().setGeometryEdit(tab === "Geometry" && kind?.geometry !== "none" ? id : null);
    return () => {
      if (st().geometryEdit === id) st().setGeometryEdit(null);
    };
  }, [tab, id, kind?.geometry]);
  const values = useMemo(() => (f && kind ? kind.toValues(f.op) : {}), [f?.op, kind]);
  const specs = useMemo(() => (kind ? kind.specs(project) : []), [kind, project]);
  if (!f || !kind) return null;
  const op = f.op;
  const setup = project.setups[f.setup];
  const status = statuses({ ...st(), project, gen, job })[id];
  const sv = STATUS_VIEW[status];
  const tool = project.tools.find((t) => t.id === op.tool_id);
  const limits = kind.limits(op);
  const commit = (v: Values, key: string | null): string | null => {
    const p = st().project;
    const cur = findOp(p, id);
    if (!cur) return "This operation no longer exists";
    const vals = opFormValues(v);
    const err = crossCheckHeights(vals, p) ?? kind.check?.(vals, p) ?? null;
    if (err) return err;
    const next: Operation = { ...kind.build(vals, cur.op.geometry_refs, cur.op), id, enabled: cur.op.enabled };
    const label = specs.find((s) => s.key === key)?.label ?? "settings";
    return attempt(() => st().exec(`Edit ${cur.op.name}: ${label}`, (q) => editOp(q, id, next))) ? null : "Not applied";
  };
  const shown = fieldsOn(specs, tab).map((s) => s.key);
  const what = kind.pick ?? (kind.geometry === "circles" ? "circles" : "outlines");
  return (
    <div className="sp-insp">
      <Head kind={kind.title} title={op.name}>
        <div className="sp-row">
          <StatusBadge status={sv.badge} title={sv.tip}>
            {sv.word}
          </StatusBadge>
          <span className="sp-note">
            {setup.name}, operation {f.index + 1}
          </span>
        </div>
        <div className="sp-row">
          <Button onClick={() => generateOps([id])} disabled={!!job || !op.enabled}>
            Generate
          </Button>
          <Button onClick={() => toggleSuppress([id])}>{op.enabled ? "Suppress" : "Unsuppress"}</Button>
          <Button onClick={() => duplicateSelected([id])}>Duplicate</Button>
          <Button onClick={() => void deleteSelected({ kind: "ops", ids: [id] })}>Delete</Button>
        </div>
      </Head>
      {opProblem(op) && <p className="sp-error">{opProblem(op)}</p>}
      {limits.length > 0 && <p className="sp-note sp-warn">Editing here resets: {limits.join("; ")}.</p>}
      <Tabs id={`op-${id}-tabs`} label="Operation settings" value={tab} onChange={setTab} tabs={OP_TABS.map((t) => ({ value: t, label: t }))} />
      <div id={`op-${id}-tabs-panel`} role="tabpanel" aria-labelledby={`op-${id}-tabs-${tab}`} className="sp-tabpanel">
        {tab === "Tool" && (
          <div className="sp-note sp-tool-card">
            {tool ? (
              <>
                <b>{toolLabel(tool)}</b> — {tool.name}
                <br />S{tool.feeds.rpm} · F{tool.feeds.cut} · plunge {tool.feeds.plunge} · ramp {tool.feeds.ramp} mm/min{" "}
                <Button className="ss-btn-quiet" onClick={() => st().select({ kind: "tool", id: tool.id })}>
                  Edit tool
                </Button>
              </>
            ) : (
              "No tool: choose one below."
            )}
          </div>
        )}
        {tab === "Geometry" && (
          <div className="sp-geom">
            {kind.geometry !== "none" && <ModelGeometry op={op} setup={f.setup} />}
            {kind.geometry === "none" ? (
              <p className="sp-note">None needed: faces the whole stock outline.</p>
            ) : (
              <>
                {(op.model_refs?.length ?? 0) > 0 && !op.geometry_refs.length && (
                  <Label as="h3">From the drawing</Label>
                )}
                <p className={op.geometry_refs.length || op.model_refs?.length ? "sp-note" : "sp-note sp-warn"}>
                  {op.geometry_refs.length
                    ? `${op.geometry_refs.length} profile(s): ${op.geometry_refs.map((r) => `#${r}`).join(", ")}.`
                    : `No geometry yet.`}{" "}
                  {geometryEdit === id ? `Click ${what} in the view to add or remove them.` : ""}
                </p>
                {kind.note && <p className="sp-note">{kind.note}</p>}
                <div className="sp-row">
                  <Button
                    disabled={!picked.length}
                    title={picked.length ? undefined : "Pick profiles in the view first (with no operation selected)"}
                    onClick={() => attempt(() => st().exec(`Edit ${op.name}: geometry`, (p) => setGeometryRefs(p, id, picked)))}
                  >
                    Use the {picked.length} picked profile(s)
                  </Button>
                  <Button
                    disabled={!op.geometry_refs.length}
                    onClick={() => attempt(() => st().exec(`Edit ${op.name}: geometry`, (p) => setGeometryRefs(p, id, [])))}
                  >
                    Clear
                  </Button>
                </div>
              </>
            )}
          </div>
        )}
        {tab === "Heights" && <HeightsDiagram heights={op.heights} setup={setup} />}
        {shown.length > 0 ? (
          <SpecForm id={`op-${id}-${tab}`} specs={specs} values={values} show={shown} onCommit={commit} />
        ) : (
          tab !== "Tool" && tab !== "Geometry" && <p className="sp-note">Nothing to set here for a {kind.title}.</p>
        )}
      </div>
    </div>
  );
}

function MultiOpInspector({ ids }: { ids: number[] }) {
  const project = useProject((x) => x.project);
  return (
    <div className="sp-insp">
      <Head kind="Operations" title={describe(project, { kind: "ops", ids })}>
        <p className="sp-note">Drag them in the tree to move them together.</p>
      </Head>
      <div className="sp-row">
        <Button onClick={() => generateOps(ids)}>Generate</Button>
        <Button onClick={() => toggleSuppress(ids)}>Suppress / unsuppress</Button>
        <Button onClick={() => duplicateSelected(ids)}>Duplicate</Button>
        <Button onClick={() => void deleteSelected({ kind: "ops", ids })}>Delete</Button>
      </div>
    </div>
  );
}
