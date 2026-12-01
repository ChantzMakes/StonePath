// The view cube (top right of the viewport): a small cube turned with the
// camera, with an axis triad. Clicking a face shows that standard view;
// the Iso button shows the isometric view. Drawn with CSS 3D transforms on
// top of the canvas, so its labels are real text in the theme's colours.

import { useEffect, useState } from "react";
import * as THREE from "three";
import { viewApi, type StandardView } from "./api";

/** Edge length of the cube, px. */
const SIZE = 56;
const TRIAD = 26;

type V = [number, number, number];
const FACES: { view: StandardView; label: string; n: V; up: V }[] = [
  { view: "top", label: "Top", n: [0, 0, 1], up: [0, 1, 0] },
  { view: "bottom", label: "Bottom", n: [0, 0, -1], up: [0, -1, 0] },
  { view: "front", label: "Front", n: [0, -1, 0], up: [0, 0, 1] },
  { view: "back", label: "Back", n: [0, 1, 0], up: [0, 0, 1] },
  { view: "right", label: "Right", n: [1, 0, 0], up: [0, 0, 1] },
  { view: "left", label: "Left", n: [-1, 0, 0], up: [0, 0, 1] },
];

/** CSS has y down; the camera has y up. */
const FLIP = new THREE.Matrix4().makeScale(1, -1, 1);

function faceMatrix(rot: THREE.Matrix4, n: V, up: V): string {
  const nv = new THREE.Vector3(...n);
  const uv = new THREE.Vector3(...up);
  const r = new THREE.Vector3().crossVectors(uv, nv);
  // Face plane: CSS x is `r`, CSS y (down) is −up, z is the normal.
  const w = new THREE.Matrix4().makeBasis(r, uv.clone().negate(), nv).setPosition(nv.clone().multiplyScalar(SIZE / 2));
  const m = FLIP.clone().multiply(rot).multiply(w);
  return `translate(-50%, -50%) matrix3d(${m.elements.map((x) => x.toFixed(6)).join(",")})`;
}

/** Whether a face with normal `n` faces the camera. */
function facing(rot: THREE.Matrix4, n: V): boolean {
  return new THREE.Vector3(...n).applyMatrix4(rot).z > 0.05;
}

const AXES: { label: string; d: V; token: string }[] = [
  { label: "X", d: [1, 0, 0], token: "axis-x" },
  { label: "Y", d: [0, 1, 0], token: "axis-y" },
  { label: "Z", d: [0, 0, 1], token: "axis-z" },
];

export function ViewCube() {
  const [rot, setRot] = useState(() => new THREE.Matrix4());
  useEffect(() => viewApi.onCamera((e) => setRot(new THREE.Matrix4().fromArray(e))), []);
  const triad = AXES.map((a) => {
    const v = new THREE.Vector3(...a.d).applyMatrix4(rot);
    return { ...a, x: v.x * TRIAD, y: -v.y * TRIAD, front: v.z >= 0 };
  });
  return (
    <div className="sp-viewcube" role="group" aria-label="Standard views">
      <div className="sp-viewcube-stage" style={{ width: SIZE * 1.6, height: SIZE * 1.6 }}>
        {FACES.map((f) => (
          <button
            key={f.view}
            type="button"
            className="sp-viewcube-face"
            style={{
              width: SIZE,
              height: SIZE,
              transform: faceMatrix(rot, f.n, f.up),
              // Hidden back faces would still catch the pointer.
              pointerEvents: facing(rot, f.n) ? "auto" : "none",
            }}
            onClick={() => viewApi.view(f.view)}
            aria-label={`${f.label} view`}
            title={`${f.label} view`}
          >
            {f.label}
          </button>
        ))}
      </div>
      <svg className="sp-viewcube-triad" width={TRIAD * 2 + 16} height={TRIAD * 2 + 16} aria-hidden="true">
        <g transform={`translate(${TRIAD + 8} ${TRIAD + 8})`}>
          {[...triad]
            .sort((a, b) => Number(a.front) - Number(b.front))
            .map((a) => (
              <g key={a.label} style={{ color: `var(--${a.token})` }}>
                <line x1={0} y1={0} x2={a.x} y2={a.y} stroke="currentColor" strokeWidth={2} />
                <text x={a.x * 1.18} y={a.y * 1.18} fill="currentColor" textAnchor="middle" dominantBaseline="central">
                  {a.label}
                </text>
              </g>
            ))}
        </g>
      </svg>
      <button type="button" className="sp-viewcube-iso" onClick={() => viewApi.view("iso")} title="Isometric view">
        Iso
      </button>
    </div>
  );
}
