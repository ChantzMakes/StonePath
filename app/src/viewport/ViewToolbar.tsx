// The viewport toolbar (selection filter, projection, fit, simulate) and the
// move-kind legend (each kind can be hidden; leads and ramps included; "All
// paths" shows every operation's toolpaths while some are selected).

import { MOVE_KINDS } from "../model";
import { legacy } from "../project/bridge";
import { Button, Seg } from "../ui/components";
import { viewApi } from "./api";
import { KIND_TOKENS } from "./colors";
import { FILTER_HINTS, useView, type PickFilter, type Projection } from "./store";

const FILTERS: { value: PickFilter; label: string; title: string }[] = [
  { value: "faces", label: "Faces", title: FILTER_HINTS.faces },
  { value: "edges", label: "Edges", title: FILTER_HINTS.edges },
  { value: "loops", label: "Loops", title: FILTER_HINTS.loops },
  { value: "points", label: "Points", title: FILTER_HINTS.points },
];

const PROJECTIONS: { value: Projection; label: string; title: string }[] = [
  { value: "perspective", label: "Persp", title: "Perspective projection" },
  { value: "orthographic", label: "Ortho", title: "Orthographic projection" },
];

export function ViewToolbar() {
  const v = useView();
  return (
    <div className="sp-view-toolbar" role="toolbar" aria-label="View">
      <Seg label="Select" options={FILTERS} value={v.filter} onChange={v.setFilter} />
      <Seg label="Projection" options={PROJECTIONS} value={v.projection} onChange={v.setProjection} />
      <Button onClick={() => viewApi.fit()} title="Frame everything (F)">
        Fit
      </Button>
      <Button onClick={() => legacy.startSim()} title="Remove stock along the toolpaths of the shown setup and play it back">
        Simulate
      </Button>
    </div>
  );
}

/** Which move kinds show (bottom of the view, above the hint). */
export function MoveLegend() {
  const hidden = useView((s) => s.hiddenKinds);
  const setKindVisible = useView((s) => s.setKindVisible);
  const showAll = useView((s) => s.showAllPaths);
  const setShowAll = useView((s) => s.setShowAllPaths);
  return (
    <div className="sp-view-legend" role="group" aria-label="Moves shown">
      <label className="legend" title="Show every operation's toolpaths, not only the selected ones'">
        <input type="checkbox" checked={showAll} onChange={(e) => setShowAll(e.target.checked)} />
        All paths
      </label>
      {MOVE_KINDS.map((k) => (
        <label key={k} className="legend">
          <input type="checkbox" checked={!hidden.includes(k)} onChange={(e) => setKindVisible(k, e.target.checked)} />
          <span className="swatch" style={{ background: `var(--${KIND_TOKENS[k]})` }} />
          {k}
        </label>
      ))}
    </div>
  );
}
