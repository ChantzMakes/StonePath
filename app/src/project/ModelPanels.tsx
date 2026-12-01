// Inspector panels for 3D models (M2 plan, step 3): a model's own facts,
// the Models list, and a setup's model section (which model, which way up,
// the stock around it). Each change is one undoable command; "Pick top
// face" and "Pick point" wait for a click in the view.

import { useEffect, useState } from "react";
import type { AxisDir, ModelRef, Orientation, P3, Setup, StockMode } from "../model";
import { faceInfo } from "../models/mesh";
import { importModel, replaceModelFile } from "../models/importer";
import { openFindFeatures } from "./FindFeatures";
import { meshOf, useModels } from "../models/store";
import { Button, Label, Seg, StatusBadge } from "../ui/components";
import { attempt, toast } from "../ui/toast";
import { useView } from "../viewport/store";
import { deleteSelected } from "./actions";
import { editSetup, setModelVisible, setPlacement } from "./commands";
import { AXIS_LABELS, corners, makePlacement, stockModeError } from "./placement";
import { useProject, type ModelPick } from "./store";

const st = () => useProject.getState();
/** Stable empty list: a selector must not return a new array each call. */
const NO_MODELS: ModelRef[] = [];
const round = (v: number) => Math.round(v * 1000) / 1000;
const size = (m: ModelRef) =>
  `${round(m.bbox.max.x - m.bbox.min.x)} × ${round(m.bbox.max.y - m.bbox.min.y)} × ${round(m.bbox.max.z - m.bbox.min.z)} mm`;

// ----------------------------------------------------------------- model ----

export function ModelInspector({ id }: { id: number }) {
  const m = useProject((s) => s.project.models?.find((x) => x.id === id));
  const entry = useModels((s) => s.entries[id]);
  const setups = useProject((s) => s.project.setups);
  const users = setups.filter((s) => s.placement?.model_id === id);
  if (!m) return null;
  const mesh = entry?.state === "ready" ? entry.mesh : null;
  return (
    <div className="sp-insp">
      <header className="sp-insp-head">
        <Label>Model</Label>
        <h2 className="sp-insp-title">{m.name}</h2>
        <p className="sp-note" title={m.path}>
          {m.path}
        </p>
      </header>
      {entry?.state === "loading" && <p className="sp-note">Loading: {entry.stage}…</p>}
      {entry?.state === "failed" && (
        <p className="sp-messages">
          <StatusBadge status="alarm">Not loaded</StatusBadge> <span>{entry.error}</span>
        </p>
      )}
      <dl className="sp-facts">
        <dt>Kind</dt>
        <dd>{m.kind === "Brep" ? "Solid (STEP): faces and edges are the file's own" : "Mesh: faces are groups of coplanar triangles"}</dd>
        <dt>Size</dt>
        <dd>{size(m)}</dd>
        <dt>Units</dt>
        <dd>
          {m.units === "inch" ? "inch" : "mm"}
          {m.units_assumed ? " (chosen on import: the file doesn't say)" : " (from the file)"}
        </dd>
        {mesh && (
          <>
            <dt>Faces</dt>
            <dd>{mesh.faceCount}</dd>
            <dt>Edges</dt>
            <dd>{mesh.edgeCount}</dd>
            <dt>Triangles</dt>
            <dd>{mesh.indices.length / 3}</dd>
          </>
        )}
        <dt>Machined by</dt>
        <dd>{users.length ? users.map((s) => s.name).join(", ") : "No setup yet: choose it in a setup's Model section"}</dd>
      </dl>
      <div className="sp-row">
        <Button
          aria-pressed={m.visible}
          onClick={() => attempt(() => st().exec(`${m.visible ? "Hide" : "Show"} ${m.name}`, (q) => setModelVisible(q, id, !m.visible)))}
        >
          {m.visible ? "Hide in view" : "Show in view"}
        </Button>
        <Button onClick={() => void deleteSelected({ kind: "model", id })} disabled={users.length > 0} title={users.length ? "Setups machine this model" : undefined}>
          Remove
        </Button>
      </div>
      <div className="sp-row">
        <Button onClick={() => void openFindFeatures(id)} disabled={!users.length} title={users.length ? "Pockets, holes and the outline, seen from above" : "Place the model in a setup first"}>
          Find features…
        </Button>
        <Button onClick={() => void replaceModelFile(id)} title="Read another file for this model and find every selection on it again">
          Replace model…
        </Button>
      </div>
    </div>
  );
}

/** The Models part of the Models inspector: list and Import. */
export function ModelList() {
  const models = useProject((s) => s.project.models ?? NO_MODELS);
  const importing = useModels((s) => s.importing);
  return (
    <>
      <div className="sp-row">
        <Button primary={!models.length} onClick={() => void importModel()} disabled={!!importing}>
          Import model…
        </Button>
        <span className="sp-note">STEP, STL, 3MF or OBJ</span>
      </div>
      {models.length > 0 && (
        <ul className="sp-model-list">
          {models.map((m) => (
            <li key={m.id}>
              <button type="button" className="ss-btn ss-btn-quiet" onClick={() => st().select({ kind: "model", id: m.id })}>
                {m.name}
              </button>
              <span className="sp-note">{size(m)}</span>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

// ------------------------------------------------------- setup placement ----

const AXES = Object.keys(AXIS_LABELS) as AxisDir[];

/** Points whose box is the model's, for placing it: the mesh, or (for an
 *  axis orientation only) the corners of its box while it loads. */
function pointsFor(m: ModelRef, o: Orientation) {
  const mesh = meshOf(m.id);
  if (mesh) return mesh.positions;
  if (o.type === "Axis") return corners(m.bbox);
  throw new Error(`${m.name} is still loading. Try again when it shows in the view.`);
}

/** Place model `m` in setup `index` (one command). */
export function applyPlacement(index: number, label: string, m: ModelRef, orientation: Orientation, mode: StockMode): boolean {
  return attempt(() => {
    const r = makePlacement(m.id, orientation, mode, pointsFor(m, orientation));
    st().exec(label, (q) => setPlacement(q, index, r.placement, r.stock));
  });
}

/** The orientation that puts face `face` of model `m` on top. */
export function faceUp(m: ModelRef, face: number): Orientation {
  const mesh = meshOf(m.id);
  if (!mesh) throw new Error(`${m.name} is still loading`);
  const n = faceInfo(mesh, face).normal;
  return { type: "Face", face, normal: n };
}

function orientationText(o: Orientation): string {
  return o.type === "Axis" ? AXIS_LABELS[o.up] : `Face ${o.face} on top`;
}

export function SetupModelSection({ index }: { index: number }) {
  const s = useProject((x) => x.project.setups[index]);
  const models = useProject((x) => x.project.models ?? NO_MODELS);
  const picks = useProject((x) => x.modelPicks);
  const request = useView((v) => v.request);
  const placement = s.placement ?? null;
  const model = placement ? (models.find((m) => m.id === placement.model_id) ?? null) : null;

  const choose = (v: string) => {
    if (v === "") {
      if (placement) attempt(() => st().exec(`${s.name}: no model`, (q) => setPlacement(q, index, null)));
      return;
    }
    const m = models.find((x) => String(x.id) === v);
    if (!m) return;
    // The stock starts as the model's box; enter the allowances below.
    applyPlacement(index, `${s.name}: machine ${m.name}`, m, { type: "Axis", up: "PosZ" }, { type: "Relative", side: 0, top: 0, bottom: 0 });
  };

  const pickTop = () => {
    if (!placement || !model) return;
    const done = (p: ModelPick) => {
      if (p.kind !== "face") return;
      if (p.model !== model.id) return toast(`Pick a face of ${model.name}, the model this setup machines`, "error");
      attempt(() => {
        const o = faceUp(model, p.id);
        applyPlacement(index, `${s.name}: face ${p.id} on top`, model, o, placement.stock);
      });
    };
    const sel = picks.filter((p) => p.kind === "face" && p.model === model.id);
    if (sel.length === 1) return done(sel[0]);
    useView.getState().requestPick({ filter: "faces", prompt: `Click the face of ${model.name} that should face up`, done });
  };

  return (
    <section className="sp-insp-group" aria-labelledby={`setup-${index}-model`}>
      <Label as="h3" id={`setup-${index}-model`}>
        Model
      </Label>
      <div className="sp-row">
        <label htmlFor={`setup-${index}-model-choice`} className="sp-note">
          Machine
        </label>
        <select
          id={`setup-${index}-model-choice`}
          className="ss-input"
          value={placement ? String(placement.model_id) : ""}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="">The 2D drawing only</option>
          {models.map((m) => (
            <option key={m.id} value={String(m.id)}>
              {m.name}
            </option>
          ))}
        </select>
      </div>
      {!models.length && <p className="sp-note">Import a 3D model (File ▸ Import model…) to machine it in this setup.</p>}
      {placement && model && (
        <>
          <div className="sp-row">
            <label htmlFor={`setup-${index}-up`} className="sp-note">
              Up
            </label>
            <select
              id={`setup-${index}-up`}
              className="ss-input"
              value={placement.orientation.type === "Axis" ? placement.orientation.up : "face"}
              onChange={(e) =>
                e.target.value !== "face" &&
                applyPlacement(index, `${s.name}: ${AXIS_LABELS[e.target.value as AxisDir]}`, model, { type: "Axis", up: e.target.value as AxisDir }, placement.stock)
              }
            >
              {AXES.map((a) => (
                <option key={a} value={a}>
                  {AXIS_LABELS[a]}
                </option>
              ))}
              {placement.orientation.type === "Face" && <option value="face">{orientationText(placement.orientation)}</option>}
            </select>
            <Button onClick={pickTop} aria-pressed={request?.filter === "faces"} title="Click a face in the view to put it on top (or select one face first)">
              Pick top face
            </Button>
          </div>
          <StockModeForm key={`${index}:${JSON.stringify(placement.stock)}`} setup={s} index={index} model={model} />
        </>
      )}
    </section>
  );
}

type Draft = Record<"side" | "top" | "bottom" | "sx" | "sy" | "sz" | "ox" | "oy" | "oz", string>;

function draftOf(mode: StockMode): Draft {
  const r = mode.type === "Relative" ? mode : null;
  const f = mode.type === "Fixed" ? mode : null;
  const t = (v: number | undefined) => (v === undefined ? "" : String(round(v)));
  return {
    side: t(r?.side),
    top: t(r?.top),
    bottom: t(r?.bottom),
    sx: t(f?.size.x),
    sy: t(f?.size.y),
    sz: t(f?.size.z),
    ox: t(f?.offset.x),
    oy: t(f?.offset.y),
    oz: t(f?.offset.z),
  };
}

const num = (v: string) => (v.trim() === "" ? NaN : Number(v));

function modeOf(type: StockMode["type"], d: Draft): StockMode {
  return type === "Relative"
    ? { type, side: num(d.side), top: num(d.top), bottom: num(d.bottom) }
    : { type, size: { x: num(d.sx), y: num(d.sy), z: num(d.sz) }, offset: { x: num(d.ox), y: num(d.oy), z: num(d.oz) } };
}

/** Stock around the placed model: allowances, or a fixed block with the
 *  model's position in it. Applied when a field is left or Enter pressed. */
function StockModeForm({ setup, index, model }: { setup: Setup; index: number; model: ModelRef }) {
  const placement = setup.placement!;
  const [type, setType] = useState<StockMode["type"]>(placement.stock.type);
  const [d, setD] = useState<Draft>(() => draftOf(placement.stock));
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => setErr(null), [type]);

  const apply = (t = type, draft = d) => {
    const mode = modeOf(t, draft);
    const e = stockModeError(placement.model_box, mode);
    setErr(e);
    if (e || JSON.stringify(mode) === JSON.stringify(placement.stock)) return;
    applyPlacement(index, `${setup.name}: stock`, model, placement.orientation, mode);
  };
  const switchTo = (t: StockMode["type"]) => {
    setType(t);
    if (t === "Fixed" && d.sx === "") {
      // Start from the current stock block, so the switch changes nothing.
      const k = setup.stock;
      const b = placement.model_box;
      const next = {
        ...d,
        sx: String(round(k.size.x)),
        sy: String(round(k.size.y)),
        sz: String(round(k.size.z)),
        ox: String(round(b.min.x - k.min_corner.x)),
        oy: String(round(b.min.y - k.min_corner.y)),
        oz: String(round(b.min.z - k.min_corner.z)),
      };
      setD(next);
      apply(t, next);
    } else if (t === "Relative" && d.side === "") {
      setErr("Enter the stock allowances");
    } else apply(t);
  };
  const field = (key: keyof Draft, label: string) => (
    <label className="sp-stock-field">
      <span className="sp-note">{label}</span>
      <input
        className="ss-input sp-short"
        inputMode="decimal"
        value={d[key]}
        aria-label={label}
        aria-invalid={!!err}
        onChange={(e) => setD({ ...d, [key]: e.target.value })}
        onBlur={() => apply()}
        onKeyDown={(e) => e.key === "Enter" && apply()}
      />
      <span className="ss-field-unit">mm</span>
    </label>
  );
  return (
    <div className="sp-stock-mode">
      <Seg
        label="Stock"
        value={type}
        onChange={switchTo}
        options={[
          { value: "Relative", label: "Around the model", title: "Stock = the model's box plus allowances" },
          { value: "Fixed", label: "Fixed size", title: "A stock block of known size, with the model's position in it" },
        ]}
      />
      {type === "Relative" ? (
        <div className="sp-stock-grid">
          {field("side", "Sides")}
          {field("top", "Top")}
          {field("bottom", "Bottom")}
        </div>
      ) : (
        <div className="sp-stock-grid">
          {field("sx", "Size X")}
          {field("sy", "Size Y")}
          {field("sz", "Size Z")}
          {field("ox", "Model at X")}
          {field("oy", "Model at Y")}
          {field("oz", "Model at Z")}
        </div>
      )}
      {err && (
        <p className="ss-field-error" role="alert">
          {err}
        </p>
      )}
      <p className="sp-note">
        Stock {round(setup.stock.size.x)} × {round(setup.stock.size.y)} × {round(setup.stock.size.z)} mm; model top at Z 0.
      </p>
    </div>
  );
}

// ------------------------------------------------------------ WCS point ----

/** Wait for a point click in the view and make it the setup's WCS zero. */
export function pickWcsPoint(index: number) {
  const s = st().project.setups[index];
  const sel = st().modelPicks.filter((p) => p.kind === "point");
  const use = (point: P3) =>
    attempt(() => st().exec(`${s.name}: WCS zero at a picked point`, (q) => editSetup(q, index, { ...q.setups[index], wcs_origin: "Point", wcs_point: point })));
  if (sel.length === 1 && sel[0].kind === "point") return use(sel[0].point);
  useView.getState().requestPick({
    filter: "points",
    prompt: "Click the point for WCS zero (corners snap)",
    done: (p) => p.kind === "point" && use(p.point),
  });
}
