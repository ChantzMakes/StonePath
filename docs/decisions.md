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
- One setup is simulated at a time, from untouched stock (no carry-over between setups; still
  true after M5, see D33).

## D27 — Path-following ops share one pattern (M5)

Trace, Slot and Engrave put the tool center on a path (`ops::shared::follow`):
- Open paths alternate direction from one depth to the next.
- Closed paths repeat.
- Between depths the tool plunges in place.
- Depths step by `max_stepdown` only when it is > 0; otherwise there is one pass at the bottom.

Leads and ramps do not apply to cutting on the line. If they are set, they are dropped with a
warning rather than an error, so an op copied from a contour still generates.

## D28 — Engrave and 2D Chamfer get their depth from the tool (M5)

For a cone of half-angle α and tip radius t:
- **Engrave:** depth = (w/2 − t)/tan α for a target width w, or a given depth. It must not
  exceed the V's own depth (R − t)/tan α.
- **Chamfer:** with width W and tip offset e:
  - the tip runs at top − (W/tan α + e);
  - the tool center sits t + e·tan α outside the edge;
  - the tool must satisfy t + (W/tan α + e)·tan α ≤ R.

Both ignore the op's bottom height and replace it with top − depth (the forms store 0 as
"unused"). This keeps one source of truth for the depth.

The chamfer side comes from nesting among all closed profiles in the project: an odd depth means
a hole, which is chamfered inside; everything else is chamfered outside. Open profiles are
rejected.

## D29 — Slot recognition (M5)

A closed outline is a slot if it is straight and as wide as the tool:
- The narrowest direction over the convex hull's edges gives the width and axis.
- The area must match an obround (round ends) or a rectangle (square ends) within 1%.
- The width must match the tool within `DIAMETER_MATCH_TOL`, else it is an error (use Pocket or
  Contour for wider slots).
- Square ends warn, because a full-width tool leaves them round.

The center line runs between the end-arc centers. Open polylines are taken as center lines,
and circles are rejected (Drill / Bore).

## D30 — Bore: helix at the cut feed, center exit only when clear (M5)

The bore ring radius is r_final = r_hole − r_tool − wall stock. The rough ring is r_final minus
the finishing stepover when a finishing pass is on:
- The helix descends in half-turn arcs at `pitch` per turn, as `Feed` moves at the cut feed (it
  is the cut, not an entry ramp).
- A full flat turn follows at depth, then the finishing ring.
- Climb is CCW.
- A pitch above the flute length is an error, like stepdown in the validator.

If the rough ring's inner edge reaches the center (r_rough ≤ r_tool), the tool moves to the
center before retracting. Otherwise a core is left standing: the tool retracts at the wall and
the op warns (pocket it, or use a larger tool).

## D31 — Rest machining from earlier pockets in the setup (M5)

A pocket with `rest_machining` computes what earlier, enabled Pocket2D ops in the same setup
cleared, but only those that reach at least this op's floor:
- Each earlier pocket's cleared area is offset(offset(region, −(r + wall)), +r). Stepover
  scallops are ignored: they are below the finishing tolerance of the rest tool too.
- Leftover = region − cleared. It is opened by `tol::REST_MIN_WIDTH` to drop numeric slivers.
- The op's first-level tool-center region is intersected with offset(leftover, r − REST_MIN_WIDTH).
  The tool must reach *into* the leftover, not just touch it, so the same tool twice cuts
  nothing.
- With no qualifying earlier pocket, the op warns and clears the whole pocket.

Earlier ops are found by position in the setup, so reordering changes the result, as in Fusion.

## D32 — Exact float round-trips in project files (M5)

`serde_json` is built with `float_roundtrip`. Its default float parser can be one ULP off, so a
saved and reopened project was not bit-identical; DXF arc points showed it first. Projects must
reopen to exactly the same geometry, or goldens would depend on whether a project was read from
disk.

## D33 — Known M5 limitations

- Setups are independent: no stock carry-over between setups in the sim, and rest machining
  only looks at pockets in its own setup.
- Bore takes circles only. Arbitrary round-ish polylines go through Pocket.
- Slot recognizes straight slots only (no arcs or bent slots); use Trace with a full-width tool
  for those.
- Engrave does not do V-carving (variable depth to fill shapes); it cuts on the line at one
  depth.
- The validator's per-pass stepdown check covers Trace/Slot/Engrave. Bore's helix is checked
  through its pitch (≤ flute length) instead.

## D34 — Adaptive load = material removed per unit of path (M6)

The "load" that 2D Adaptive holds is the area of material a piece of path removes divided by
its length. On a straight pass this is the radial engagement (the stepover), and a full-width
slot has load = tool diameter. It measures what the tool actually does over a stretch of
path, including the extra material swept on the outside of a turn. An instantaneous
engagement angle misses that: the first planner used the engagement arc at each point and
overloaded by up to 50 % in turns toward the material. The planner and the checker (D36) use
the same definition.

## D35 — Adaptive planner: raster walk at a target load (M6)

Our own design. FreeCAD Path's Adaptive is LGPL. No FreeCAD code was read or reused for this;
only the general idea of engagement-controlled clearing is shared.
- Material is a raster (cell ≤ min(load/20, r/30), coarsened above 4 M cells). A cell is cut
  once its center comes within the tool radius of the path.
- The tool walks in steps of max(r/6, 2 cells). Each step's turn is found by a scan plus
  bisection so the step's load (D34, counted on the raster crescent the step sweeps) is as
  high as possible without passing `optimal_load − 1.5 cells`. Climb turns toward material
  on the right. Positions outside the tool-center region count as infinite load.
- When a walk runs out of material, the next one starts next to the nearest material inside
  the tool-center region, found near the tool first. If there is none, a distance transform
  over a raster 4× coarser finds one, and the start is checked on the fine raster. The start
  is then traced back along the material front to where the front begins, so a pass takes
  the whole front, not its tail. That cut the passes on a rectangle from 665 to about 100. It
  is then moved back along its way in until the tool is clear of material, so a plunge or
  link there cuts nothing.
- Links stay at depth within the stay-down distance when the straight way is clear on the
  raster, else they retract.
- A last pass follows the tool-center region's rings (walls and islands). Clearing stops once
  that pass would stay within the load everywhere.

## D36 — Engagement checker on exact geometry (M6)

`engagement()` sweeps the real output moves (arcs flattened at `CHORD_TOL`) as polygons and
subtracts each sweep from the material left at that depth. The material is kept in square
tiles of max(4r, 10) mm so each subtraction touches small polygons: the first version
compared against every earlier nearby sweep and took 5 minutes on the fixture, the tiled one
takes about 1 s. A deeper level starts from fresh material. Entry moves (ramps, a helix's flat
turns and the move back to its center) are swept but not reported. A vertical plunge sweeps
nothing, so plunging into material shows up as load on the next move. That is how the checker
caught passes whose start overlapped material.

It shares no code with the planner (polygons vs raster), which is why it can serve as the
acceptance check.

## D37 — Adaptive entries: helix only (M6)

The helix is the one place the tool cuts full width, so 2D Adaptive requires a helix ramp
(no plunge or zigzag fallback, unlike Pocket). Its radius is the ramp's diameter / 2, reduced
to the room the region has. A region with no room for a helix of at least two steps is left
with a warning. Material next to cleared space that no walk can take (corners a turn limit
keeps the tool out of) gets no helix: it is left and reported as "left uncut".

## D38 — Core optimized in dev builds (M6)

Root and app workspaces build `stonepath-core` and `clipper2-rust` at `opt-level = 2` in the
dev profile. Unoptimized, the adaptive planner and its tests ran 10–20× slower (minutes per
fixture), and the dev bridge was unusable. Debugging the core in a debugger can lower it
locally.

## D39 — Known M6 limitations

- Corners and walls are finished by many short passes (the tool cannot follow a front into a
  convex corner of its center region), and then the wall pass. The engagement holds, but the
  path is busy there and has many links. A dedicated corner strategy (e.g. trochoidal
  clean-up) is future work.
- The plan is computed once and replayed at every depth: no stock-aware deeper levels (rest
  material from a previous level is not used to plan the next).
- The planning raster limits accuracy to about 1.5 cells. The load target is lowered by that
  much to stay under `optimal_load`.
- Planning time grows with pocket area / load. The 50 × 34 fixture plans in about 2 s
  optimized, and large pockets coarsen the raster.

## D40 — How StonePath integrates with StoneSender (M7)

What StoneSender takes in, from its repository (`src-tauri`, `crates/grbl-core`, `src/lib/job`,
`fusion360/stonesender.cps`):
- G-code files the user opens. There is no job format and no API. It also has no file
  association, command-line argument or deep link.
- An optional `;stonesender {json}` header, written by its Fusion 360 post. StoneSender
  reads it for the job panel, the stock and tool display, and its checks.
- `Tn M6` as a guided manual tool change (StoneSender stops, re-probes, then continues).
  `M0` on plain GRBL is only a pause: GRBL can't jog in Hold, so Z can't be re-zeroed
  there.
- Machine profiles kept in its app data folder (one JSON file each, schema version 1), and
  exported as `.cncprofile.json`.

So StonePath:
1. writes that G-code dialect (D41);
2. reads the profiles rather than duplicating them (D42).

The plain GRBL post stays the default for other senders.

## D41 — StoneSender post flavour (M7)

The plain GRBL emitter with a flag, not a second post. The motion is identical, so every
check made on GRBL output still holds. In StoneSender mode:
- Header records follow the Fusion post's shapes:
  - `job` (generator, milling, mm, program = setup name, wcs 1);
  - `stock` (min/max in work coordinates);
  - one `tool` per tool used, in StoneSender's kinds:
    - a V-bit with a tip is an `engraver`;
    - a chamfer mill is a `vbit`;
    - angles are clamped to 5–179;
  - then an `op` record ahead of each operation's moves.
- The first tool is `Tn` (already loaded), later ones `M5`, a comment, `Tn M6`.
- The spin-up pause (`G4 P…`) belongs to both flavours. StoneSender's pre-flight asks for
  it, and other senders benefit too.

The text in comments and the header is limited to printable ASCII without `( ) ? ! ~ " \`.
GRBL acts on `?`, `!` and `~` at once, even inside a comment, if a sender streams comments.
Common symbols get spellings (`°` → deg, `Ø` → D, `"` → in) instead of `?`, which was itself
unsafe.

## D42 — StoneSender profile import (M7)

Read from a profile:
- `motion.maxRate`: X/Y take the smaller of the two;
- `motion.acceleration`: likewise;
- `motion.junctionDeviation`;
- `geometry.envelope`;
- `spindle.spinUpDelaySec`.

Everything else is ignored. Other schema versions are refused with a clear message.
Laser and rotary profiles are refused, since StonePath makes router jobs. Combo profiles are
accepted.

StoneSender has no tool change time, so StonePath keeps its own and asks for it.

Where the logic lives:
- `stonepath-core` only parses text;
- the app finds StoneSender's folder: Tauri's app data dir for
  `com.chantzmakes.stonesender` (`%APPDATA%`, `~/Library/Application Support`,
  `$XDG_DATA_HOME` or `~/.local/share`).

The import fills the form instead of saving straight away, so the user sees the values
first. `Machine.profile` keeps the profile name only while the limits and travel still match
it.

`envelope` drives a warning when the job's X, Y or Z span is larger than the travel. The
span counts arc extremes. Where the job sits depends on the work zero set at the machine, so
only the size can be checked here; StoneSender checks the real position.

## D43 — Known M7 limitations

- No "Send to StoneSender" button. StoneSender can't receive a file from another program
  yet: it has no file association, command-line argument or deep link. That work belongs in
  StoneSender. Meanwhile the user exports the `.nc` and opens it there.
- The profile is copied, not linked. If the profile changes in StoneSender, import it again.
- Tool numbers in the header are StonePath's. StoneSender compares them with its own tool
  library and warns on a mismatch; it does not change them.
- The `program` field is the setup's name. Each setup is its own job (one `.nc` per setup).
- The job-size check compares spans only (see D42).

## D44 — StoneSender design system: source and layout (M2 redesign, step 0)

The plan names a `StoneSender.zip`. The same design system lives in the owner's "StoneSender"
Design System artifact (version of 2026-11-27), which is where it was taken from. Its
`project/` files are copied byte for byte into `app/src/theme/stonesender/`:
- `README.md`, `tokens.json`;
- `components/bundle.css` and the component READMEs (AppBar, Button, DRO, GcodeView,
  JogPad, StatusBadge);
- `assets/Logos/README.md` and the four logo SVGs. These are stored as assets in the
  artifact and renamed here to their names in `design-system.json`.

Not copied:
- the per-component `preview.html` pages and the cover: they load fonts from Google over
  the network, which the plan rules out for the app;
- `design-system.json`: catalogue metadata for the artifact viewer.

The design system has no `tokens.css`. Its README asks for one custom property per token
with the theme switched by `data-theme`, so `src/theme/tokens.ts` generates it from
`tokens.json`:
- colours go under `:root, [data-theme="dark"]` and `[data-theme="light"]`, so Dark is the
  default with no attribute;
- families become `--font-display`, `--font-sans` and `--font-mono`;
- type styles become `--type-<style>-size`, `-line` and `-weight`;
- spacing, radius and size tokens keep their names (`--space-4`, `--radius-md`,
  `--control-h`).

A test keeps `tokens.css` in step with `tokens.json` and checks that every variable
`bundle.css` uses exists. To update the design system, replace the copied files from the
artifact and run `npm run tokens`.

## D45 — Frontend: React, Zustand, react-three-fiber (M2 redesign, step 0)

The plan defaults to React, unless the existing shell uses another framework. The current
app uses none: plain TypeScript, with about 2,100 lines of imperative DOM code in
`main.ts` and three.js used directly. The owner chose React (2026-11-29), because steps 1–4
are written around:
- React component wrappers;
- a Zustand store with an undo stack;
- `@react-three/fiber` and `drei` for the viewport;
- `@tanstack/react-virtual` for the G-code view.

What is kept as it is:
- the Rust command layer, the dev bridge, and `backend.ts`;
- the pure TypeScript modules (`model.ts`, `opvalues.ts`, `library.ts`, and the parsing
  in `forms.ts`) with their tests.

Step 1 brings in React and rebuilds the UI panel by panel. The old `main.ts` and
`viewer.ts` stay in use until their replacements reach the same features, so the app never
loses features between commits.

## D46 — STEP import through OCCT, behind a feature (M2 redesign, step 0)

The default is `opencascade-rs` (OCCT bindings) in the new `stonepath-model` crate, behind a
cargo feature `step`. It is off by default, so the core, CI and the mesh formats don't
depend on a C++ toolchain.

OCCT builds from source with CMake and a C++ compiler. CMake is not on this machine's PATH
yet, and CI runs on `ubuntu-latest` and `windows-latest`. The build is therefore proven at
the start of step 3:
- `cargo build -p stonepath-model --features step` on Windows, locally and in CI.

If it can't be made to build on Windows CI, the plan's fallback applies: `opencascade.js`
(WASM) in the frontend, which sends the triangulated B-rep and the face and edge ids to Rust.
STL, OBJ and 3MF import stays pure Rust (`stl_io`, `tobj`, a zip reader for 3MF) whichever
way STEP goes.

## D47 — Branding, window and scope for the redesign (M2 redesign, step 0)

- Wordmark: **Stone** in `mark-ink` and **Path** in `brand-text` (Space Grotesk 600),
  following the StoneSender lockup rules. It sits beside the StoneSender mark until the
  owner supplies a StonePath mark.
- Window: minimum 1280×800, Dark theme by default, and the theme choice is saved.
- Scope: 3D models (STL, OBJ, 3MF, STEP) are imported only to get 2D/2.5D geometry: flat
  faces, wall loops, holes, outlines, silhouettes and sections. 3D surfacing toolpaths stay
  out of scope (plan §1).
- StonePath doesn't drive the machine: no Stop button, DRO or jog pad. Those components
  stay in the copied design system as reference only.

## D48 — The React shell hosts the old panels until they are replaced (M2 redesign, step 1)

Step 1 builds the window: app bar, three columns and dock. The feature tree, inspector and
new viewport come in steps 2–3. So that no feature disappears in between (D45), the shell
hosts the M2–M7 UI:
- `legacy.ts` (the old `main.ts`) starts after the shell's first render and fills the
  `#sec-*` sections and the viewport elements.
- React renders those host elements once, in memoised components, and never touches their
  children.
- `legacy.ts` reports to the shell store: the project name and unsaved state, the generated
  output (G-code, issues, stale), and the Post action. The app bar and dock read them from
  there.
- The Model · Setup · Simulate switcher shows the sections for each mode (CSS on
  `data-mode`); the Project section shows in every mode.
- "Generate & export" moves into the inspector so the right column has real content before
  step 2.

Other choices in this step:
- **Preferences:** the theme and panel sizes are saved in the webview's `localStorage`
  (`stonepath.theme`, `stonepath.layout`), which the desktop app keeps per user. Sizes are
  clamped on load and on window resize: the project panel is 260–560 px, the inspector
  280–520 px, and the viewport keeps at least 400 × 240 px.
- **Resize handles** are `<button>`s in the gaps between panels. The plan asks that every
  interactive element be a real button or input; a handle can be dragged, or focused and
  moved with the arrow keys.
- **Viewer colours** are tokens read from the computed style when drawn, and again when the
  theme changes:
  - rapids and retracts are dashed `line-strong`, and feeds `ink-muted` (plan step 3);
  - entries (plunge, ramp) are `hold`, and leads `run`. The toggle legend names every kind,
    so colour is never the only cue;
  - simulated stock shades from `ink-muted` (untouched) to `brand` (deepest cut).

## D49 — Operations have ids (M2 redesign, step 2)

The tree, undo, status, the generation cache and the G-code ↔ move links all need to name
an operation that may be reordered, moved to another setup or duplicated. So every
operation has a numeric `id` (`OpCommon.id`):
- It is assigned on load by `Project::assign_op_ids`: unique ids are kept; missing (0) and
  repeated ones get the next free numbers, in setup and operation order.
- Older files have no ids (`serde(default)`) and load unchanged; ids are saved from then
  on, so they stay stable across sessions. An id of 0 means "not assigned" and is not
  written. The format version is unchanged: an older StonePath ignores the field.
- Issues carry `op_id`, so Messages can select the operation and frame the move.

## D50 — Generation runs as a background job, polled (M2 redesign, step 2)

`app/src-tauri/src/jobs.rs`:
- `generate_start` runs a setup's enabled operations on a worker thread, one at a time,
  and returns a job id at once. The UI polls `generate_status` every 60 ms for "n of m"
  and the current operation. Polling, not Tauri events, so the browser dev bridge and the
  desktop app share one code path; 60 ms is far below what a person notices.
- **Cancel** (`generate_cancel`) is checked between operations: an operation, once
  started, finishes (the slowest, an adaptive clear, takes a few seconds). A cancelled job
  changes nothing: output and statuses stay as before.
- **Cache:** each operation's result is kept under a hash of everything it reads: the
  operation, its tool, the profiles it references, the units, and its setup's name, WCS,
  stock and post. Rest machining also reads the earlier operations and every tool and
  profile. Unchanged operations are reused, so editing one stepdown regenerates one
  operation. The UI's status fingerprint (`project/status.ts`) uses the same inputs.
- **Toolpaths** come back as one binary buffer from `generate_paths` (format v2, all
  little-endian u32 unless noted): a header (runs, vertices, moves, lines); runs
  `[op_id, kind, first_vertex, count]`; moves `[op_id, move_index, first_vertex,
  last_vertex]`; one move row per G-code line (`u32::MAX` = none); then f32 xyz vertices.
  The viewer draws straight from views into the buffer (no JSON, no copies). The line map
  comes from `Post::emit_mapped`, which records the move each emitted line belongs to; the
  G-code text is unchanged (all golden files post byte for byte through a job, tested).

## D51 — Undo keeps snapshots; operation status is derived (M2 redesign, step 2)

- **Undo:** every change is a command, a pure `Project → Project` function
  (`project/commands.ts`), run through `store.exec(label, fn)`. The stack keeps the
  before and after projects and the selection, up to 200 steps. Projects are tens of kB,
  so snapshots are cheap and undo can't drift from redo, which inverse commands could.
  Undoing back to the saved state clears the unsaved mark.
- **Status:** nothing marks an operation by hand. After a job, each operation's record is
  `{fingerprint of its inputs, result}`. An operation is Up to date while its current
  fingerprint matches, Needs regenerating when it doesn't, and Warning/Error from the
  result. Undo restores the old fingerprint, so the old status comes back for free.
- **Auto-generate** is off by default (no silent regeneration). When on, it runs 600 ms
  after the last edit, quietly, for the setup on screen.

## D52 — New operations open as a form; old panels reached through a bridge (M2 redesign, step 2)

- **New operation** opens the operation's full form in the inspector (`newop` selection),
  like New tool and New setup. The operation is added, as one undoable command, only when
  every field parses. Depths, stepovers and ramp sizes have no defaults to invent (plan
  conventions), and a blank number would serialise as `null`, which the backend rejects
  for the whole project. It uses the profiles picked in the view when Add is pressed.
- **Legacy bridge:** DXF import, the machine and tool library sections, simulation and the
  three.js viewer are still `legacy.ts` (D48). They now read and write the project only
  through the store (`edit(label, fn)` wraps their changes as commands), and the shell
  reaches them through `project/bridge.ts` (`importDxf`, `openLibrary`, `startSim`,
  `frameMove`, …). Steps 3–4 replace them.
- **Tree rows** are `<div role="treeitem">` with click handlers, in one flat ARIA tree with
  a roving tab stop. The step 1 rule "click handlers only on real buttons and inputs" now
  also allows `role="treeitem"` and `role="option"`: both are the ARIA patterns for these
  widgets and are fully keyboard-operable.

## D53 — Model import, placement and the R3F viewport (M2 redesign, step 3)

- **Crate `stonepath-model`** reads STL (`stl_io`), OBJ (`tobj`, never loads `.mtl`), 3MF
  (`zip` + `quick-xml`; the model part is found through `_rels/.rels`, item and component
  transforms are applied) and, behind the `step` feature, STEP through OCCT
  (`opencascade-sys` raw bindings, `builtin` OCCT 7.8.1). The core crate stays free of
  OCCT.
- **Faces and edges.** STEP keeps the B-rep: ids come from `TopExp::MapShapes` (map order
  − 1), each face is triangulated with its location applied and reversed faces flipped,
  and edges are sampled with `TangentialDeflection`. A mesh gets faces by growing
  coplanar triangles (normal within `FACE_NORMAL_TOL_DEG` 0.5°, plane within
  `FACE_PLANE_TOL` 0.005 mm, the step 4 values) and feature edges where the dihedral angle
  exceeds `MESH_EDGE_ANGLE_DEG` 20°, one edge id per face pair.
- **Deflection.** Linear 0.01 mm (`STEP_LINEAR_DEFLECTION`). The plan's 0.5° angular
  deflection is not applied: the binding's `BRepMesh_IncrementalMesh` constructor takes
  only the linear value (OCCT's default angular 0.5 rad then applies). At 0.01 mm linear
  the chord error already bounds the facet size on the radii we machine; revisit if the
  binding exposes the angular argument.
- **Display mesh** goes to the UI as one binary buffer ("SPM1": counts, f32 positions and
  normals, u32 indices, u32 face per triangle, f32 edge segments, u32 edge per segment).
  Vertices are split per face so flat shading is exact and a face's vertices are its
  own. Imports run on a worker thread and are polled, like generation (D50).
- **Units.** 3MF and STEP units come from the file. STL and OBJ ask (mm or inch; the last
  answer is remembered) and the model records `units_assumed`.
- **Placement convention.** A rotation puts the chosen "up" (an axis, or a picked face's
  outward normal) on +Z, then a Z shift puts the model top at Z 0, as a drawing's top is.
  X and Y are kept, so a model already the right way up keeps its coordinates. The
  setup stores the 4×4 transform (column-major), the placed model box and the stock mode
  (relative allowances, or a fixed block with the model's position in it);
  `setup.stock` is the resolved block, so everything downstream is unchanged. A model
  the project references is loaded again from its path on open; a changed hash warns.
- **Viewport** is React Three Fiber, Z up, rendering on demand. Two cameras
  (perspective and orthographic) share three's `OrbitControls` (left button free for
  picking; middle orbits, right pans, Shift+right orbits; zoom to cursor), and switching
  keeps the apparent size. Picking is a raycast against a `three-mesh-bvh` BVH built with
  `indirect: true`, so a hit's triangle index names its face; edges are hit as lines
  within 6 px, not behind the surface; points snap to a triangle corner within 12 px.
  "Loops" picks the boundary loop of the face under the cursor through the clicked edge.
  Highlights are small overlay meshes, not colour-buffer uploads, so a 1M-triangle model
  is never re-sent to the GPU on hover. Toolpaths are one `LineSegments` per operation
  and move kind (thin lines; `LineSegments2` is left until wide lines are needed). The
  view cube is CSS 3D over the canvas, so its labels are real text in theme colours.
- **`opencascade-sys` is vendored** (`vendor/opencascade-sys`, `[patch.crates-io]` in
  both workspaces). 0.3.0 does not compile with MSVC against its own OCCT 7.8: there
  `Handle_X` is a class derived from `opencascade::handle<X>`, not a typedef, so
  `unique_ptr<Handle_X>(new opencascade::handle<X>(…))` fails (C2440). The copy builds
  `new Handle_X(…)` instead, which every compiler accepts; `STONEPATH.md` there records
  the change. Vendoring also fixes the header path on Windows: the crate adds its parent
  directory as an include path and its bridges include `opencascade-sys/include/…`,
  which the registry's `opencascade-sys-0.3.0` folder never matched (`cxx-build`'s own
  symlink fallback needs Developer Mode). No junction or `CXXFLAGS` is needed. OCCT
  builds once (about 25 minutes) into the shared target directory. The app's `step` feature is off by
  default so ordinary builds and CI stay fast; build the desktop app with
  `--features step` to read STEP files (without it, a STEP import says so and suggests
  STL or 3MF).

## D54 — Machining geometry from 3D models (M2 redesign, step 4)

- **Where derivation lives.** `stonepath-model::derive` analyses an imported model once
  (`Analysis`: welded vertices, faces with their loops, holes, edges) and derives what a
  selection gives. The app keeps one `Analysis` per file hash (`models.rs`), so picking,
  Find features and Replace model never read the file again. The core crate only
  machines what was derived and stays free of model code.
- **Exact enough without OCCT surface types.** STEP triangulation nodes lie on the true
  surface, so faces are classified geometrically from their triangles: planar when every
  vertex is within `MODEL_FLAT_TOL` 0.01 mm of the area-weighted plane. A hole is an inner
  loop of a flat face that drops away from it and fits a circle (Kåsa least squares,
  every point within `CIRCLE_FIT_TOL` 0.005 mm, at least 6 points); its wall is flooded
  over triangles perpendicular to the axis at that radius, its length is the deepest wall
  point, and it is through when the faces closing the far end point on along the axis.
  B-rep holes come out exact (Ø8.000 on the fixture). Mesh holes are marked
  **approximate**, because the circle comes from the facets.
- **Loops.** Each loop of a flat face is classified by the faces across its edges: the
  wall **rises** (a pocket wall, or an island when it is an inner loop) or **drops** (an
  opening: a hole, or a step down to a deeper floor). So a face picked as a pocket area
  keeps rising inner loops as islands and leaves openings out. Stepped pockets are
  floors linked through dropping openings (a deeper floor's centroid lies inside a
  higher floor's opening).
- **What a selection stores.** `GeometryRef` on `OpCommon::model_refs`: model id and
  hash, kind (`FaceArea`, `FaceOutline`, `EdgeChain`, `Holes`, `Silhouette`,
  `Section{z}`), ids, one signature per id, and the derived loops and holes. The project
  therefore generates without the model file. Faces, edges and holes are stored in
  **model coordinates**: core maps them through `setup.placement` when it generates, so
  turning the model in its setup needs no re-derivation. The silhouette and sections
  depend on the placement, so they are taken in setup coordinates and keep `taken_with`
  (the transform). If the placement has changed since, generation says so ("…was taken
  with the model placed differently. Reselect it.").
- **Profiles from selections.** `ops::selection::selected` gives an op its DXF profiles
  plus derived ones (`Profile::source` and `z`; ids from `DERIVED_ID_BASE`
  0x4000_0000 + k × 0x1_0000 + n). Holes become circles carrying `HoleDepth` (bottom,
  through, approximate).
- **Heights.** `HeightFrom` gains `ModelBottom`, `HoleTop` and `HoleBottom`;
  `Selection` (shown as "Selected face") is the selection's own Z (the lowest of its
  profiles). Hole heights resolve per hole in Drill and Bore; their linking heights are
  the highest over all holes (clearance, retract, feed, top) and the lowest for the
  bottom. A pocket made from a face defaults its bottom to that face.
- **Finding a selection again.** A signature is (normal, area, centroid of the outer loop)
  for a face, (unit chord, length, midpoint) for an edge, and (axis, radius, start) for a
  hole. On Replace model… each id is tried first and kept if its signature matches
  (normal within 0.5°, position within 0.01 mm, size within 1e-3 relative); otherwise
  the best-matching signature wins. Holes match from either end. Anything not found
  keeps its old geometry and gets `missing`: "Pocket floor no longer found in
  bracket.step. Reselect the face." The operation then shows Error at once (status.ts),
  and generating it fails with the same message. Operations whose selections changed
  show Needs regenerating; nothing regenerates by itself.
- **Renumbering fixture.** OCCT numbers faces in the order the shell lists them,
  whatever the build history (two build orders and a fuse-and-clean all gave the same
  ids). So `block_renumbered.step` is `block.step` with its `CLOSED_SHELL` face list
  reversed, as a re-export from another CAD can be.
- **Find features suggests, never creates.** It lists stepped pockets (one floor each),
  holes by diameter (open upward and vertical in the setup) and the outline. "Create
  operation" opens the new-operation form with the selection and what the bottom is
  measured from (the face, the hole bottoms, the model bottom, at offset 0) filled in.
  The tool, depths, stepovers and feeds stay blank until typed.
- **Simulate ▸ Compare with model.** `top_surface` samples the placed model's highest
  point at each simulation cell centre; `sim::compare` gives sim − model per cell. Above
  `SIM_CHECK_TOL` 0.02 mm it is leftover, below −0.02 mm a gouge; where there is no model,
  any stock left above the stock bottom is leftover. Deltas cross the bridge as
  base64 f32, like the simulation patches.
- **Toolpath visibility.** Each operation has an eye in the tree. Selecting operations
  shows only their paths; **All paths** in the move legend shows the others again, dimmed (in the toolbar it wrapped the toolbar onto a second row over the model at 1280 px).

## D55 — Installers and auto-update (M2 redesign, step 5)

- **Built by GitHub Actions on a version tag** (`release.yml`), with `tauri-action`:
  Windows NSIS (per-user, no administrator prompt), macOS `.dmg` for Apple silicon and
  Intel (Intel cross-compiled on the Apple silicon runner), Linux AppImage and `.deb`
  on Ubuntu 22.04 (the oldest glibc GitHub still offers, so the AppImage runs on more
  distributions). All with `--features step`: users expect STEP, and OpenCASCADE is
  built from source once per platform and then cached.
- **Draft first.** The workflow only ever makes a draft release. Users see a version
  when it is published by hand, after its installers have been tried.
- **One version number**, `app/package.json`; `tauri.conf.json` reads it
  (`"version": "../package.json"`). The workflow refuses a tag that doesn't match, or a
  version with no section in `RELEASE_NOTES.md`. Those notes are written for users and
  shown on the release page and in the update dialog; `CHANGELOG.md` stays the
  developer record.
- **Updater:** `tauri-plugin-updater` reads
  `releases/latest/download/latest.json`, so only the latest published release is
  offered. Updates are verified against the public key in `tauri.conf.json`; the
  private key lives in the `TAURI_SIGNING_PRIVATE_KEY` secret and with the owner
  (losing it strands installed copies). Update bundles are only made in release
  builds (`tauri.release.conf.json`), so local `tauri build` needs no key.
- **Nothing installs by itself.** On start (after 4 s, if not turned off) the app
  checks quietly; a failure or "no update" shows nothing. A found update puts
  **Update available: X** in the app bar; the dialog shows the notes and asks
  **Install and restart** or **Later**, and unsaved changes are offered for saving
  first. File ▸ Check for updates… always says what it found, errors included, in
  words a user can act on. Windows installs passively (a progress window, no
  questions), then the app restarts.
- **Not code-signed yet** (owner's choice, 2026-12-01): no Apple Developer ID or
  Windows certificate. macOS builds are ad-hoc signed (`signingIdentity: "-"`) so Apple
  silicon will run them after **Open Anyway**; `INSTALL.md` walks users past
  SmartScreen and Gatekeeper. Adding certificates later changes only the workflow
  environment and the release config.
- **Bundle identifier** `com.chantzmakes.stonepath`, like StoneSender's
  `com.chantzmakes.stonesender`. The old `com.stonepath.app` ended in `.app`, which
  macOS confuses with the application bundle extension. Nothing was released under
  it, so no data moves.
- The AppImage is the Linux build that updates itself. With the `.deb` the app still
  says when a new version exists; if installing it from the app fails, the error and
  `INSTALL.md` point to the releases page for the new `.deb`.
- **0.1.0 is Windows only** (owner, 2026-12-13): the macOS and Linux jobs stay in
  `release.yml`, commented out, until their OpenCASCADE builds have been tried.
  `INSTALL.md` keeps their steps, marked "coming".
- **The update key has no password** (owner, 2026-12-14). The first key had one, and
  the release build kept getting a different password from the GitHub secret than the
  one that worked in the terminal, though both looked the same. A passwordless key
  removes that step; the key lives only in the `TAURI_SIGNING_PRIVATE_KEY` secret and
  the owner's backup. The release first checks that the key can sign, in about a
  minute, so a bad secret no longer costs a full build.
