// Toolpaths from a generate job, as typed arrays (decision D50). The buffer
// layout is written by app/src-tauri/src/jobs.rs `encode_paths`:
//   header  u32 runs, vertices, moves, lines
//   runs    u32 op_id, kind, first vertex, vertex count   (per run)
//   moves   u32 op_id, move index, first, last vertex      (per move; NONE = not drawn)
//   lines   u32 row in the move table, or NONE             (per G-code line)
//   verts   f32 x, y, z                                    (model mm)

import type { MoveKind } from "../model";

/** Kind codes, in the order jobs.rs `kind_code` numbers them. */
export const KIND_CODES: MoveKind[] = ["Rapid", "Feed", "Plunge", "Ramp", "LeadIn", "LeadOut", "Retract", "Dwell"];
export const NONE = 0xffffffff;

export interface Paths {
  /** 4 per run: op_id, kind code, first vertex, count. */
  runs: Uint32Array;
  /** 4 per move: op_id, move index, first vertex, last vertex. */
  moves: Uint32Array;
  /** Per G-code line (0-based): row in `moves`, or NONE. */
  lines: Uint32Array;
  /** 3 per vertex. */
  verts: Float32Array;
}

export interface MoveRef {
  /** Row in the move table. */
  row: number;
  op_id: number;
  /** Index into that operation's moves (as in Issue.move_index). */
  move: number;
  /** Inclusive vertex range drawn for the move; null when it has none. */
  first: number | null;
  last: number | null;
}

export function emptyPaths(): Paths {
  return { runs: new Uint32Array(0), moves: new Uint32Array(0), lines: new Uint32Array(0), verts: new Float32Array(0) };
}

export function decodePaths(buf: ArrayBuffer): Paths {
  if (buf.byteLength < 16) throw new Error("toolpath buffer too short");
  const head = new Uint32Array(buf, 0, 4);
  const [nRuns, nVerts, nMoves, nLines] = head;
  const runsAt = 16;
  const movesAt = runsAt + nRuns * 16;
  const linesAt = movesAt + nMoves * 16;
  const vertsAt = linesAt + nLines * 4;
  const end = vertsAt + nVerts * 12;
  if (end !== buf.byteLength) throw new Error(`toolpath buffer is ${buf.byteLength} bytes, expected ${end}`);
  return {
    runs: new Uint32Array(buf, runsAt, nRuns * 4),
    moves: new Uint32Array(buf, movesAt, nMoves * 4),
    lines: new Uint32Array(buf, linesAt, nLines),
    verts: new Float32Array(buf, vertsAt, nVerts * 3),
  };
}

export const runCount = (p: Paths) => p.runs.length / 4;
export const runKind = (p: Paths, i: number): MoveKind => KIND_CODES[p.runs[i * 4 + 1]] ?? "Feed";

function moveAt(p: Paths, row: number): MoveRef {
  const m = p.moves;
  const a = m[row * 4 + 2];
  const b = m[row * 4 + 3];
  return {
    row,
    op_id: m[row * 4],
    move: m[row * 4 + 1],
    first: a === NONE ? null : a,
    last: b === NONE ? null : b,
  };
}

/** The move a G-code line (0-based) belongs to. */
export function moveOfLine(p: Paths, line: number): MoveRef | null {
  if (line < 0 || line >= p.lines.length) return null;
  const row = p.lines[line];
  return row === NONE ? null : moveAt(p, row);
}

/** A move by operation id and its index in that operation. */
export function findMove(p: Paths, opId: number, move: number): MoveRef | null {
  const n = p.moves.length / 4;
  for (let r = 0; r < n; r++) if (p.moves[r * 4] === opId && p.moves[r * 4 + 1] === move) return moveAt(p, r);
  return null;
}

/** The first G-code line (0-based) written for a move row, or -1. */
export function lineOfMove(p: Paths, row: number): number {
  return p.lines.indexOf(row);
}

/** Bounding box of vertices [first, last]. */
export function vertBox(p: Paths, first: number, last: number): { min: [number, number, number]; max: [number, number, number] } {
  const min: [number, number, number] = [Infinity, Infinity, Infinity];
  const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (let v = first; v <= last; v++)
    for (let k = 0; k < 3; k++) {
      const x = p.verts[v * 3 + k];
      if (x < min[k]) min[k] = x;
      if (x > max[k]) max[k] = x;
    }
  return { min, max };
}
