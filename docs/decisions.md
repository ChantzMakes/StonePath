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
  untouched (list, enable, reorder, delete only). (M3: Pocket, Drill and Face are editable too.)
- One setup per project in the UI (multiple setups arrive in M5).
- No undo; closing with unsaved changes is not intercepted in the desktop window.

## D13 — Tab width is the narrowest bridge (M3)

`tabs.width` is the width of material left at the kerf center line. The raised section of the
tool-center path is therefore `width + tool Ø` long, and at the part edge a tab is that long.
Tabs are centered at (i + ½)·L/n along each profile; tabs that do not fit are an error, not
silently dropped. Rectangular tabs step straight up (feed) and down (plunge feed); triangular
tabs ramp up and down over the raised section.

## D14 — Arc fitting on output (M3)

Clipper returns polygons; offsets are re-fitted into lines + arcs (`geom::fit`) within
`tol::ARC_FIT_TOL` before linking, so corners come out as G2/G3. An arc needs ≥ 3 source segments,
monotonic turning, sweep ≤ 180° and radius ≤ `tol::ARC_FIT_MAX_RADIUS`; otherwise lines are kept.
This changed `m1_plate.nc` (re-blessed).

## D15 — Stay-down only through cleared material (M3)

`stay_down_distance` > 0 lets the linker feed straight to the next entry at depth instead of
retracting, but only if the link is no longer than that distance, does not go up-then-down, and
the disk swept by the tool along the link (shrunk by `STAY_DOWN_CLEAR_TOL`) lies inside what this
op has already cut at or above that Z (uncut area ≤ `STAY_DOWN_AREA_TOL`). Otherwise it retracts.

## D16 — Pocket strategy (M3)

Region = the selected closed profiles combined by nesting parity (pocket, island, pocket…).
Each connected component is cleared by offset rings stepping in by `stepover`, ordered as a tree
cut innermost-first so the tool always works outward into a cleared area; neighbouring rings are
joined by a straight feed when it stays inside the region, otherwise by a new entry. Entry point
is the spot with the most room. Entry fallback: helix (shrunk down to `min_ramp_dia`) → zigzag
(halving its length down to the same limit) → plunge, with a warning counting plunges. Finishing
passes run last, at full depth, with the op's leads. `smoothing` is not implemented (warning).

## D17 — Drill cycles are expanded; IR gains Dwell (M3)

GRBL has no G81/G83, so cycles are expanded: Peck retracts to feed height and plunges back down from
there at the plunge feed (rapids never go below feed height); Chip-break retracts by `DrillCycle::ChipBreak.retract` (a new
field — GRBL has no machine parameter for it). `canned_cycles = true` only produces a warning.
Dwell is a first-class IR segment (`Seg::Dwell`, `MoveKind::Dwell`) posted as `G4 P<seconds>`.

## D18 — Face area and overhang (M3)

Facing covers the stock rectangle grown by `overhang`, measured for the tool center: overhang ≥
tool radius clears the edges completely. Raster lines are evenly spaced at ≤ stepover with the
first and last on the area edges; Spiral cuts inward rings then the center line.

## D19 — Validator stepdown per plunge run (M3)

A helix or zigzag is made of many small Ramp moves. Stepdown is now measured per contiguous run
of Plunge/Ramp moves, from where that run started (the previous run's bottom or the stock top),
so a ramp counts as one step; moving up never counts.

## D20 — Simulation scope (M3)

`sim::HeightMap` lowers grid columns under flat-bottomed cylinders, exact at cell centers. Drills
are simulated as flat cylinders (no point). Ball, V-bit and chamfer tools return `Unsupported`
until M4. M3 uses it in tests only; the viewer animation is M4.

## D21 — Machine limits live on the project, with no defaults (M4)

`Project.machine: Option<Machine>` holds rapid rates, accelerations, junction deviation and the
time allowed per manual tool change, named after GRBL's `$110`–`$112`, `$120`–`$122` and `$11`.
Nothing is filled in for the user. Without it the estimate reports cutting time only and says
rapids are untimed; playback then moves rapids at `PLAYBACK_RAPID_FALLBACK` (display only, never
reported). It is optional and omitted from JSON when unset, so older projects and the golden
fixtures are unchanged. M7 may replace it with StoneSender's machine profile.

## D22 — Cycle-time model (M4)

Modelled on GRBL's planner: nominal speed = feed (rapids: max rate) capped by per-axis max rates
along the move; junction speed from junction deviation with per-axis acceleration along the
junction vector; backward/forward passes; trapezoid / triangle profiles. Runs are planned
between sync points: program start/end, dwells, tool changes and spindle-speed changes. Rapids
are split as the post emits them (Z first up, XY first down) and arcs are chorded at
`tol::CHORD_TOL` (GRBL's default `$12`). The program is assumed to start at the WCS origin's XY
at the first move's height; tool changes take the user's `tool_change_secs`. Acceleration is
ignored when both accelerations are 0. Not modelled: feed/rapid overrides, spindle spin-up, the
planner buffer size (GRBL looks ahead ~16 blocks, not the whole run), and the operator's time
at `M0`.

## D23 — Simulation covers every tool shape (M4)

Tools are solids of revolution given by a tip profile: flat, ball, or cone with a flat tip
(drill point, V-bit, chamfer mill). Level moves take the closest approach; vertical moves the
end point; moves that change Z and XY together use a golden-section search, valid because the
swept height is convex along the move. Only the cutting part is modelled (no shank or holder
collisions). Grids are sized by `auto_cell` (≤ `tol::SIM_MAX_CELLS`, ≥ `tol::SIM_MIN_CELL`).
Supersedes D20: drills now leave their point, so the M3 hole check expects a 118° cone.

## D24 — Simulation playback runs in Rust (M4)

`SimSession` holds the height map and the estimate's timeline; the UI asks for a time and gets
the tool position plus only the cells changed since the last frame (the whole map after
seeking backwards). Heights travel as base64 little-endian `f32` because a full map is too big
for JSON numbers. One session at a time, kept in the command layer so the Tauri commands and
the dev bridge share it. A project edit closes the simulation (it shows the old program).

## D25 — Tool library is a separate file; projects get copies (M4)

`tool_library.json` in the app config folder (dev bridge: `target/dev-tool-library.json` or
`STONEPATH_DEV_LIBRARY`) holds tools with feeds presets per material. Adding a library tool to a
project copies it with one preset's feeds — projects stay self-contained and never change when
the library does. Presets are created from project tools ("→ Library" with a material name), so
feeds are always ones the user entered. A matching tool (same name, kind and dimensions) gets
the preset added or replaced; a material already in the library keeps its spelling. Import
appends the file's tools with new ids. Saving is refused while the library has problems.

## D26 — Known M4 limitations

- The CAMotics cycle-time comparison (acceptance) is a manual check; CAMotics is not part of the
  automated tests.
- Presets cannot be edited in place: edit the project tool and store it again.
- Playback speed depends on the build: the debug dev bridge lags at high speeds.
- One setup is simulated at a time, from untouched stock (no carry-over between setups until M5).
