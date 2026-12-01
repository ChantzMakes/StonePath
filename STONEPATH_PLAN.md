# StonePath — Development Plan
### 2D / 2.5D CAM for milling (Fusion 360–style), companion to StoneSender

> Hand-off spec for Claude Code. Work **one milestone at a time**, in order. Each milestone ends with its acceptance criteria passing and `cargo test` green. Do not start the next milestone until the current one is done and committed.

---

## 0. Assumptions (confirm or edit before starting)

| Decision | Default chosen | Why |
|---|---|---|
| Core language | **Rust** (headless library crate) | Owner already uses Rust/Tauri; fast geometry; reusable from StoneSender later |
| App shell | **Tauri** + TypeScript frontend + **three.js** preview | Desktop app, same toolchain |
| Units | **mm internally**, inch only at import/export | One unit = fewer bugs |
| First controller / post | **GRBL** | Most common hobby controller; others added as posts |
| Input geometry | **DXF** first, SVG second; STL / OBJ / 3MF / STEP in the M2 redesign, for 2D/2.5D geometry only (see `docs/STONEPATH_M2_PLAN.md`) | 2D drawings + typed-in depths, or faces and edges picked on a 3D model |
| Integration | **StoneSender** — a GRBL post with StoneSender's job header, and machine limits read from its profiles (M7) | Owner's existing sender program |

If any of these is wrong, change it here first; the rest of the plan follows from this table.

## 1. Goals and non-goals

**Goals**
- Fusion-style workflow: *Setup → Tool → Operations → Simulate → Post*.
- 2D/2.5D operations: Face, 2D Contour, 2D Pocket, Drill, Bore/Circular, Slot, Trace, Engrave, 2D Chamfer, later 2D Adaptive.
- Safe, predictable G-code with a visual preview before anything is sent to a machine.

**Non-goals (for now)**
- 3D surfacing, 4/5-axis, lathe/turning, associativity with a parametric CAD model. (STEP import and face picking for 2D/2.5D geometry moved into scope with the M2 redesign.)

## 2. Architecture

```
stonepath/                (Cargo workspace)
├── stonepath-core/       Pure library. No UI, no I/O beyond parsing bytes.
│   ├── geom/             Polylines, arcs, Clipper2 wrapper, arc fitting, tolerances
│   ├── import/           DXF → Profile set (SVG later)
│   ├── model/            Project, Setup, Stock, Tool, Operation (serde)
│   ├── ops/              One module per operation; each → Toolpath
│   ├── link/             Leads, ramps, retract/stay-down, region ordering
│   ├── toolpath/         Toolpath IR (moves tagged by kind)
│   ├── post/             Post-processor trait + GRBL impl
│   └── sim/              Simple 2.5D height-map stock removal (for preview + checks)
├── stonepath-cli/        `stonepath generate project.stonepath.json -o out.nc` — used by tests and scripts
└── app/                  Tauri app (TS frontend, three.js viewer) calling stonepath-core
```

**Pipeline (each stage is a pure function, testable in isolation):**

```
Import → Geometry selection → Offset curves → Passes (Z levels, stepover)
       → Linking (leads, ramps, transitions) → Toolpath IR → Post → G-code
```

Rule: **operations never emit G-code text.** They emit Toolpath IR. Only `post/` knows G-code syntax.

## 3. Data model (serde JSON; project file = `*.stonepath.json`)

```rust
struct Project { units: Units, setups: Vec<Setup>, tools: Vec<Tool>, geometry: Vec<Profile> }

struct Setup {
    name: String,
    wcs_origin: WcsOrigin,         // e.g. StockTopFrontLeft, StockTopCenter, ModelOrigin
    stock: Stock,                  // box: x/y/z size + offsets from model
    post: PostConfig,              // which post + options
    operations: Vec<Operation>,
}

struct Tool {
    id: u32, number: u32, name: String,
    kind: ToolKind,                // FlatEndmill, BallEndmill, Chamfer{angle}, Drill{point_angle}, VBit{angle, tip_dia}
    diameter: f64, flute_length: f64, stickout: f64,
    feeds: Feeds,                  // rpm, cut feed, plunge feed, ramp feed
}

struct Heights {                   // Fusion's five heights — all ops share this
    clearance: HeightRef,          // safe rapid height
    retract: HeightRef,            // between passes
    feed: HeightRef,               // switch from rapid to feed
    top: HeightRef,
    bottom: HeightRef,
}                                  // HeightRef = { from: StockTop|StockBottom|ModelTop|Selection, offset: f64 }

struct Passes {
    max_stepdown: f64, stepover: f64,
    stock_to_leave_wall: f64, stock_to_leave_floor: f64,
    finishing_passes: u32, finishing_stepover: f64,
    direction: CutDirection,       // Climb | Conventional
}

struct Linking {
    lead_in: Lead, lead_out: Lead, // Arc{radius, sweep} | Line{len} | None
    ramp: Ramp,                    // Helix{dia, angle} | Zigzag{angle, len} | Plunge
    stay_down_distance: f64,       // stay at depth if next region within this
}

enum Operation {
    Face(FaceOp), Contour2D(ContourOp), Pocket2D(PocketOp), Drill(DrillOp),
    Bore(BoreOp), Slot(SlotOp), Trace(TraceOp), Engrave(EngraveOp),
    Chamfer2D(ChamferOp), Adaptive2D(AdaptiveOp),
}
// Every op struct has: name, tool_id, enabled, heights, passes, linking, geometry_refs + op-specific fields.
```

**Toolpath IR**
```rust
enum MoveKind { Rapid, Feed, Plunge, Ramp, LeadIn, LeadOut, Retract }
enum Seg { Line{to: P3}, Arc{to: P3, center: P2, cw: bool} }   // XY arcs, optional helical Z
struct Move { kind: MoveKind, seg: Seg, feed: Option<f64> }
struct Toolpath { tool_id: u32, rpm: f64, moves: Vec<Move>, op_name: String }
```

## 4. Geometry rules

- Use **Clipper2** for all offsetting and booleans (verify the Rust binding in M0; fall back to FFI to the C++ lib if needed). Clipper works in integers — scale mm by `1e4` (0.1 µm) and keep scale in one place.
- Import arcs/circles/splines → flatten to polylines at chord tolerance `0.002 mm` (configurable).
- After offsetting, **arc-fit** back to G2/G3 within `0.005 mm` so output isn't thousands of G1 lines.
- Profiles must be closed for Pocket/Contour-inside-outside; open chains are allowed for Trace/Engrave/open Contour. Gap-close tolerance on import: `0.01 mm`.
- Orientation normalized on import: outer CCW, holes CW. Climb vs conventional derives from orientation + cut side.
- Every function in `geom/` gets unit tests with known answers (e.g. offset a 20×20 square outward by 3 → 26×26 rounded rect with r=3 corners).

## 5. Operation specs (behavior + op-specific params)

| Op | Behavior | Op-specific params |
|---|---|---|
| **Face** | Raster or spiral across stock top (+ overhang), to a given depth | pattern, overhang, angle |
| **2D Contour** | Offset by tool radius (+wall stock) on chosen side; Z levels from stepdown; finishing passes at full depth; tabs | side: Left/Right/On, tabs{count or spacing, width, height, shape}, multiple_depths |
| **2D Pocket** | Inward offsets until empty; connect rings; islands respected; helical entry; finishing wall pass | smoothing, min_ramp_dia fallback |
| **Drill** | Points from circles (filter by diameter range) | cycle: Simple / Peck{q} / ChipBreak{q}; dwell; use canned cycles vs expanded |
| **Bore / Circular** | Helical interpolation for holes larger than tool | pitch, finishing pass |
| **Slot** | Center-line path for slots = tool width | — |
| **Trace** | Follow geometry exactly at depth | — |
| **Engrave** | V-bit; depth from desired width (`depth = (w - tip)/2 / tan(angle/2)`) | width or depth |
| **2D Chamfer** | Offset by computed amount for chamfer tool so edge gets width W | chamfer_width, tip_offset |
| **2D Adaptive** | Engagement-controlled clearing (M6) | optimal_load, min_cutting_radius |

## 6. Linking rules (shared by all ops)

- Start every op: rapid to clearance → rapid XY → rapid to feed height → ramp/plunge → lead-in.
- Between regions: if distance < `stay_down_distance` and path is fully inside already-cleared area → feed at depth; else retract to retract height, rapid, re-enter.
- Region ordering: nearest-neighbor + 2-opt on entry points.
- Helix ramp falls back to zigzag, then plunge (with warning) if the region is too small.
- **Never rapid below feed height. Never rapid in XY below retract height.** Enforce in a validator pass, not just by convention.

## 7. Post-processor

```rust
trait Post { fn emit(&self, setup: &Setup, paths: &[Toolpath], tools: &[Tool]) -> Result<String, PostError>; }
```
- **GRBL post first**: G21/G90/G17, G54, M3 Sxxxx, T-less tool changes as `M0` pause + comment (GRBL has no ATC), G0/G1/G2/G3 with I/J, M5/M30. Configurable decimals, line numbers off by default, header comment with op list + tools.
- Posts are data-driven where possible (TOML config per controller) so adding LinuxCNC/FluidNC/Mach is config + small code.
- Golden-file tests: fixed project JSON → exact expected `.nc` text.

## 8. Safety & validation (non-negotiable)

A `validate()` pass runs on every toolpath before posting and **blocks output** on errors:
- Rapids below feed height / XY rapids below retract height.
- Any move below setup's bottom-of-stock (unless explicitly allowed, e.g. through-cut with spoilboard offset).
- Cutting depth per pass > tool flute length; total depth > stickout.
- Feed/RPM missing or zero; arc radius mismatch between start and end > tolerance.
- Tool engagement > 100% in a non-slotting op (flag as warning).
Warnings shown in UI; errors prevent G-code export.

## 9. Testing strategy

- **Unit**: geometry functions with known answers.
- **Golden**: `tests/fixtures/*.stonepath.json` → `tests/golden/*.nc`; diff on change (update with an explicit flag only).
- **Property tests** (proptest): offset of a random simple polygon never self-intersects; contour path is always ≥ tool radius from the part edge.
- **Sim checks**: height-map sim confirms pocket floor reached and no material removed outside the pocket boundary + tolerance.
- **External**: generated `.nc` opens cleanly in CAMotics / NC Viewer (manual check each milestone).
- **Physical**: air cut → foam/wax → real material. Document results in `TESTLOG.md`.

## 10. Milestones

### M0 — Skeleton (1–2 days) — [x] done 2026-11-28
- [x] Workspace, crates, CI (`cargo fmt`, `clippy -D warnings`, `cargo test`).
- [x] Clipper2 binding chosen (`clipper2-rust`, see docs/decisions.md D1) and wrapped behind `geom::offset` / `geom::boolean`.
- [x] Data model with serde round-trip tests.
**Accept:** empty project round-trips; offset square test passes.

### M1 — DXF → 2D Contour → GRBL (week 1) — [x] done 2026-11-28 (CAMotics check still manual — see TESTLOG.md)
- [x] DXF import (LINE, ARC, CIRCLE, LWPOLYLINE, POLYLINE; SPLINE flattened), chaining, orientation.
- [x] Heights, passes (stepdown), Contour inside/outside/on, lead arcs, plunge only.
- [x] Toolpath IR, validator, GRBL post, `stonepath-cli generate`.
**Accept:** 50×30 rectangle with 10 mm hole, 6 mm flat tool, 6 mm deep in 2 mm steps → golden `.nc` matches; opens in CAMotics with correct cut.

### M2 — Viewer app (week 2) — [x] done 2026-11-28 (native file dialogs still to be tried by hand — see TESTLOG.md)
- [x] Tauri app: import DXF, select profiles, create setup/tool/contour op via forms, three.js preview of paths (color by MoveKind), export `.nc`.
- [x] Project save/load.
**Accept:** full M1 flow done in the UI without editing JSON.

### M3 — Pocket, Drill, Face, Tabs, Ramps (weeks 3–4) — [x] done 2026-11-29 (CAMotics check still manual — see TESTLOG.md)
- [x] Pocket with islands, helical/zigzag ramps, wall finishing pass.
- [x] Drill with peck/chip-break; Face op; tabs on Contour.
- [x] Arc fitting on output; region ordering; stay-down linking.
**Accept:** fixture with pocket + island + 4 holes + outer contour with tabs passes golden + sim checks.

### M4 — Simulation & tool library (week 5) — [x] done 2026-11-29 (CAMotics cycle-time comparison still manual — see TESTLOG.md)
- [x] Height-map stock removal sim, animated in viewer; cycle-time estimate.
- [x] Tool library (JSON), feeds/speeds per tool + material presets (user-entered, no AI-guessed defaults).
**Accept:** sim shows remaining stock; cycle time within 10% of a CAMotics estimate on fixtures.

### M5 — Remaining 2D ops (weeks 6–7) — [x] done 2026-11-29 (CAMotics / air-cut checks still manual — see TESTLOG.md)
- Bore/Circular, Slot, Trace, Engrave (V-bit), 2D Chamfer.
- Rest machining for Pocket (previous-tool remaining region).
- Multiple setups, op reordering, enable/disable.
**Accept:** each op has a fixture + golden + sim check.

### M6 — 2D Adaptive (weeks 8+) — [x] done 2026-11-29 (CAMotics / air-cut checks still manual — see TESTLOG.md)
- Engagement-controlled clearing using the height-map/region model. Study FreeCAD Path's Adaptive implementation (LGPL — check license before reusing code).
**Accept:** engagement never exceeds `optimal_load` + 10% on fixtures; no full-width slotting except entry.

### M7 — StoneSender integration (scheduled once StoneSender code is available) — [x] done 2026-11-29 (real-machine run still manual — see TESTLOG.md; "Send to StoneSender" deferred, see decision D43)
- Read StoneSender's machine profile/config (work area, controller dialect, units) instead of duplicating it.
- Output whatever StoneSender consumes (G-code file / job format / direct API) — **to be defined after reviewing the StoneSender repo.**
- Optional: a "Send to StoneSender" button in StonePath.
- Outcome (decisions D40–D43): StoneSender consumes plain GRBL `.nc` files; StonePath now writes them with StoneSender's `;stonesender` header and `Tn M6` tool changes, and imports rates, accelerations, travel and spin-up time from StoneSender's saved profiles. The send button needs StoneSender to accept a file from another program first.
**Accept:** a job generated in StonePath runs in StoneSender with no manual edits.

### M2 redesign — 3D model import, feature-tree UI, StoneSender theme
Full plan: `docs/STONEPATH_M2_PLAN.md`. It replaces the M2 viewer app above; the core and the M3–M7 features carry over. One step at a time, in order.
- [x] Step 0 — Inputs and decisions (2026-11-29): design system in `app/src/theme/stonesender/`, decisions D44–D47.
- [x] Step 1 — Theme and app shell (2026-11-29): React shell in the StoneSender theme, hosting the M2–M7 panels until steps 2–3 (decision D48).
- [x] Step 2 — Feature tree, inspector and project state (2026-11-29): Zustand project store with undo, derived op status, feature tree, inspector, background generation with cancel, project files (decisions D49–D52). Playwright frame-time test passes (p95 16.7 ms while generating 5 operations).
- [x] Step 3 — 3D model import and viewport (2026-11-30): crate `stonepath-model` (STL, OBJ, 3MF; STEP through a vendored, MSVC-patched `opencascade-sys`), setup placement with Pick top face, R3F viewport with view cube and BVH picking (decision D53). Fixture block imports at size from all three formats; the STEP pocket floor is one B-rep face and the STL floor one coplanar group; a 1M-triangle mesh orbits at 59.7 fps (p95 16.8 ms). Desktop app with STEP still to be tried by hand (TESTLOG.md).
- [x] Step 4 — 2.5D machining geometry from 3D models (2026-12-01): `stonepath-model::derive` (faces, holes, silhouette, section, features), selections stored with signatures and resolved again by Replace model…, heights from the selection, model bottom or hole, Geometry tab slots and chips, Find features, per-operation eyes and All paths, Simulate ▸ Compare with model (decision D54). The 4-operation fixture job matches its golden from STEP, the STL version is within 0.0000 mm of it, and the simulation shows no gouges. Renumbered faces resolve; a deleted pocket shows Error. Desktop app still to be tried by hand (TESTLOG.md).
- [ ] Step 5 — Installers for Windows, macOS and Linux, with auto-update (in progress: release workflow, updater and docs written; first release pending)

## 11. Conventions for Claude Code

- Keep `stonepath-core` free of UI and filesystem dependencies.
- Every new feature: tests first or alongside; no milestone is done with failing or skipped tests.
- Tolerances and scale factors live in one `geom::tol` module — no magic numbers.
- Don't invent feeds/speeds defaults beyond obviously conservative placeholders, and label them as such.
- When a geometry edge case is unclear, add a fixture reproducing it and ask, rather than guessing.
- Update this file's milestone checkboxes and `CHANGELOG.md` at the end of each milestone.
