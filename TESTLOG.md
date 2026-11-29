# Test log

External and physical checks (plan §9). Newest first.

| Date | Milestone | File | Check | Result |
|---|---|---|---|---|
| 2026-11-29 | M6 | `stonepath-core/tests/engagement_m6.rs` | Engagement on the real moves of `m6_adaptive` (exact swept polygons, 1 mm windows, both levels): max load ≤ 1.1 × optimal load (1.32 mm) outside the helix entries, nothing near full width; most samples above half the load (no air cutting). Height map: floor at −6 wherever the tool reaches, island top and the 0.2 wall stock untouched, nothing cut beyond reach | Pass |
| 2026-11-29 | M6 | app (browser dev mode) | Open `m6_adaptive`: op listed as 2D Adaptive and editable (all fields shown from the file); load 7 on a Ø6 tool refused; generate → 6824 lines, ≈ 25:49 cutting, the preview shows a helix spiral, then fronts sweeping the pocket around the island, then the wall pass; "Add 2D Adaptive…" opens an empty form (no load, helix or depth) | Pass |
| — | M6 | `stonepath-core/tests/golden/m6_adaptive.nc` | Open in CAMotics / NC Viewer | **Pending — manual** |
| — | M6 | m6_adaptive | Air cut, then a cut in soft material (listen for even load) | Pending |
| 2026-11-29 | M5 | `stonepath-core/tests/golden/m5_*.nc` | Golden match + height-map sim (`sim_checks_m5.rs`): bore Ø12 flat to −5; slot 6 wide along its center line to −3; trace 3 wide to −1; engrave V-groove 1 mm wide, 0.4 deep, 45° walls; chamfer 1 × 45° on the outline and the bore edge; rest pocket at depth everywhere the 3 mm tool reaches (r 1.5 corners), and the rest pass alone cuts only the four corners | Pass |
| 2026-11-29 | M5 | app (browser dev mode) | Open `m5_chamfer`: Bore + Chamfer editable with no reset warning, chamfer form offers only cone tools, generate → 64 lines (= golden), sim end shows chamfered bore and outline; Add setup → Setup 2 with a new Trace op generates alone (24 lines), switching back shows Setup 1's ops; V-bit tool form shows angle + tip; `m5_rest` reopens with rest machining ticked, generate → 90 lines (= golden) | Pass |
| — | M5 | `stonepath-core/tests/golden/m5_*.nc` | Open in CAMotics / NC Viewer | **Pending — manual** |
| — | M5 | m5_part | Air cut | Pending |
| 2026-11-29 | M4 | app (browser dev mode) | Open M3 fixture, generate → "Cutting time ≈ 29:51 + rapids"; enter machine limits → "Cycle time ≈ 31:18, 2 tool changes"; Simulate → jump to end shows faced top, pocket + island, 4 holes, outline kerf; playback at 200× advances through ops; project edit closes the simulation; tool → library (MDF) → add back to project as T3 | Pass |
| 2026-11-29 | M4 | `estimate` unit tests | Hand-computed times: feed-only, rapid split + axis limits, trapezoid/triangle, 90° junction (GRBL formula), reversal, arcs, dwell + tool change | Pass |
| — | M4 | m3_part, m1_plate | Cycle time vs CAMotics estimate within 10% (enter the same rapid rates / accelerations in StonePath's Machine section as in CAMotics) | **Pending — manual (CAMotics not installed here)** |
| 2026-11-29 | M3 | `stonepath-core/tests/golden/m3_part.nc` | Golden match + height-map sim: pocket floor at −4 and island intact, 4 Ø5 holes through, outline kerf to −10 except four 4 mm tabs at −8, nothing cut outside the frame | Pass |
| 2026-11-29 | M3 | app (browser dev mode) | Open M3 fixture, edit Pocket (entry select hides ramp fields), apply unchanged → 440 lines = golden; new Drill/Face forms; tool form shows point angle for drills | Pass |
| 2026-11-29 | M3 | `stonepath-core/tests/golden/m1_plate.nc` | Re-blessed: corners now G2 arcs, final retract straight to clearance; reviewed by hand | Pass |
| — | M3 | `stonepath-core/tests/golden/m3_part.nc` | Open in CAMotics / NC Viewer | **Pending — manual** |
| — | M3 | m3_part | Air cut | Pending |
| 2026-11-28 | M2 | app (browser dev mode) | Full M1 flow in the UI: import `m1_plate.dxf`, setup, tool, two contours (hole picked by clicking in the view), generate, export → exported `.nc` identical to golden; saved project identical to the M1 fixture; reopened project regenerates golden; stickout 3 mm → errors listed, export disabled | Pass |
| 2026-11-28 | M2 | app (desktop, debug build) | Window opens; UI boots from embedded assets; real IPC `generate`/`outlines` match golden; window title tracks project | Pass |
| — | M2 | app (desktop) | Native file dialogs: Import DXF, Open, Save, Save as, Export | **Pending — manual** |
| 2026-11-28 | M1 | `stonepath-core/tests/golden/m1_plate.nc` | Independent G-code parse: outline ≥ 3 mm (tool r) from part edge, hole path r ≤ 2, Z levels −2/−4/−6, no low rapids, arc radii consistent | Pass |
| 2026-11-28 | M1 | `stonepath-core/tests/golden/m1_plate.nc` | Open in CAMotics / NC Viewer | **Pending — manual** |
| — | M1 | m1_plate | Air cut | Pending |
