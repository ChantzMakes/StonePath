// Tool library (mirrors stonepath-core::library), machine-limit form values
// and time formatting. Pure, so tests can pin them.

import type { Estimate, Feeds, Machine, PostConfig, Tool, ToolKind } from "./model";

export const LIBRARY_FORMAT_VERSION = 1;

export interface FeedPreset {
  material: string;
  feeds: Feeds;
  notes: string;
}

export interface LibraryTool {
  id: number;
  number: number;
  name: string;
  kind: ToolKind;
  diameter: number;
  flute_length: number;
  stickout: number;
  presets: FeedPreset[];
}

export interface ToolLibrary {
  format_version: number;
  tools: LibraryTool[];
}

export function emptyLibrary(): ToolLibrary {
  return { format_version: LIBRARY_FORMAT_VERSION, tools: [] };
}

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/** Copy a library tool into a project as tool `id` with one preset's feeds. */
export function toolFromLibrary(t: LibraryTool, preset: FeedPreset, id: number, number = t.number): Tool {
  return {
    id,
    number,
    name: t.name,
    kind: structuredClone(t.kind),
    diameter: t.diameter,
    flute_length: t.flute_length,
    stickout: t.stickout,
    feeds: { ...preset.feeds },
  };
}

/** Same tool geometry (what decides whether a project tool is already in the library). */
export function sameGeometry(t: Tool, l: LibraryTool): boolean {
  return (
    same(t.name, l.name) &&
    t.diameter === l.diameter &&
    t.flute_length === l.flute_length &&
    t.stickout === l.stickout &&
    JSON.stringify(t.kind) === JSON.stringify(l.kind)
  );
}

/**
 * Store a project tool's feeds in the library as the preset for `material`:
 * on the matching library tool if there is one (replacing a preset of the
 * same material), else as a new library tool. Returns the new library.
 */
export function addToLibrary(lib: ToolLibrary, t: Tool, material: string): ToolLibrary {
  const out = structuredClone(lib);
  // A material already in the library keeps its spelling.
  const name = materials(lib).find((m) => same(m, material)) ?? material.trim();
  const preset: FeedPreset = { material: name, feeds: { ...t.feeds }, notes: "" };
  const hit = out.tools.find((l) => sameGeometry(t, l));
  if (hit) {
    const i = hit.presets.findIndex((p) => same(p.material, material));
    // Keep the stored spelling and notes of the material.
    if (i >= 0) hit.presets[i] = { ...hit.presets[i], feeds: preset.feeds };
    else hit.presets.push(preset);
  } else {
    out.tools.push({
      id: nextLibraryId(out),
      number: t.number,
      name: t.name,
      kind: structuredClone(t.kind),
      diameter: t.diameter,
      flute_length: t.flute_length,
      stickout: t.stickout,
      presets: [preset],
    });
  }
  return out;
}

/** Append another library's tools (new ids). */
export function mergeLibraries(into: ToolLibrary, from: ToolLibrary): ToolLibrary {
  const out = structuredClone(into);
  for (const t of from.tools) out.tools.push({ ...structuredClone(t), id: nextLibraryId(out) });
  return out;
}

export function nextLibraryId(lib: ToolLibrary): number {
  return lib.tools.reduce((m, t) => Math.max(m, t.id), 0) + 1;
}

/** Every material named in the library, sorted, without duplicates. */
export function materials(lib: ToolLibrary): string[] {
  const out: string[] = [];
  for (const p of lib.tools.flatMap((t) => t.presets)) {
    const m = p.material.trim();
    if (m && !out.some((x) => same(x, m))) out.push(m);
  }
  return out.sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
}

/** Lowest tool number not used in the project, starting from `want`. */
export function freeToolNumber(tools: Tool[], want: number): number {
  let n = want;
  while (tools.some((t) => t.number === n)) n++;
  return n;
}

// -------------------------------------------------------------- machine ----

export interface MachineValues {
  rapid_xy: number;
  rapid_z: number;
  accel_xy: number;
  accel_z: number;
  junction_deviation: number;
  tool_change_secs: number;
  /** Travel; NaN = not checked. */
  travel_x: number;
  travel_y: number;
  travel_z: number;
}

/** No defaults: an unset machine shows empty fields. */
export function machineToValues(m: Machine | undefined): MachineValues {
  const e = m?.envelope;
  return {
    rapid_xy: m?.rapid_xy ?? NaN,
    rapid_z: m?.rapid_z ?? NaN,
    accel_xy: m?.accel_xy ?? NaN,
    accel_z: m?.accel_z ?? NaN,
    junction_deviation: m?.junction_deviation ?? NaN,
    tool_change_secs: m?.tool_change_secs ?? NaN,
    travel_x: e ? e[0] : NaN,
    travel_y: e ? e[1] : NaN,
    travel_z: e ? e[2] : NaN,
  };
}

/** The travel is used only when all three are set. `from` is the machine the
 * values were filled from (a StoneSender profile or the saved limits): its
 * profile name is kept only if nothing but the tool change time changed. */
export function machineFromValues(v: MachineValues, from?: Machine): Machine {
  const travel = [v.travel_x, v.travel_y, v.travel_z];
  const m: Machine = {
    rapid_xy: v.rapid_xy,
    rapid_z: v.rapid_z,
    accel_xy: v.accel_xy,
    accel_z: v.accel_z,
    junction_deviation: v.junction_deviation,
    tool_change_secs: v.tool_change_secs,
  };
  if (travel.every((t) => t > 0)) m.envelope = travel as [number, number, number];
  if (from?.profile && sameLimits(m, from)) m.profile = from.profile;
  return m;
}

/** Same limits and travel (the tool change time aside). */
export function sameLimits(a: Machine, b: Machine): boolean {
  const keys = ["rapid_xy", "rapid_z", "accel_xy", "accel_z", "junction_deviation"] as const;
  const ea = a.envelope?.join(",") ?? "";
  const eb = b.envelope?.join(",") ?? "";
  return keys.every((k) => a[k] === b[k]) && ea === eb;
}

/** A setup's post after importing a StoneSender profile: StoneSender's
 * flavour, with the profile's spin-up pause. */
export function postForStoneSender(post: PostConfig, spinUpSecs: number): PostConfig {
  const next: PostConfig = { ...post, kind: "StoneSender" };
  if (spinUpSecs > 0) next.spin_up_secs = spinUpSecs;
  else delete next.spin_up_secs;
  return next;
}

/** Same rule as `Machine::problems` in Rust (only the cross-field one). */
export function machineCheck(m: Machine): string | null {
  return m.accel_xy > 0 !== m.accel_z > 0 ? "Set both accelerations, or both to 0 to ignore acceleration" : null;
}

// ----------------------------------------------------------------- time ----

/** m:ss, or h:mm:ss from an hour. */
export function fmtDuration(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  const hh = Math.floor(s / 3600);
  const mm = Math.floor(s / 60) % 60;
  const ss = String(s % 60).padStart(2, "0");
  return hh ? `${hh}:${String(mm).padStart(2, "0")}:${ss}` : `${mm}:${ss}`;
}

/** One-line summary of a cycle-time estimate. */
export function estimateSummary(e: Estimate): string {
  const changes = e.tool_changes ? `, ${e.tool_changes} tool change(s)` : "";
  if (!e.rapid_known)
    return `Cutting time ≈ ${fmtDuration(e.cutting_secs + e.dwell_secs)} + rapids${changes} — enter machine limits to time them.`;
  return `Cycle time ≈ ${fmtDuration(e.total_secs)}${changes}${e.accel ? "" : " (acceleration ignored)"}.`;
}
