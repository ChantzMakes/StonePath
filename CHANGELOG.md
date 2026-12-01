# Changelog

## M2 redesign, step 5 — Installers and auto-update (in progress, 2026-12-01)

- **Release workflow** (`.github/workflows/release.yml`): a `vX.Y.Z` tag builds the
  Windows installer (NSIS, per user), macOS `.dmg` for Apple silicon and Intel, and
  Linux AppImage and `.deb`, all with STEP import, into a draft GitHub release with
  signed update bundles and `latest.json`.
- **Auto-update** with Tauri's updater and process plugins. StonePath checks quietly a few
  seconds after start; a newer version shows **Update available: X** in the app bar,
  and its dialog offers **Install and restart** or **Later**, after offering to save.
  **File ▸ Check for updates…** checks by hand and says what it found. Updates must
  be signed with the release key.
- The version lives only in `app/package.json`. The bundle identifier is now
  `com.chantzmakes.stonepath`.
- New docs: `INSTALL.md` (for users, including what to click past the
  unsigned-app warnings), `RELEASE_NOTES.md`, `RELEASING.md`, and a Download section in
  the README. Decision D55.
- Rust code formatted with `cargo fmt`, so CI's format check passes.

## M2 redesign, step 4 — 2.5D machining geometry from 3D models (2026-12-01)

- **Geometry from the model** (`stonepath-model::derive`): flat faces as pocket floors,
  face outlines, edge chains, holes (diameter, through or blind, top and bottom), the
  silhouette from above and a section at any Z, all in setup coordinates.
- **Selections keep their identity.** Each one is stored on the operation with a
  signature (normal, size and centroid) as well as the face ids, so it is found again
  when the ids change.
- **Replace model…** (model menu and inspector) re-imports a changed file and resolves
  every selection again, all as one undoable edit. A selection that has gone puts its
  operation in **Error** with what to do, e.g. "Pocket floor no longer found in
  bracket.step. Reselect the face." Nothing regenerates by itself.
- **Heights from the model:** Bottom from can now be the selection, the model bottom,
  the hole top or the hole bottom (the last two for Drill and Bore only). The option
  shows once a project has a model.
- **Geometry tab:** one slot per kind the operation takes (Floor faces, Holes,
  Silhouette, Section…), with chips for what is selected.
  - Select in view limits picking to that kind and shows a hint. A plain click
    toggles, Shift adds, Ctrl removes, and Esc or Done closes the slot.
  - Chips name what they hold, e.g. "Face 14 · Z −6.000 mm" or "Hole Ø8.000 · through ·
    Z 0.000 mm to −20.000".
- **Find features…** (model menu and inspector) lists the pockets (a stepped pocket
  with each floor), the holes grouped by diameter, and the outline. It only suggests:
  "Create operation" opens the new-operation form with the selection and Bottom from
  filled in. The tool, depths, stepovers and feeds stay blank.
- **Toolpath visibility:**
  - Each operation in the tree has an eye that hides its toolpaths.
  - With operations selected, only their toolpaths show. **All paths** in the move
    legend shows the rest again.
- **Simulate ▸ Compare with model:** colours the simulated stock against the model.
  - Leftover shows in `hold`, gouges in `alarm` and matching areas in `run`.
  - A legend gives each colour's cell count and largest depth (e.g. "Gouges: none").
  - Playing on marks the comparison out of date and offers Compare again.
- Decision D54 records how selections are stored and resolved.

## M2 redesign, step 3 — 3D model import and viewport (2026-11-30)

- **Import 3D models** (File ▸ Import model…, or Import model… in the Models inspector):
  STL, OBJ, 3MF and, in builds with the `step` feature, STEP. New crate
  `stonepath-model`.
  - STL and OBJ don't record units, so StonePath asks (millimetres or inches) and
    remembers the answer. 3MF and STEP units come from the file.
  - The import runs off the UI thread, with its stage in the app bar ("Importing
    block.step: Triangulating").
  - Errors say what to do, e.g. "This STEP file has no solid bodies. Export it as a solid
    and try again."
  - STEP keeps its real B-rep faces and edges (triangulated at 0.01 mm). A mesh gets
    faces from coplanar triangles and edges where faces meet at more than 20°.
  - The project keeps a reference to the file (path and content hash) and reloads it on
    open, warning if the file has changed.
- **Models in the tree**, each with an eye to show or hide it, a context menu, and
  Remove (refused while a setup machines the model).
- **Setup ▸ Model:** choose the model a setup machines.
  - **Up:** a model axis, or **Pick top face** (the clicked face's outward normal
    becomes +Z).
  - **Stock:** around the model (side, top and bottom allowances) or a fixed block with
    the model's position in it.
  - The model's top sits at Z 0. Each change is one undoable command that updates the
    stock, the WCS and the view together.
- **WCS zero** can also be the model's top front-left corner, its top centre, or a picked
  point (corners snap).
- **New 3D viewport** (React Three Fiber), replacing the M2 viewer.
  - Navigation: middle-drag or Shift+right-drag orbits, right-drag pans, the wheel zooms
    to the cursor, F fits.
  - A view cube (Top, Front, Right, … and Iso) with an axis triad, and a
    Perspective / Orthographic toggle.
  - Picking with a BVH. The Faces / Edges / Loops / Points filter decides what a click
    picks; Shift+click adds, Ctrl+click removes, Esc clears. Hover shows what is under
    the pointer.
  - All colours come from theme tokens. Toolpaths are batched per operation and move
    kind, and each kind (leads and ramps included) can be hidden.
- **`opencascade-sys` is vendored and patched** (`vendor/opencascade-sys`, used through
  `[patch.crates-io]`). Release 0.3.0 does not compile with MSVC against its own OCCT 7.8;
  `vendor/opencascade-sys/STONEPATH.md` lists the changes.
- **Test fixtures:** an 80 × 50 × 20 block with a stepped pocket, two holes and a chamfer,
  built with OCCT in test code and committed as STEP, STL and 3MF.
- Decision D53 records the conventions (placement, face and edge ids, units) and the
  Windows OCCT build notes.

## M2 redesign, step 2 — Feature tree, inspector and project state (2026-11-29)

- **Project store** (`app/src/project/`, Zustand) is the single source of truth. Every
  change is an undoable command: Undo/Redo in the app bar and Ctrl+Z / Ctrl+Y, with the
  action named ("Undo Edit Pocket: Max stepdown"). Undoing back to the saved state clears
  the `*`.
- **Operation status**, as an icon, a word and a tooltip: Up to date, Needs regenerating,
  Generating (spinner), Warning, Error, Suppressed (muted, struck through). It is derived
  from what each operation reads: editing a stepdown marks only that operation, editing a
  tool only the operations using it, and undo brings the old status back. Nothing
  regenerates by itself unless **Auto-generate** is turned on.
- **Feature tree:** Project → Models (show/hide) / Tools / Setups → numbered operations.
  - Click selects (Shift/Ctrl for several); double-click or F2 renames.
  - Context menu: New operation ▸, Generate, Duplicate, Suppress, Delete, Post this setup.
  - Drag to reorder, or onto another setup to move.
  - Full keyboard (ARIA tree). Delete asks first, naming the item.
- **Inspector:**
  - Setup: a WCS zero picker over a stock drawing, the stock, fit to drawing, and the post.
  - Tool: shape and size, and feeds marked "Placeholder — set for your material".
  - Operation: tabs Tool · Geometry · Heights · Passes · Linking, errors under each field,
    and a side view of the heights.
  - New setup, tool and operation open as forms. An operation is added only when its form
    is complete, using the profiles picked in the view.
- **Generation off the UI thread:** "Generating 2 of 5: Pocket" with a progress bar and
  Cancel (stops before the next operation and changes nothing). Unchanged operations are
  reused from a cache. Toolpaths arrive as one binary buffer of typed arrays.
- **Links:** clicking an operation in Messages selects it and frames the move. Selecting a
  G-code line (click or arrow keys) selects its operation and highlights the move in the
  view. The selected operation's toolpaths are drawn in `brand` and the others dimmed.
- **Files:** File menu with New, Open, Open recent (desktop), Save, Save as. Unsaved
  changes ask Save / Don't save / Cancel; the name shows `*` while unsaved.
- **Core:**
  - operations have ids (D49);
  - posts record which move each G-code line belongs to (`Post::emit_mapped`; G-code text
    unchanged);
  - preview runs say where each move is drawn.
- **App:** background generation jobs with a cache and cancel (`jobs.rs`, D50). The
  desktop app can open a recent file by path.
- `/gallery` adds the status icons, live feature tree and inspector, menus, dialog,
  SpecForm, WCS picker and heights diagram. `src/project/README.md` describes the layer.
- Decisions D49–D52.
- Tests:
  - Rust: 143 core unit + 13 golden + others, all pass; app 12 (5 new), including every
    golden file posted byte for byte through a background job.
  - UI: 65 (16 new), including undo/redo of 20 mixed edits back to the exact original,
    what marks what, and the M1 fixture rebuilt through the forms and commands giving the
    fixture's model.
  - Browser (Playwright, `npm run e2e`): 3 tests. Generating 5 uncached operations keeps
    every frame at 16.7 ms (1668 frames, max 16.8 ms); cancel changes nothing; the M1
    golden through the UI; a stepdown edit marks one operation and Ctrl+Z restores it.
  - New dev dependency: `@playwright/test`.

## M2 redesign, step 1 — Theme and app shell (2026-11-29)

- The app is now React 19 + TypeScript. New dependencies:
  - `zustand` (shell state);
  - `@tanstack/react-virtual` (G-code view);
  - `@fontsource` Inter, Space Grotesk and JetBrains Mono, bundled with the app so no font
    loads over the network.
- Theme:
  - the StoneSender tokens and component CSS are loaded at the root;
  - `data-theme` on `<html>` switches between Dark (the default) and Light;
  - the choice is saved.
- `theme/stonepath.css` adds tree, input and field, tabs, menu, toolbar, dock and resize
  handle components, using tokens only. They are documented in `src/theme/README.md`.
- React wrappers in `src/ui/`: `Button`, `StatusBadge`, `Seg`, `Panel`, `Label`, `AppBar`
  (with the StonePath lockup), `Field`, `Tabs`, and `GcodeView`, which is virtualised and
  handles 100k+ line files.
- Shell layout:
  - App bar: the lockup, the project name (with `*` when unsaved), the
    Model · Setup · Simulate switcher, a theme toggle, and **Post…** as the one primary
    action. Post explains why it is disabled.
  - A project panel, the viewport and the inspector side by side, and a collapsible bottom
    dock with Messages (validator issues, each as a badge and a word) and G-code.
  - The side panels and the dock resize, by mouse or keyboard. Their sizes are saved and
    clamped so the viewport keeps its minimum.
- The M2–M7 panels and viewer keep working inside the shell (`legacy.ts`, formerly
  `main.ts`):
  - their CSS is rewritten onto tokens;
  - the workspace switcher shows the sections that belong to each mode;
  - "Generate & export" sits in the inspector.
- Viewer colours come from tokens and follow theme changes:
  - non-cutting moves are dashed `line-strong` and cutting moves `ink-muted`;
  - entries are `hold` and leads `run`;
  - selection is `brand`, the WCS uses the axis colours, and the background is
    `surface-sunken`.
- Desktop window: minimum 1280 × 800.
- Dev-only `/gallery` shows every component in both themes. Production builds leave it out.
- Tests: 49 UI (13 new), including a check that no hard-coded hex colour appears outside
  `theme/stonesender/`, and one that click handlers sit only on real buttons and inputs.

## M2 redesign, step 0 — Inputs and decisions (2026-11-29)

- The redesign plan is in `docs/STONEPATH_M2_PLAN.md`, with a step checklist in
  `STONEPATH_PLAN.md`.
- StoneSender design system added under `app/src/theme/stonesender/`, taken from the
  owner's "StoneSender" design system and left unchanged. It contains:
  - `README.md` and `tokens.json`;
  - `components/bundle.css` and each component's README;
  - the four logo SVGs and their README.
- `tokens.css` is generated from `tokens.json` (`npm run tokens`). It defines one CSS
  variable per token, with Dark as the default theme and Light under
  `data-theme="light"`. A test checks that it matches `tokens.json` and defines every
  variable `bundle.css` uses.
- Decisions D44–D47:
  - where the design system comes from;
  - React + Zustand + react-three-fiber for the new UI;
  - STEP import through OCCT behind a `step` feature, to be proven in step 3;
  - branding, window size and scope.
- The app itself is unchanged in this step. Tests: 36 UI (3 new).

## M7 — StoneSender integration (2026-11-29)

- New post flavour `PostKind::StoneSender` ("GRBL for StoneSender"). The G-code is the
  plain GRBL post's, plus:
  - a `;stonesender {...}` header: job, stock in work coordinates, one record per tool,
    and one record per operation before its moves;
  - the first tool as `Tn`, later tools as `M5` + `Tn M6`. StoneSender stops there,
    guides the change and re-probe, and never sends M6 to GRBL. The plain post still
    uses `M0`.
- `PostConfig.spin_up_secs` (both flavours): a `G4` pause after each spindle start.
  It is absent or 0 by default, so older files are unchanged.
- Comments and header text are made safe: GRBL acts on `?`, `!` and `~` anywhere,
  comments included, so these become `_`. `°`, `Ø`, `"` and dashes get ASCII
  spellings. Existing goldens are unchanged.
- `stonepath_core::stonesender`:
  - parses StoneSender machine profiles, both stored and exported
    (`.cncprofile.json`, schema version 1);
  - refuses non-router machines;
  - maps a profile to `Machine`.
- `Machine` gains two optional fields:
  - `envelope` (travel X/Y/Z): when set, generating warns if the job spans more than
    the machine travels;
  - `profile`: the StoneSender profile name.
- App:
  - "Import from StoneSender…" in the Machine section lists the profiles StoneSender
    saved on this computer, with the current one marked, or picks an exported file. It
    fills the form; the tool change time stays StonePath's to enter.
  - Saving an imported profile switches every setup to the StoneSender post with the
    profile's spin-up pause.
  - The setup form gains "G-code for" (plain GRBL / GRBL for StoneSender) and a
    spin-up pause field.
  - The machine form gains optional travel fields.
- Fixtures: `m7_stonesender` (the M3 part, StoneSender post, 4 s spin-up) with a golden
  `.nc`, and three StoneSender profiles in `tests/fixtures/stonesender/`.
- Tests:
  - 139 core unit (6 new for M7), 13 golden;
  - 7 app command-layer (1 new);
  - 33 UI (2 new).

## M6 — 2D Adaptive (2026-11-29)

- `ops::adaptive`: 2D Adaptive clearing of closed outlines (nesting gives islands) with a
  flat or ball endmill.
  - The load (material removed per unit of path, i.e. the radial engagement; a full slot is
    the tool diameter) is held at `optimal_load` at every step. Climb keeps the material on
    the right, conventional on the left.
  - New regions are entered by helix, the only full-width cut. The helix is sized to the room
    available, up to the ramp's diameter.
  - A last pass runs along the walls and islands, leaving the wall stock.
  - The 2D plan is cut at every stepdown.
  - `min_cutting_radius` limits turns into the material.
  - Errors: a non-endmill tool, a load ≤ 0 or ≥ the tool diameter, or no helix ramp.
  - Warnings: finishing passes and leads (both unused), regions too narrow for a helix, and
    material left within reach.
- `stonepath_core::engagement`: measures the load along any toolpath on exact geometry
  (swept polygons against the material left, kept in tiles). It is independent of the
  planner's raster.
- Linker: the stay-down check sweeps only the cuts near the link (it was all cuts so far,
  which was slow after an adaptive level). Output is unchanged.
- `stonepath-core` and `clipper2-rust` build at `opt-level = 2` in dev builds (root and app
  workspaces). Tests and the dev bridge plan adaptive paths in seconds instead of minutes.
- App: a 2D Adaptive form (optimal load, min cutting radius, helix diameter and angle,
  stepdown, stock, stay-down, heights) and an "Add 2D Adaptive…" button. Only endmills are
  offered. The load must be under the tool diameter. Nothing is pre-filled for load, helix or
  depth.
- Fixture: `m6_adaptive`, a 50 × 34 pocket with a Ø12 island, 6 mm tool, load 1.2, two
  levels and 0.2 wall stock. It has a golden `.nc`, an engagement acceptance test and a
  height-map check (`tests/engagement_m6.rs`).
- Tests: 133 core unit (14 new for M6) + 12 golden + 2 M6 acceptance + 9 sim checks +
  round-trip suites, 6 app command-layer, 31 UI (4 new).

## M5 — Remaining 2D ops (2026-11-29)

- `ops::bore`: circles only. A helix in half-turn arcs at the cut feed down to depth, then a
  flat ring, then an optional finishing ring at the wall. The tool exits through the center
  when the ring clears it; otherwise it leaves a core and warns. Pitch must be > 0 and at most
  the flute length.
- `ops::slot`: closed outlines are recognized as straight slots (obround or rectangle, any
  angle) and must be as wide as the tool. Square ends warn. Open polylines are used as center
  lines. The tool goes back and forth along the center line, plunging at the ends.
- `ops::trace`: the tool center follows lines and outlines (no offset). Open paths alternate
  direction between depths.
- `ops::engrave`: V-bit or chamfer mill on the geometry. The depth comes from the cut width
  (`(w/2 − tip)/tan(½ angle)`) or is given directly; it is rejected if it is deeper than the V.
- `ops::chamfer`: 2D Chamfer on closed outlines with a cone tool. It runs outside outer
  outlines and inside holes (side decided by nesting), at depth `W/tan(½ angle) + tip offset`,
  offset so the cone meets the edge. A chamfer wider than the cone is rejected.
- Pocket `rest_machining`: clears only what the earlier enabled pockets in the setup could not
  reach at this depth (e.g. corners left by a larger tool).
- Multiple setups: generate and simulate any setup (core already took a setup index; the app now
  uses it).
- Fix: `serde_json` parses floats exactly (`float_roundtrip`). Saved projects now reopen
  bit-for-bit, so DXF-derived arc points match.
- Fix: a pocket ring entered at its own vertex no longer plunges twice.
- App:
  - Bore, Slot, Trace, Engrave and 2D Chamfer forms, each with a geometry hint. Engrave and
    Chamfer only offer cone tools.
  - Pocket gains a rest machining checkbox.
  - The tool form adds V-bit (angle, tip diameter) and chamfer mill (angle).
  - A setup picker adds and deletes setups (a new setup copies the stock and origin). With
    several setups, the export file name includes the setup name.
- Fixtures: `m5_part.dxf` with `m5_bore`, `m5_slot`, `m5_trace`, `m5_engrave`, `m5_chamfer`
  and `m5_rest` projects. Each has a golden `.nc` and height-map checks
  (`tests/sim_checks_m5.rs`).
- Tests: 119 core unit (15 new for M5) + 11 golden + 9 sim checks + round-trip suites, 6 app
  command-layer, 27 UI.

## M4 — Simulation & tool library (2026-11-29)

- `estimate`: cycle time from a GRBL-style planner — per-axis max rates and accelerations,
  junction deviation, trapezoidal look-ahead between sync points (dwells, tool changes,
  spindle-speed changes), rapids split like the post, arcs chorded like `$12`. Reports
  cutting / rapid / dwell / tool-change time, per-op times and path lengths, and a timeline
  of every piece of motion for playback. `Generated::estimate`; the CLI prints it.
- `model::Machine` (optional on the project, no defaults): rapid rates, accelerations,
  junction deviation, tool-change time. Without it only cutting time is reported.
- `sim`: every tool shape — flat, ball, cones (drill points, V-bits, chamfer mills) — exact
  for level and vertical moves, convex search for ramps; dirty-rectangle tracking;
  `SimSession` replays a program and seeks to any time, returning only changed cells;
  `auto_cell` keeps grids under 250k cells. The M3 hole check now expects the 118° point.
- `library`: tool library file (tools with feeds presets per material), validation, copy
  into / from project tools.
- App:
  - Simulate: remaining stock as a shaded height map with walls, tool body at the tip,
    play / pause, speed 1×–1000×, scrub slider, jump to start / end, current op.
  - Generate shows the cycle time, with per-op times.
  - Machine section for the motion limits (GRBL `$110`–`$112`, `$120`–`$122`, `$11`).
  - Tool library: store a project tool's feeds for a material ("→ Library"), add a library
    tool to the project with a chosen preset, delete tools / presets, import (merge) and
    export. Kept in the app config folder (`tool_library.json`).
- Tests: 104 core unit + golden, sim and round-trip suites, 6 app command-layer, 22 UI.

## M3 — Pocket, Drill, Face, Tabs, Ramps (2026-11-29)

- `ops::pocket`: 2D Pocket from any set of closed profiles (nesting parity → pocket / island /
  pocket…), offset rings cleared inside-out per region, helix entry with fallback to zigzag and
  then plunge (warned), wall/floor stock, finishing passes at the wall last with leads.
- `ops::drill`: Simple / Peck / Chip-break cycles expanded into moves, dwell (`G4 P`), optional
  diameter filter, shortest-tour hole order.
- `ops::face`: Raster (zigzag at any angle) or Spiral over the stock grown by an overhang,
  optional multiple depths.
- Contour: tabs (count or spacing; rectangular or triangular), deepest-nested profiles first then
  nearest, stay-down between profiles.
- `link`: rewritten linker — helix/zigzag entries at the tool ramp feed, stay-down linking only
  through already-cut material, contour cuts with tabs.
- `geom`: arc fitting of offset output (`fit`), region queries (`region`), open-path sweeps,
  path splitting by length. Contours and pockets now emit G2/G3 at corners.
- Toolpath IR: `Seg::Dwell` / `MoveKind::Dwell`. Validator: stepdown is measured per run of
  plunge/ramp moves (a helix is one step), dwell checks.
- `sim`: height-map stock simulation for flat endmills and drills (used by tests now; viewer in M4).
- App: Pocket, Drill and Face forms; contour form gains tabs and stay-down; tool form gains type
  (flat / ball / drill) and point angle; form fields can depend on selects and checkboxes.
- Fixture `m3_part` (pocket + island + 4 holes + outline with 4 tabs): golden G-code and sim
  checks (floor, island, holes, frame, tab widths). `m1_plate.nc` re-blessed (corner arcs,
  direct final retract).
- Tests: 98 core, 3 app command-layer, 16 UI (the M3 fixture is rebuilt exactly from form values).

## M2 — Viewer app (2026-11-28)

- `app/`: Tauri 2 desktop app with a TypeScript + three.js UI (no UI framework).
  - Import DXF (with units choice for unitless files), profile list, click-to-select outlines.
  - Setup form with "fit stock to geometry", WCS origin choice; tool form (no default feeds);
    2D Contour form (side guessed from geometry, depth, stepdowns, stock to leave, finishing
    passes, arc/line leads, heights); operation list with enable, reorder, edit, delete.
  - Generate → preview colored by move kind (toggle per kind, top/iso views), issues list,
    Export G-code only when the validator reports no errors and the preview is current.
  - New / Open / Save / Save as for `*.stonepath.json`; window title shows unsaved changes.
- File dialogs and file I/O live in Rust commands; the page has no filesystem permissions.
- Dev bridge (`--features dev-bridge`): the same command layer over local HTTP so the UI runs
  and can be tested in a plain browser.
- `stonepath-core::preview`: toolpaths and profiles flattened for display
  (`tol::PREVIEW_CHORD_TOL`, never used for G-code). `ImportResult` is now `Serialize`.
- Tests: 3 command-layer tests (golden through the app layer), 12 UI tests — including
  rebuilding the M1 fixture exactly from form values.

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
