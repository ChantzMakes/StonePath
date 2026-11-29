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

## D9 — The Tauri app is its own Cargo workspace (M2)

`app/src-tauri` is excluded from the root workspace. Compiling it needs the built frontend
(`app/dist`) and the WebView toolchain, which the core/CLI build and its tests should not depend
on. CI builds it in a separate Windows job.

## D10 — Command layer, dialogs in Rust, dev bridge (M2)

- `app/src-tauri/src/api.rs` holds every command as a plain function over serde values; Tauri
  commands and the dev bridge are thin wrappers, so the layer is unit-tested without a window.
- File dialogs are opened and files read/written from Rust commands. The page gets only
  `core:default` and `core:window:allow-set-title`, no `fs` or `dialog` permissions.
- The dev bridge (`stonepath-bridge`, feature `dev-bridge`, 127.0.0.1 only) lets the real UI run
  in a browser for development and automated checks. It is never part of release bundles.

## D11 — Plain TypeScript UI, model mirrored in `app/src/model.ts` (M2)

No UI framework: a handful of panels re-rendered from one state object. Form values convert to
model objects through pure functions; a test rebuilds the M1 fixture from form values and checks
it is identical, which keeps the TypeScript mirror honest against the Rust schema.

## D12 — Known M2 limitations

- The contour form edits heights as offsets above stock top and depth below the drawing; projects
  using other height references open fine, and the form warns before resetting them.
- Only 2D Contour can be created/edited in the UI; other operation types in a project are kept
  untouched (list, enable, reorder, delete only).
- One setup per project in the UI (multiple setups arrive in M5).
- No undo; closing with unsaved changes is not intercepted in the desktop window.
