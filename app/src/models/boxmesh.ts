// A display mesh of an axis box, in the "SPM1" format stonepath-model
// writes: for unit tests and the component gallery's demo model.

type V = [number, number, number];

/** A display mesh ("SPM1", as stonepath-model writes it) of an axis box:
 *  6 faces of 2 triangles, vertices split per face, 12 one-segment edges. */
export function boxMesh(sx: number, sy: number, sz: number): ArrayBuffer {
  const c = (i: number): V => [i & 1 ? sx : 0, i & 2 ? sy : 0, i & 4 ? sz : 0];
  // Corner indices of each face, counter-clockwise seen from outside.
  const faces: { n: V; q: number[] }[] = [
    { n: [0, 0, -1], q: [0, 2, 3, 1] },
    { n: [0, 0, 1], q: [4, 5, 7, 6] },
    { n: [0, -1, 0], q: [0, 1, 5, 4] },
    { n: [0, 1, 0], q: [2, 6, 7, 3] },
    { n: [-1, 0, 0], q: [0, 4, 6, 2] },
    { n: [1, 0, 0], q: [1, 3, 7, 5] },
  ];
  const pos: number[] = [];
  const nor: number[] = [];
  const idx: number[] = [];
  const triFace: number[] = [];
  faces.forEach((f, fi) => {
    const base = pos.length / 3;
    for (const k of f.q) {
      pos.push(...c(k));
      nor.push(...f.n);
    }
    idx.push(base, base + 1, base + 2, base, base + 2, base + 3);
    triFace.push(fi, fi);
  });
  const edges: [number, number][] = [];
  for (let a = 0; a < 8; a++)
    for (let b = a + 1; b < 8; b++) {
      const d = a ^ b;
      if (d === 1 || d === 2 || d === 4) edges.push([a, b]);
    }
  const seg = edges.flatMap(([a, b]) => [...c(a), ...c(b)]);
  const nv = pos.length / 3;
  const nt = idx.length / 3;
  const ns = edges.length;
  const buf = new ArrayBuffer(24 + 4 * (nv * 6 + nt * 4 + ns * 7));
  new Uint8Array(buf, 0, 4).set([..."SPM1"].map((ch) => ch.charCodeAt(0)));
  new Uint32Array(buf, 4, 5).set([nv, nt, ns, faces.length, ns]);
  let at = 24;
  const put = (a: number[], T: Float32ArrayConstructor | Uint32ArrayConstructor) => {
    new T(buf, at, a.length).set(a);
    at += a.length * 4;
  };
  put(pos, Float32Array);
  put(nor, Float32Array);
  put(idx, Uint32Array);
  put(triFace, Uint32Array);
  put(seg, Float32Array);
  put(
    edges.map((_, i) => i),
    Uint32Array,
  );
  return buf;
}
