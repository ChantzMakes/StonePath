// Small declarative forms: a list of field specs → DOM inputs → a typed,
// validated value record. Parsing is pure (see forms.test.ts).

export type FieldSpec =
  | {
      key: string;
      label: string;
      type: "number";
      unit?: string;
      hint?: string;
      int?: boolean;
      /** Value must be ≥ min. */
      min?: number;
      /** Value must be > gt. */
      gt?: number;
      /** Blank allowed (parsed as NaN) — only for fields that are unused in context. */
      optional?: boolean;
      /** Only shown / validated when this returns true for the current raw values. */
      when?: (raw: RawValues) => boolean;
    }
  | { key: string; label: string; type: "text"; hint?: string; required?: boolean; when?: (raw: RawValues) => boolean }
  | {
      key: string;
      label: string;
      type: "select";
      options: [string, string][];
      hint?: string;
      when?: (raw: RawValues) => boolean;
    }
  | { key: string; label: string; type: "checkbox"; hint?: string; when?: (raw: RawValues) => boolean };

export type RawValues = Record<string, string | boolean>;
export type Values = Record<string, string | number | boolean>;

export interface ParseResult {
  values: Values;
  errors: Record<string, string>;
}

const numberRe = /^[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/;

export function visible(spec: FieldSpec, raw: RawValues): boolean {
  return !spec.when || spec.when(raw);
}

export function parseFields(specs: FieldSpec[], raw: RawValues): ParseResult {
  const values: Values = {};
  const errors: Record<string, string> = {};
  for (const s of specs) {
    const r = raw[s.key];
    switch (s.type) {
      case "checkbox":
        values[s.key] = r === true;
        break;
      case "select":
        values[s.key] = String(r ?? s.options[0]?.[0] ?? "");
        break;
      case "text": {
        const t = String(r ?? "").trim();
        if (s.required && t === "") errors[s.key] = "required";
        values[s.key] = t;
        break;
      }
      case "number": {
        const t = String(r ?? "").trim();
        if (!visible(s, raw) || (t === "" && s.optional)) {
          values[s.key] = NaN;
          break;
        }
        if (t === "") {
          errors[s.key] = "required";
          break;
        }
        if (!numberRe.test(t)) {
          errors[s.key] = "not a number";
          break;
        }
        const v = Number(t);
        if (s.int && !Number.isInteger(v)) errors[s.key] = "must be a whole number";
        else if (s.gt !== undefined && !(v > s.gt)) errors[s.key] = `must be greater than ${s.gt}`;
        else if (s.min !== undefined && v < s.min) errors[s.key] = `must be at least ${s.min}`;
        values[s.key] = v;
        break;
      }
    }
  }
  return { values, errors };
}

export function toRaw(specs: FieldSpec[], values: object): RawValues {
  const v = values as Record<string, unknown>;
  const raw: RawValues = {};
  for (const s of specs) {
    const x = v[s.key];
    if (s.type === "checkbox") raw[s.key] = x === true;
    // Shown to 1e-6 so float noise (1.7100000000000002) doesn't appear.
    else if (typeof x === "number") raw[s.key] = Number.isNaN(x) ? "" : String(Math.round(x * 1e6) / 1e6);
    else raw[s.key] = x === undefined || x === null ? "" : String(x);
  }
  return raw;
}

export interface FormHandle {
  /** Validated values, or null (errors are shown next to the fields). */
  read(): Values | null;
  /** Current raw input values. */
  raw(): RawValues;
  set(key: string, value: string | boolean): void;
}

let formSeq = 0;

/** Render `specs` into `host` (replacing its contents). */
export function renderForm(host: HTMLElement, specs: FieldSpec[], initial: object): FormHandle {
  host.replaceChildren();
  const id = `f${++formSeq}`;
  const inputs = new Map<string, HTMLInputElement | HTMLSelectElement>();
  const rows = new Map<string, HTMLElement>();
  const errs = new Map<string, HTMLElement>();
  const raw0 = toRaw(specs, initial);

  for (const s of specs) {
    const row = document.createElement("label");
    row.className = `field field-${s.type}`;
    row.dataset.key = s.key;
    const name = document.createElement("span");
    name.className = "field-label";
    name.textContent = s.label;
    let input: HTMLInputElement | HTMLSelectElement;
    if (s.type === "select") {
      const sel = document.createElement("select");
      for (const [value, label] of s.options) {
        const o = document.createElement("option");
        o.value = value;
        o.textContent = label;
        sel.append(o);
      }
      sel.value = String(raw0[s.key] || s.options[0]?.[0] || "");
      input = sel;
    } else {
      const inp = document.createElement("input");
      if (s.type === "checkbox") {
        inp.type = "checkbox";
        inp.checked = raw0[s.key] === true;
      } else {
        inp.type = "text";
        if (s.type === "number") inp.inputMode = "decimal";
        inp.value = String(raw0[s.key] ?? "");
      }
      input = inp;
    }
    input.name = s.key;
    input.setAttribute("aria-label", s.label);
    input.id = `${id}-${s.key}`;
    const wrap = document.createElement("span");
    wrap.className = "field-input";
    wrap.append(input);
    if (s.type === "number" && s.unit) {
      const u = document.createElement("span");
      u.className = "unit";
      u.textContent = s.unit;
      wrap.append(u);
    }
    const err = document.createElement("span");
    err.className = "field-error";
    if (s.type === "checkbox") row.append(wrap, name, err);
    else row.append(name, wrap, err);
    if (s.hint) {
      const h = document.createElement("span");
      h.className = "field-hint";
      h.textContent = s.hint;
      row.append(h);
    }
    host.append(row);
    inputs.set(s.key, input);
    rows.set(s.key, row);
    errs.set(s.key, err);
  }

  const raw = (): RawValues => {
    const r: RawValues = {};
    for (const [k, el] of inputs) r[k] = el instanceof HTMLInputElement && el.type === "checkbox" ? el.checked : el.value;
    return r;
  };
  const refresh = () => {
    const r = raw();
    for (const s of specs) rows.get(s.key)!.hidden = !visible(s, r);
  };
  host.addEventListener("input", (e) => {
    // Editing a field clears its error until the next submit.
    const key = (e.target as HTMLInputElement).name;
    errs.get(key)?.replaceChildren();
    rows.get(key)?.classList.remove("invalid");
    refresh();
  });
  host.addEventListener("change", refresh);
  refresh();

  return {
    raw,
    read() {
      const { values, errors } = parseFields(specs, raw());
      for (const [k, el] of errs) {
        el.textContent = errors[k] ?? "";
        rows.get(k)!.classList.toggle("invalid", k in errors);
      }
      return Object.keys(errors).length ? null : values;
    },
    set(key, value) {
      const el = inputs.get(key);
      if (!el) return;
      if (el instanceof HTMLInputElement && el.type === "checkbox") el.checked = value === true;
      else el.value = String(value);
      refresh();
    },
  };
}
