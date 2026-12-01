import { describe, expect, it } from "vitest";
import { boxMesh } from "./boxmesh";
import { decodeMesh, faceEdges, faceInfo, faceIsFlat, faceLoop } from "./mesh";

describe("display mesh", () => {
  const m = decodeMesh(boxMesh(80, 50, 20));

  it("decodes counts and per-face lists", () => {
    expect(m.faceCount).toBe(6);
    expect(m.edgeCount).toBe(12);
    expect(m.indices.length / 3).toBe(12);
    for (let f = 0; f < 6; f++) {
      expect(m.faceTriStart[f + 1] - m.faceTriStart[f]).toBe(2);
      expect(m.faceVertStart[f + 1] - m.faceVertStart[f]).toBe(4);
    }
  });

  it("refuses something that is not a display mesh", () => {
    expect(() => decodeMesh(new ArrayBuffer(32))).toThrow(/display mesh/);
  });

  it("gives a face's normal, area and centroid", () => {
    const top = faceInfo(m, 1);
    expect(top.normal).toEqual({ x: 0, y: 0, z: 1 });
    expect(top.area).toBeCloseTo(80 * 50, 6);
    expect(top.centroid.z).toBeCloseTo(20, 6);
    expect(faceIsFlat(m, 1)).toBe(true);
  });

  it("finds the four edges bounding a face", () => {
    expect(faceEdges(m, 1)).toHaveLength(4);
  });

  it("picks a face's whole boundary as a loop, where three edges meet at each corner", () => {
    const top = faceEdges(m, 1);
    expect(faceLoop(m, 1, top[0])).toEqual(top);
  });
});
