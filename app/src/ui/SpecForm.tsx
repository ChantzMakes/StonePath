// A form from field specs (forms.ts) in the `ss-field` layout: label, input,
// unit, and an inline error or hint under it.
//
// Live mode (default): a field is committed when it loses focus or on Enter
// (selects and checkboxes at once). The whole record is parsed so the
// caller can rebuild its object; a field error, or the error `onCommit`
// returns, is shown under the field and nothing changes.
// Draft mode (`submit`): nothing is committed until the submit button.
//
// `show` limits which fields are drawn (inspector tabs); the others still
// take part in parsing with their current values.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { parseFields, toRaw, visible, type FieldSpec, type RawValues, type Values } from "../forms";
import { Button } from "./components";

export interface SpecFormProps {
  id: string;
  specs: FieldSpec[];
  /** Current values (model values, as the *ToValues functions give). */
  values: object;
  /** Keys to draw (default: all). */
  show?: string[];
  /** Apply parsed values. Return an error to show (and keep the edit). */
  onCommit(values: Values, key: string | null): string | null;
  /** Draft mode: label of the submit button. */
  submit?: string;
  /** Content after a field (e.g. a note), by key. */
  after?: Record<string, ReactNode>;
}

export function SpecForm(props: SpecFormProps) {
  const base = useMemo(() => toRaw(props.specs, props.values), [props.specs, props.values]);
  const baseKey = JSON.stringify(base);
  const [draft, setDraftState] = useState<RawValues>({});
  // The latest edits, for handlers that run before the next render.
  const latest = useRef<RawValues>({});
  const setDraft = (d: RawValues) => {
    latest.current = d;
    setDraftState(d);
  };
  const [errors, setErrors] = useState<Record<string, string>>({});
  // New values from outside (a commit, undo, another selection) replace edits.
  useEffect(() => {
    setDraft({});
    setErrors({});
  }, [baseKey, props.id]);
  const raw: RawValues = { ...base, ...draft };
  const shown = props.show ? props.specs.filter((s) => props.show!.includes(s.key)) : props.specs;

  const commit = (key: string | null, r: RawValues = { ...base, ...latest.current }) => {
    const changed = Object.keys(r).some((k) => r[k] !== base[k]);
    if (!changed && key !== null) return;
    const parsed = parseFields(props.specs, r);
    // Only fields that can be seen report errors; a hidden one blocks with a general error.
    const errs: Record<string, string> = {};
    for (const s of props.specs) {
      const e = parsed.errors[s.key];
      if (!e || !visible(s, r)) continue;
      if (shown.includes(s)) errs[s.key] = e;
      else errs._form = `${s.label}: ${e}`;
    }
    if (Object.keys(errs).length) return setErrors(errs);
    const msg = props.onCommit(parsed.values, key);
    setErrors(msg ? { [key ?? "_form"]: msg } : {});
  };
  const edit = (key: string, v: string | boolean, now = false) => {
    const next = { ...latest.current, [key]: v };
    setDraft(next);
    setErrors((e) => {
      const { [key]: _gone, ...rest } = e;
      return rest;
    });
    if (now && !props.submit) commit(key, { ...base, ...next });
  };

  return (
    <form
      className="sp-form"
      noValidate
      onSubmit={(e) => {
        e.preventDefault();
        commit(null);
      }}
    >
      {shown
        .filter((s) => visible(s, raw))
        .map((s) => {
          const id = `${props.id}-${s.key}`;
          const err = errors[s.key];
          const errId = err ? `${id}-err` : undefined;
          let control: ReactNode;
          if (s.type === "select")
            control = (
              <select
                id={id}
                className="ss-input"
                value={String(raw[s.key] || s.options[0]?.[0] || "")}
                aria-invalid={!!err}
                aria-describedby={errId}
                onChange={(e) => edit(s.key, e.target.value, true)}
              >
                {s.options.map(([v, l]) => (
                  <option key={v} value={v}>
                    {l}
                  </option>
                ))}
              </select>
            );
          else if (s.type === "checkbox")
            control = (
              <input
                id={id}
                type="checkbox"
                className="sp-check"
                checked={raw[s.key] === true}
                aria-describedby={errId}
                onChange={(e) => edit(s.key, e.target.checked, true)}
              />
            );
          else
            control = (
              <input
                id={id}
                className="ss-input"
                inputMode={s.type === "number" ? "decimal" : undefined}
                value={String(raw[s.key] ?? "")}
                aria-invalid={!!err}
                aria-describedby={errId}
                onChange={(e) => edit(s.key, e.target.value)}
                onBlur={() => !props.submit && commit(s.key)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !props.submit) {
                    e.preventDefault();
                    commit(s.key);
                  } else if (e.key === "Escape" && s.key in latest.current) {
                    e.stopPropagation();
                    const { [s.key]: _x, ...rest } = latest.current;
                    setDraft(rest);
                    setErrors({});
                  }
                }}
              />
            );
          return (
            <div key={s.key} className={`ss-field${err ? " is-invalid" : ""}`} data-key={s.key}>
              <label htmlFor={id}>{s.label}</label>
              <div className="ss-field-control">
                {control}
                {s.type === "number" && s.unit && <span className="ss-field-unit">{s.unit}</span>}
              </div>
              {err ? (
                <span className="ss-field-error" id={errId} role="alert">
                  {err}
                </span>
              ) : s.hint ? (
                <span className="ss-field-hint">{s.hint}</span>
              ) : null}
              {props.after?.[s.key]}
            </div>
          );
        })}
      {errors._form && (
        <p className="ss-field-error sp-form-error" role="alert">
          {errors._form}
        </p>
      )}
      {props.submit && (
        <div className="sp-form-actions">
          <Button primary type="submit">
            {props.submit}
          </Button>
        </div>
      )}
    </form>
  );
}
