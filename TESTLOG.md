# Test log

External and physical checks (plan §9). Newest first.

| Date | Milestone | File | Check | Result |
|---|---|---|---|---|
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
