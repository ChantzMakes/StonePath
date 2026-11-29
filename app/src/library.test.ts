import { describe, expect, it } from "vitest";
import {
  addToLibrary,
  emptyLibrary,
  estimateSummary,
  fmtDuration,
  freeToolNumber,
  machineCheck,
  machineFromValues,
  machineToValues,
  postForStoneSender,
  sameLimits,
  materials,
  mergeLibraries,
  toolFromLibrary,
} from "./library";
import type { Estimate, Tool } from "./model";

const tool: Tool = {
  id: 3,
  number: 2,
  name: "6 mm flat",
  kind: { type: "FlatEndmill" },
  diameter: 6,
  flute_length: 20,
  stickout: 30,
  feeds: { rpm: 18000, cut: 1200, plunge: 300, ramp: 600 },
};

describe("tool library", () => {
  it("stores a tool once and its feeds per material", () => {
    let lib = addToLibrary(emptyLibrary(), tool, " MDF ");
    lib = addToLibrary(lib, { ...tool, feeds: { ...tool.feeds, rpm: 20000 } }, "6061 aluminium");
    expect(lib.tools).toHaveLength(1);
    expect(lib.tools[0].presets.map((p) => p.material)).toEqual(["MDF", "6061 aluminium"]);
    // Same material again replaces that preset.
    lib = addToLibrary(lib, { ...tool, feeds: { ...tool.feeds, cut: 900 } }, "mdf");
    expect(lib.tools[0].presets).toHaveLength(2);
    expect(lib.tools[0].presets[0].feeds.cut).toBe(900);
    // A different tool gets its own entry.
    lib = addToLibrary(lib, { ...tool, diameter: 3, name: "3 mm flat" }, "mdf");
    expect(lib.tools.map((t) => t.id)).toEqual([1, 2]);
    expect(lib.tools[1].presets[0].material, "existing spelling").toBe("MDF");
    expect(materials(lib)).toEqual(["6061 aluminium", "MDF"]);
  });

  it("copies a preset into a project tool without sharing objects", () => {
    const lib = addToLibrary(emptyLibrary(), tool, "MDF");
    const lt = lib.tools[0];
    const t = toolFromLibrary(lt, lt.presets[0], 9, freeToolNumber([tool], lt.number));
    expect(t).toEqual({ ...tool, id: 9, number: 3 });
    t.feeds.rpm = 1;
    expect(lt.presets[0].feeds.rpm).toBe(18000);
  });

  it("imports by appending with fresh ids", () => {
    const a = addToLibrary(emptyLibrary(), tool, "MDF");
    const m = mergeLibraries(a, a);
    expect(m.tools.map((t) => t.id)).toEqual([1, 2]);
    expect(a.tools).toHaveLength(1);
  });
});

describe("machine limits", () => {
  it("has no defaults and checks the accelerations together", () => {
    const v = machineToValues(undefined);
    expect(Object.values(v).every(Number.isNaN)).toBe(true);
    const m = machineFromValues({ ...v, rapid_xy: 5000, rapid_z: 1000, accel_xy: 500, accel_z: 0, junction_deviation: 0.01, tool_change_secs: 0 });
    expect(machineCheck(m)).toMatch(/both/);
    expect(machineCheck({ ...m, accel_z: 100 })).toBeNull();
    expect(machineCheck({ ...m, accel_xy: 0 })).toBeNull();
  });
});

describe("StoneSender machine import", () => {
  const imported = {
    rapid_xy: 5000,
    rapid_z: 1500,
    accel_xy: 400,
    accel_z: 50,
    junction_deviation: 0.01,
    tool_change_secs: 0,
    envelope: [425, 425, 75] as [number, number, number],
    profile: "Shapeoko",
  };
  it("keeps the travel and the profile name while the limits are the profile's", () => {
    const v = { ...machineToValues(imported), tool_change_secs: 45 };
    expect([v.travel_x, v.travel_y, v.travel_z]).toEqual([425, 425, 75]);
    const m = machineFromValues(v, imported);
    expect(m).toEqual({ ...imported, tool_change_secs: 45 });
    expect(sameLimits(m, imported)).toBe(true);
    // Edited limits are no longer the profile's.
    expect(machineFromValues({ ...v, rapid_z: 1000 }, imported).profile).toBeUndefined();
    // Travel needs all three axes.
    const partial = machineFromValues({ ...v, travel_z: NaN }, imported);
    expect(partial.envelope).toBeUndefined();
    expect(partial.profile).toBeUndefined();
  });
  it("switches a setup's post to StoneSender with the spin-up pause", () => {
    const post = { kind: "Grbl" as const, decimals: 4, line_numbers: false };
    expect(postForStoneSender(post, 4)).toEqual({ kind: "StoneSender", decimals: 4, line_numbers: false, spin_up_secs: 4 });
    expect(postForStoneSender({ ...post, spin_up_secs: 2 }, 0)).toEqual({ kind: "StoneSender", decimals: 4, line_numbers: false });
  });
});

describe("time", () => {
  it("formats durations", () => {
    expect(fmtDuration(0)).toBe("0:00");
    expect(fmtDuration(59.6)).toBe("1:00");
    expect(fmtDuration(1791)).toBe("29:51");
    expect(fmtDuration(3725)).toBe("1:02:05");
  });

  it("says when rapids are not timed", () => {
    const e: Estimate = {
      total_secs: 100,
      cutting_secs: 90,
      rapid_secs: 0,
      dwell_secs: 10,
      tool_change_secs: 0,
      tool_changes: 2,
      cut_length: 1,
      rapid_length: 1,
      ops: [],
      rapid_known: false,
      accel: false,
    };
    expect(estimateSummary(e)).toBe("Cutting time ≈ 1:40 + rapids, 2 tool change(s) — enter machine limits to time them.");
    expect(estimateSummary({ ...e, rapid_known: true, accel: true })).toBe("Cycle time ≈ 1:40, 2 tool change(s).");
  });
});
