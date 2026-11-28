# Design decisions

## D1 — Clipper2 binding: `clipper2-rust` (M0)

Candidates checked on crates.io (Nov 2026):

| Crate | Kind | Notes |
|---|---|---|
| `clipper2` 0.6 | Safe wrapper over C++ via `clipper2c-sys` | Needs a C++ compiler at build time; float API with its own `PointScaler`; no arc-tolerance parameter on `inflate`. |
| **`clipper2-rust` 1.3** | Pure-Rust 1:1 port | Mirrors the C++ API (`Paths64`, `inflate_paths_64` with `arc_tolerance`), `#![forbid(unsafe_code)]`, BSL-1.0 (same licence as upstream Clipper2). |
| `clipper2-rs` 0.3 | Pure-Rust port | Younger (0.x). |

Chosen: `clipper2-rust`. We control integer scaling ourselves (`geom::tol::CLIPPER_SCALE`)
and the round-join arc tolerance (`geom::tol::CHORD_TOL`), and CI needs no C++ toolchain.
All use is confined to `geom/clip.rs`, so swapping to the C++ library later is a one-file change.

## D2 — Contour side is Inside / Outside / Left / Right / On

The plan lists `Left | Right | On`. With normalized orientation (outer CCW, holes CW),
"left" means *inside* for an outer boundary but *outside* for a hole, which is easy to get wrong
in the UI. Closed profiles therefore use `Inside` / `Outside`; `Left` / `Right` are for open chains.

## D3 — Circles stay exact in the model

`Shape::Circle { center, radius }` is kept alongside flattened polylines so Drill and Bore can
use exact centers/diameters (diameter filters) without re-fitting.

## D4 — `app/` deferred to M2

The Tauri app directory is created in M2; M0 contains only the Rust workspace.

## D5 — Own ASCII DXF reader instead of the `dxf` crate (M1)

The `dxf` crate generates its entity types at build time and pulls in many dependencies; M1 needs
seven entity types projected to XY. `import/dxf.rs` reads group-code pairs directly. Binary DXF,
blocks/INSERT, and TEXT are reported as unsupported (warnings), not silently dropped.

## D6 — Rapid decomposition is a post rule the validator relies on

Posts never emit diagonal rapids that change Z: Z first when going up, XY first when going down.
The validator therefore checks XY travel at the higher of the start/end Z.

## D7 — Contour start point and Z levels

- Closed polygon contours start at the midpoint of the longest edge (best place for a tangent lead);
  circles start at angle 0. Deterministic, so golden files are stable.
- Z levels split the depth evenly (no step exceeds max stepdown), like Fusion's "equal stepdowns".

## D8 — Known M1 limitations

- Offset corners are chord-approximated polylines (≤ 0.002 mm from the true arc, i.e. up to 0.002 mm
  overcut at outside corners) until arc fitting lands in M3. This also makes the output long.
- Tabs, helix/zigzag ramps, stay-down linking, and Left/Right sides on open profiles warn or error;
  they arrive in M3/M5.
- No spindle spin-up dwell after `M3`.
