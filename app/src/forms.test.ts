import { describe, expect, it } from "vitest";
import { parseFields, toRaw, type FieldSpec } from "./forms";

const specs: FieldSpec[] = [
  { key: "name", label: "Name", type: "text", required: true },
  { key: "d", label: "Diameter", type: "number", gt: 0 },
  { key: "n", label: "Count", type: "number", int: true, min: 0 },
  { key: "multi", label: "Multi", type: "checkbox" },
  { key: "step", label: "Step", type: "number", gt: 0, when: (r) => r.multi === true },
  { key: "side", label: "Side", type: "select", options: [["Outside", "Out"], ["Inside", "In"]] },
];

describe("parseFields", () => {
  it("parses valid input", () => {
    const r = parseFields(specs, { name: " T1 ", d: "6", n: "2", multi: true, step: "1.5", side: "Inside" });
    expect(r.errors).toEqual({});
    expect(r.values).toEqual({ name: "T1", d: 6, n: 2, multi: true, step: 1.5, side: "Inside" });
  });

  it("reports blanks, junk and range errors per field", () => {
    const r = parseFields(specs, { name: "", d: "0", n: "1.5", multi: true, step: "abc", side: "Outside" });
    expect(r.errors).toEqual({
      name: "required",
      d: "must be greater than 0",
      n: "must be a whole number",
      step: "not a number",
    });
  });

  it("does not accept partial numbers like '6mm' or ''", () => {
    expect(parseFields(specs, { name: "a", d: "6mm", n: "0", multi: false, side: "Outside" }).errors.d).toBe("not a number");
    expect(parseFields(specs, { name: "a", d: " ", n: "0", multi: false, side: "Outside" }).errors.d).toBe("required");
  });

  it("skips hidden fields", () => {
    const r = parseFields(specs, { name: "a", d: "1", n: "0", multi: false, step: "", side: "Outside" });
    expect(r.errors).toEqual({});
    expect(r.values.step).toBeNaN();
  });

  it("renders NaN as an empty input", () => {
    expect(toRaw(specs, { d: NaN, multi: true, name: "x" })).toMatchObject({ d: "", multi: true, name: "x", n: "" });
  });
});
