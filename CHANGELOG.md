# Changelog

## M1 — DXF → 2D Contour → GRBL (2026-11-28)

- `import`: own ASCII DXF reader (LINE, ARC, CIRCLE, ELLIPSE, LWPOLYLINE with bulges,
  POLYLINE/VERTEX, SPLINE via NURBS/de Boor), `$INSUNITS` scaling, per-layer chaining within
  0.01 mm, orientation by nesting depth (outer CCW, holes CW), circles kept exact.
- `geom::Path2` / `Seg2`: line + true-arc paths, tangents, reversal, arc flattening.
- `ops`: five-height resolution with ordering check, even Z-level split, 2D Contour
  (Inside / Outside / On for closed, On for open; climb/conventional; wall/floor stock;
  finishing passes at final depth; circles cut as exact arcs).
- `link`: tangent arc/line leads on the free side (clamped inside small holes), plunge entry,
  retract between cuts.
- `validate`: blocks rapids below feed height, XY rapids below retract, moves below stock,
  stepdown > flute length, depth > stickout, missing feed/RPM, arc radius mismatch.
- `post::Grbl`: G21/G90/G94/G17/G54, modal output, G2/G3 with I/J, Z-first-up /
  XY-first-down rapids, M0 tool changes, sanitized/truncated comments.
- CLI: `stonepath generate <project> -o out.nc`, `stonepath import <dxf> [--project-out]`.
- Golden test `tests/golden/m1_plate.nc` (bless with `STONEPATH_BLESS=1`).

## M0 — Skeleton (2026-11-28)

- Cargo workspace: `stonepath-core` (library) and `stonepath-cli` (`stonepath` binary).
- `geom`: `P2`/`P3`, rings, signed area, bbox; `geom::offset` and `geom::boolean`
  wrapping Clipper2 (pure-Rust `clipper2-rust`), integer scale 1e4 per mm.
- `geom::tol`: single home for all tolerances (chord 0.002, arc fit 0.005, gap close 0.01).
- `model`: Project / Setup / Stock / Tool / Heights / Passes / Linking / all ten
  operation types, serde JSON with `format_version`.
- `toolpath`: Toolpath IR (`MoveKind`, `Seg`, `Move`, `Toolpath`).
- CLI: `stonepath check <project.stonepath.json>`.
- CI: fmt, clippy `-D warnings`, tests on Linux + Windows.
