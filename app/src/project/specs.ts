// Field specs for the setup and tool inspectors (moved from the M2–M7 panels).

import type { FieldSpec, Values } from "../forms";
import { setupFromValues, type Operation, type Setup, type SetupValues } from "../model";

/** StonePath has no built-in feeds (plan conventions): every feed is the
 *  user's own value for their material. */
export const FEED_HINT = "Placeholder — set for your material";

/** Feed fields of a tool (shown together under "Feeds"). */
export const FEED_KEYS = ["rpm", "cut", "plunge", "ramp"];

/** The setup a filled setup form describes (selects give strings). */
export function setupFromForm(v: Values, operations: Operation[] = []): Setup {
  const vals = { ...(v as unknown as SetupValues), decimals: Number(v.decimals) };
  if (Number.isNaN(vals.spin_up_secs)) vals.spin_up_secs = 0;
  return setupFromValues(vals, operations);
}

export const setupSpecs: FieldSpec[] = [
  { key: "name", label: "Name", type: "text", required: true },
  {
    key: "wcs_origin",
    label: "WCS zero (G54)",
    type: "select",
    options: [
      ["StockTopFrontLeft", "Stock top, front-left corner"],
      ["StockTopCenter", "Stock top, center"],
      ["StockBottomFrontLeft", "Stock bottom, front-left corner"],
      ["ModelOrigin", "Drawing origin"],
    ],
  },
  { key: "size_x", label: "Stock X", type: "number", unit: "mm", gt: 0 },
  { key: "size_y", label: "Stock Y", type: "number", unit: "mm", gt: 0 },
  { key: "thickness", label: "Stock thickness", type: "number", unit: "mm", gt: 0 },
  { key: "min_x", label: "Stock min X", type: "number", unit: "mm" },
  { key: "min_y", label: "Stock min Y", type: "number", unit: "mm" },
  {
    key: "top_above",
    label: "Stock top above drawing",
    type: "number",
    unit: "mm",
    min: 0,
    hint: "0 = the drawing is the stock's top face",
  },
  {
    key: "decimals",
    label: "G-code decimals",
    type: "select",
    options: [
      ["3", "3"],
      ["4", "4"],
      ["2", "2"],
    ],
  },
  {
    key: "post_kind",
    label: "G-code for",
    type: "select",
    options: [
      ["Grbl", "GRBL, any sender (M0 tool changes)"],
      ["StoneSender", "GRBL for StoneSender (guided tool changes)"],
    ],
  },
  {
    key: "spin_up_secs",
    label: "Spindle spin-up pause",
    type: "number",
    unit: "s",
    min: 0,
    optional: true,
    hint: "G4 pause after each spindle start; blank or 0 = none",
  },
];


export const toolSpecs: FieldSpec[] = [
  { key: "number", label: "Tool number", type: "number", int: true, min: 1 },
  { key: "name", label: "Description", type: "text", required: true },
  {
    key: "kind",
    label: "Type",
    type: "select",
    options: [
      ["FlatEndmill", "Flat endmill"],
      ["BallEndmill", "Ball endmill"],
      ["Drill", "Drill"],
      ["VBit", "V-bit (engraving)"],
      ["Chamfer", "Chamfer mill"],
    ],
  },
  {
    key: "point_angle",
    label: "Point angle",
    type: "number",
    unit: "°",
    gt: 0,
    when: (r) => r.kind === "Drill",
  },
  {
    key: "angle",
    label: "Included angle",
    type: "number",
    unit: "°",
    gt: 0,
    when: (r) => r.kind === "VBit" || r.kind === "Chamfer",
    hint: "Full angle of the V (90° = 45° walls)",
  },
  {
    key: "tip_dia",
    label: "Tip diameter",
    type: "number",
    unit: "mm",
    min: 0,
    when: (r) => r.kind === "VBit",
    hint: "Flat at the tip; 0 for a sharp point",
  },
  { key: "diameter", label: "Diameter", type: "number", unit: "mm", gt: 0 },
  { key: "flute_length", label: "Flute length", type: "number", unit: "mm", gt: 0 },
  { key: "stickout", label: "Stickout", type: "number", unit: "mm", gt: 0, hint: "Length out of the holder" },
  { key: "rpm", label: "Spindle speed", type: "number", unit: "rpm", gt: 0 },
  { key: "cut", label: "Cutting feed", type: "number", unit: "mm/min", gt: 0 },
  { key: "plunge", label: "Plunge feed", type: "number", unit: "mm/min", gt: 0 },
  { key: "ramp", label: "Ramp feed", type: "number", unit: "mm/min", gt: 0, hint: "Helix / zigzag entries and tab ramps" },
];

