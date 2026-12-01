// "Find features" (M2 plan, step 4): what the placed model suggests
// machining, from the model's context menu. It only suggests: "Create
// operation" opens the new-operation form with the selection filled in and
// the bottom measured from it; the tool, depths, stepovers and feeds stay
// blank until the user fills them in.

import type { Feature } from "../backend";
import type { Project } from "../model";
import { Button } from "../ui/components";
import { answerDialog, ask } from "../ui/Dialog";
import { errText, toast } from "../ui/toast";
import { OP_KINDS } from "./opkinds";
import { describeFeature, findFeatures, suggestionRef, suggestionsOf, type Suggestion } from "./modelgeom";
import { useProject } from "./store";

const KIND: Record<Feature["type"], string> = { Pocket: "Pocket", Holes: "Holes", Outline: "Outline" };

/** The setup to look in for model `id`: the shown one if it machines the
 *  model, else the first that does. */
export function setupFor(p: Project, id: number, shown: number): number | null {
  if (p.setups[shown]?.placement?.model_id === id) return shown;
  const i = p.setups.findIndex((s) => s.placement?.model_id === id);
  return i >= 0 ? i : null;
}

export function FeatureList(props: { features: Feature[]; onCreate: (s: Suggestion) => void }) {
  if (!props.features.length) return <p className="sp-note">No pockets, holes or outline found from above in this setup.</p>;
  return (
    <ul className="sp-features" aria-label="Features found">
      {props.features.map((f, i) => (
        <li key={i} className="sp-feature">
          <span className="sp-feature-kind">{KIND[f.type]}</span>
          <span className="sp-note">{describeFeature(f)}</span>
          <div className="sp-row">
            {suggestionsOf(f).map((s) => (
              <Button key={s.label} onClick={() => props.onCreate(s)} title={`New ${OP_KINDS[s.type].title} with this selection`}>
                Create operation: {s.label}
              </Button>
            ))}
          </div>
        </li>
      ))}
    </ul>
  );
}

/** Model ▸ Find features: list them; one may become a new operation form. */
export async function openFindFeatures(modelId: number) {
  const st = useProject.getState();
  const p = st.project;
  const model = p.models?.find((m) => m.id === modelId);
  if (!model) return;
  const setup = setupFor(p, modelId, st.setupIndex);
  if (setup === null) {
    toast(`Place ${model.name} in a setup first: select the setup, then choose it under Model.`, "error");
    return;
  }
  let features: Feature[];
  try {
    features = await findFeatures(setup);
  } catch (e) {
    toast(errText(e), "error");
    return;
  }
  const chosen = await ask<Suggestion>({
    title: `Features of ${model.name}`,
    body: (
      <>
        <p className="sp-note">
          Seen from above in {p.setups[setup].name}. Nothing is created until you choose an operation and fill in its form.
        </p>
        <FeatureList features={features} onCreate={(s) => answerDialog(s)} />
      </>
    ),
    actions: [],
    cancel: "Close",
  });
  if (!chosen) return;
  try {
    const ref = await suggestionRef(setup, chosen);
    useProject.getState().select({
      kind: "newop",
      type: chosen.type,
      setup,
      from: { refs: [ref], values: { name: chosen.label, depth_from: chosen.depthFrom, depth_below: 0 } },
    });
  } catch (e) {
    toast(errText(e), "error");
  }
}
