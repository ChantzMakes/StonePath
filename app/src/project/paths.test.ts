import { describe, expect, it } from "vitest";
import { NONE, decodePaths, findMove, lineOfMove, moveOfLine, runCount, runKind, vertBox } from "./paths";

/** A buffer as jobs.rs encode_paths writes it. */
function encode(runs: number[][], moves: number[][], lines: number[], verts: number[][]): ArrayBuffer {
  const u = [runs.length, verts.length, moves.length, lines.length, ...runs.flat(), ...moves.flat(), ...lines];
  const buf = new ArrayBuffer(u.length * 4 + verts.length * 12);
  new Uint32Array(buf, 0, u.length).set(u);
  new Float32Array(buf, u.length * 4).set(verts.flat());
  return buf;
}

describe("toolpath buffer", () => {
  // Op 7: a rapid (verts 0-1) then a feed run (verts 2-4) of two moves.
  const buf = encode(
    [
      [7, 0, 0, 2],
      [7, 1, 2, 3],
    ],
    [
      [7, 0, NONE, NONE],
      [7, 1, 0, 1],
      [7, 2, 2, 3],
      [7, 3, 3, 4],
    ],
    [NONE, NONE, 1, 2, 3, NONE],
    [
      [0, 0, 10],
      [0, 0, 2],
      [0, 0, 2],
      [5, 0, -1],
      [5, 5, -1],
    ],
  );

  it("decodes runs, moves, lines and vertices", () => {
    const p = decodePaths(buf);
    expect(runCount(p)).toBe(2);
    expect([runKind(p, 0), runKind(p, 1)]).toEqual(["Rapid", "Feed"]);
    expect(p.verts.length).toBe(15);
    expect(Array.from(p.verts.subarray(9, 12))).toEqual([5, 0, -1]);
  });

  it("maps G-code lines to moves and back", () => {
    const p = decodePaths(buf);
    expect(moveOfLine(p, 0)).toBeNull();
    expect(moveOfLine(p, 3)).toEqual({ row: 2, op_id: 7, move: 2, first: 2, last: 3 });
    expect(findMove(p, 7, 0)).toMatchObject({ first: null, last: null });
    expect(findMove(p, 7, 9)).toBeNull();
    expect(lineOfMove(p, 3)).toBe(4);
    expect(vertBox(p, 2, 4)).toEqual({ min: [0, 0, -1], max: [5, 5, 2] });
  });

  it("rejects a buffer of the wrong size", () => {
    expect(() => decodePaths(buf.slice(0, buf.byteLength - 4))).toThrow(/expected/);
  });
});
