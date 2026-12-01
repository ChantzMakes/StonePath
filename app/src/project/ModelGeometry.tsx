// The Geometry tab's model selections (M2 plan, step 4): one slot per kind
// an operation type takes ("Floor faces", "Holes", …), each with chips for
// what is selected. Activating a slot makes the view pick only that kind
// and shows what to click; clicks then add or remove (Shift adds, Ctrl
// removes, a plain click toggles) until the slot is closed or Esc is
// pressed. The silhouette and sections are taken whole with a button.

import { useEffect, useState } from "react";
import type { Operation } from "../model";
import { Button, Chip, Field, Label } from "../ui/components";
import { errText, toast } from "../ui/toast";
import { useView } from "../viewport/store";
import { chipsOf, clearSlot, pickIntoSlot, setSlot, setupModel, slotsFor, type Slot, type SlotKind } from "./modelgeom";
import { useProject } from "./store";

const report = (e: unknown) => toast(errText(e), "error");

export function ModelGeometry({ op, setup }: { op: Operation; setup: number }) {
  const project = useProject((s) => s.project);
  const [active, setActive] = useState<SlotKind | null>(null);
  const [sectionZ, setSectionZ] = useState("");
  const id = op.id ?? 0;
  const slots = slotsFor(op.type);
  const request = useView((s) => s.request);
  // The slot closes when its pick request ends (Esc, another request).
  useEffect(() => {
    if (active && !request?.keep) setActive(null);
  }, [request, active]);
  // Close the slot when the tab or the operation goes away.
  useEffect(
    () => () => {
      if (useView.getState().request?.keep) useView.getState().requestPick(null);
    },
    [id],
  );
  if (!slots.length) return null;
  const sm = setupModel(project, setup);
  if (typeof sm === "string")
    return (
      <div className="sp-slots">
        <Label as="h3">From the 3D model</Label>
        <p className="sp-note">{sm}</p>
      </div>
    );

  const open = (slot: Slot) => {
    if (active === slot.kind) {
      useView.getState().requestPick(null);
      return;
    }
    useView.getState().requestPick({
      filter: slot.filter!,
      prompt: `${op.name}: ${slot.prompt}`,
      keep: true,
      done: (_p, all, mods) => void pickIntoSlot(id, slot, all, mods).catch(report),
    });
    setActive(slot.kind);
  };

  return (
    <div className="sp-slots" aria-label="Geometry from the 3D model">
      <Label as="h3">From {sm.model.name}</Label>
      {slots.map((slot) => {
        const ref = op.model_refs?.find((r) => r.kind.type === slot.kind) ?? null;
        const chips = ref ? chipsOf(ref, sm.transform) : [];
        const on = active === slot.kind;
        const headId = `slot-${id}-${slot.kind}`;
        return (
          <section key={slot.kind} className={on ? "sp-slot is-active" : "sp-slot"} aria-labelledby={headId}>
            <div className="sp-slot-head">
              <Label as="h3" id={headId}>
                {slot.label}
              </Label>
              {slot.filter && (
                <Button aria-pressed={on} primary={on} onClick={() => open(slot)} title={slot.prompt}>
                  {on ? "Done" : chips.length ? "Change in view" : "Select in view"}
                </Button>
              )}
              {slot.kind === "Silhouette" && (
                <Button onClick={() => void setSlot(id, "Silhouette", []).catch(report)}>{ref ? "Take again" : "Take silhouette"}</Button>
              )}
            </div>
            {slot.kind === "Section" && (
              <div className="sp-row">
                <Field
                  id={`${headId}-z`}
                  label="Section at Z"
                  unit="mm"
                  value={sectionZ}
                  onChange={setSectionZ}
                  hint="Setup Z: 0 is the model top, negative is down"
                />
                <Button
                  disabled={!/^\s*[+-]?(\d+(\.\d*)?|\.\d+)\s*$/.test(sectionZ)}
                  onClick={() => void setSlot(id, "Section", [], Number(sectionZ)).catch(report)}
                >
                  Take section
                </Button>
              </div>
            )}
            {ref?.missing && <p className="sp-error">{ref.missing}</p>}
            {chips.length > 0 ? (
              <div className="sp-chips" role="list" aria-label={`${slot.label} selected`}>
                {chips.map((c, i) => (
                  <span role="listitem" key={`${c.id ?? "all"}-${i}`}>
                    <Chip
                      problem={ref?.missing ?? undefined}
                      removeLabel={`Remove ${c.label}`}
                      onRemove={() =>
                        c.id === null
                          ? clearSlot(id, slot.kind)
                          : void setSlot(id, slot.kind, (ref?.ids ?? []).filter((x) => x !== c.id)).catch(report)
                      }
                    >
                      {c.label}
                      {c.approximate ? " · approximate" : ""}
                    </Chip>
                  </span>
                ))}
              </div>
            ) : (
              <p className="sp-note">{on ? slot.prompt : "Nothing selected."}</p>
            )}
          </section>
        );
      })}
    </div>
  );
}
