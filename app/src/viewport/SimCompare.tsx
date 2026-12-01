// Simulate ▸ Compare with model (M2 plan, step 4): the simulated stock, as
// it is at the current playback time, against the model the setup machines.
// The stock surface is coloured per cell: leftover (stock still above the
// model) in `hold`, gouges (cut below it) in `alarm`, matching in `run`.
// The legend names each with its cell count and largest depth, so colour is
// never the only cue. Playing on changes the stock and ends the comparison;
// the legend then offers to compare again.

import { create } from "zustand";
import { backend, type SimComparison } from "../backend";
import { setupModel } from "../project/modelgeom";
import { useProject } from "../project/store";
import { Button } from "../ui/components";
import { errText, toast } from "../ui/toast";
import { viewApi } from "./api";
import { decodeHeights } from "./sim";

interface CompareState {
  /** The comparison shown, or the last one (when stale). */
  result: SimComparison | null;
  /** The stock has changed since: the colours were taken off. */
  stale: boolean;
  busy: boolean;
}

export const useSimCompare = create<CompareState>(() => ({ result: null, stale: false, busy: false }));

/** Whether the shown setup's model can be compared with (placed and loaded). */
export function canCompare(): string | null {
  const s = useProject.getState();
  const sm = setupModel(s.project, s.setupIndex);
  return typeof sm === "string" ? sm : null;
}

/** Compare the running simulation's stock with the model and colour it. */
export async function compareWithModel() {
  const s = useProject.getState();
  const sm = setupModel(s.project, s.setupIndex);
  if (typeof sm === "string") {
    toast(sm, "error");
    return;
  }
  useSimCompare.setState({ busy: true });
  try {
    const r = await (await backend()).simCompare(sm.hash, sm.transform);
    viewApi.setCompare(decodeHeights(r.delta));
    useSimCompare.setState({ result: r, stale: false });
  } catch (e) {
    toast(errText(e), "error");
  } finally {
    useSimCompare.setState({ busy: false });
  }
}

/** Take the comparison off (Hide, or the simulation closed). */
export function clearCompare() {
  viewApi.setCompare(null);
  useSimCompare.setState({ result: null, stale: false });
}

/** The viewport saw the stock change under a comparison. */
export function compareStale() {
  if (useSimCompare.getState().result) useSimCompare.setState({ stale: true });
}

const mm = (v: number) => `${v.toFixed(3)} mm`;

/** The legend: what each colour means, with counts. */
export function CompareKeys({ r }: { r: SimComparison }) {
  const total = r.nx * r.ny;
  return (
    <>
      <span className="sp-compare-key">
        <span className="sp-compare-swatch is-leftover" aria-hidden="true" />
        Leftover: {r.leftover_cells ? `${r.leftover_cells} cells, up to ${mm(r.max_leftover)}` : "none"}
      </span>
      <span className="sp-compare-key">
        <span className="sp-compare-swatch is-gouge" aria-hidden="true" />
        Gouges: {r.gouge_cells ? `${r.gouge_cells} cells, up to ${mm(r.max_gouge)} deep` : "none"}
      </span>
      <span className="sp-compare-key">
        <span className="sp-compare-swatch is-ok" aria-hidden="true" />
        Matches the model: {total - r.leftover_cells - r.gouge_cells} cells
      </span>
    </>
  );
}

/** Overlay in the view while a comparison is shown. */
export function CompareLegend() {
  const { result, stale, busy } = useSimCompare();
  if (!result) return null;
  return (
    <div className="sp-compare sp-compare-panel" role="group" aria-label="Stock against the model">
      <strong>Stock against the model</strong>
      {stale ? (
        <p className="sp-note">The simulation has moved on since this comparison.</p>
      ) : (
        <CompareKeys r={result} />
      )}
      <div className="sp-row">
        {stale && (
          <Button onClick={() => void compareWithModel()} disabled={busy}>
            Compare again
          </Button>
        )}
        <Button onClick={clearCompare}>{stale ? "Close" : "Hide comparison"}</Button>
      </div>
    </div>
  );
}
