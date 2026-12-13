# StonePath — Milestone 2 Code Plan
### 3D model import, feature-tree UI, StoneSender theme

> This replaces **M2 — Viewer app** in `STONEPATH_PLAN.md`. M0 and M1 (core library, DXF import, 2D Contour, GRBL post, CLI) must be done first.
> Claude Code: carry out **one step at a time, in order**. Each step ends with its acceptance checks passing, `cargo test` and the frontend tests green, and a commit. Don't start the next step until the current one is done.

---

## 0. Inputs and decisions

**Design system.** The StoneSender design system (`StoneSender.zip`) goes in the repo at `app/src/theme/stonesender/`, unchanged:
`tokens.json`, `tokens.css`, `components/bundle.css`, `components/*/README.md`, `assets/Logos/*.svg`, `README.md`.
These files are the source of truth for colours, type, spacing and component rules. Read `README.md` and each component README before building UI. Don't copy hex values into components; use the CSS variables (`--surface`, `--brand`, `--space-4`…).

| Decision | Default | Change if… |
|---|---|---|
| Frontend | React + TypeScript + Vite in Tauri | the app shell from M1 already uses another framework (then keep that one) |
| 3D view | three.js via `@react-three/fiber` + `@react-three/drei` | — |
| State | Zustand store with an undo/redo command stack | — |
| Mesh import | STL (binary and ASCII), OBJ, 3MF, all in Rust | — |
| STEP import | Rust `opencascade-rs` (OCCT) behind a cargo feature `step` | OCCT won't build on Windows CI; then fall back to `opencascade.js` (WASM) in the frontend |
| Branding | Wordmark **Stone** (`mark-ink`) + **Path** (`brand-text`), next to the StoneSender mark for now | the owner supplies a StonePath mark |
| Window | Minimum 1280×800, Dark theme by default | — |

**Scope change from the main plan.** STEP import moves from "out of scope" to in scope, but **only to get 2D/2.5D geometry from 3D models**: flat faces, wall loops, holes and outlines. 3D surfacing toolpaths are still out of scope.

---

## 1. Target layout

The layout follows StoneSender's three-column window, adapted for CAM in the way Fusion's Manufacture workspace is laid out:

```
┌──────────────────────────────────────────────────────────────────────────┐
│ AppBar: [mark] StonePath │ project name │ Model · Setup · Simulate │ … │ Post │
├───────────────┬───────────────────────────────────────┬──────────────────┤
│ FEATURE TREE  │                                       │ INSPECTOR        │
│ (~320px)      │          3D VIEWPORT                  │ (~340px)         │
│               │       (surface-sunken)                │ properties of    │
│ ▾ Project     │   view cube · axis triad · WCS        │ the selected     │
│   ▾ Models    │   stock box · model · toolpaths       │ tree node        │
│   ▸ Tools     │                                       │ (tabs: Tool ·    │
│   ▾ Setup 1   │                                       │ Geometry ·       │
│     ✓ Face    │                                       │ Heights ·        │
│     ⟳ Pocket  │                                       │ Passes ·         │
│     ⚠ Contour │                                       │ Linking)         │
├───────────────┴───────────────────────────────────────┴──────────────────┤
│ Bottom dock (collapsible): Messages │ G-code (GcodeView)                    │
└──────────────────────────────────────────────────────────────────────────┘
```

- Gaps are `space-6`; panel padding is `space-4`; panels use `radius-lg`; there are no shadows, and panels are separated by `line` hairlines.
- **Model · Setup · Simulate** is an `ss-seg` segmented control that switches the workspace mode (which toolbar shows and what the viewport draws), as Fusion's workspace switcher does.
- **Post** is the panel's primary button (`ss-btn-primary`). It is the one orange action in the app bar.
- There is no machine Stop button. StonePath doesn't drive the machine; StoneSender does.

---

## Step 1 — Theme and app shell

**Goal:** StonePath looks like part of the StoneSender family, and the empty layout from section 1 works.

**Tasks**
1. Copy the design system into `app/src/theme/stonesender/` and import `tokens.css`, then `bundle.css`, at the app root. Theme switching uses `data-theme="dark|light"` on `<html>`, with Dark as the default; the choice is saved in app settings.
2. Bundle Space Grotesk, Inter and JetBrains Mono locally with `@fontsource/*`. Don't load fonts from Google over the network.
3. Port the components in `bundle.css` to thin React wrappers that keep the `ss-` classes: `Button` (default, primary, disabled), `StatusBadge`, `Seg` (segmented control), `Panel`, `AppBar`, `GcodeView`, `Label`. `GcodeView` must be virtualised (for example with `@tanstack/react-virtual`), because files can run past 100k lines.
4. Add new components that follow the same rules, in `app/src/theme/stonepath.css`, using tokens only:
   - `ss-tree` / `ss-tree-row`: rows `control-h` tall; the selected row has a `brand-soft` background and a 3px `brand` bar on the left, the same as the active G-code line.
   - `ss-input` and `ss-field`: `surface-sunken` fill, `line-strong` border, `radius-sm`; the value is in `mono` with tabular numerals and the unit is in `ink-muted`.
   - `ss-tabs` for the inspector, `ss-menu` for context menus, `ss-toolbar` for viewport tools, and `ss-dock` for the bottom dock with tabs and a resize handle.
5. Build the layout: the app bar with the lockup, project name, mode switcher, spacer, theme toggle and Post button; the left, centre and right panels; and the collapsible bottom dock. The left and right panels can be resized, with sensible minimums, and their sizes are saved.
6. Follow the design system's voice rules: verbs first, sentence case ("Import model…", "Generate", "Post"), units always shown, and error messages that say what to do.

**Acceptance**
- The app opens at 1280×800 with no horizontal scrollbars, in both Dark and Light.
- A component gallery page (dev-only route `/gallery`) shows every component in both themes.
- Every interactive element is a real `<button>` or `<input>` with a visible 2px `focus-ring`, and the whole shell can be used from the keyboard.
- A grep finds no hard-coded hex colours outside `theme/stonesender/`.

---

## Step 2 — Feature tree, inspector and project state

**Goal:** a Fusion-style browser tree is the main way to build a CAM project, working with the DXF flow from M1 before 3D import exists.

**Tree structure**
```
Project "bracket"
├─ Models                 (imported DXF/3D files; eye icon toggles visibility)
│   └─ bracket.dxf
├─ Tools                  (the project's tool library)
│   ├─ T1  6 mm flat
│   └─ T2  90° chamfer
└─ Setups
    ├─ Setup 1            (WCS, stock, post, model orientation)
    │   ├─ 1  Face
    │   ├─ 2  2D Pocket
    │   └─ 3  2D Contour
    └─ Setup 2
```

**Tasks**
1. **Store (Zustand).** The project data model from the main plan (section 3) is the single source of truth, mirrored from Rust through Tauri commands. Every change goes through a `Command` (`apply` and `revert`) on an undo stack, so Ctrl+Z and Ctrl+Y work for adding, deleting, renaming, reordering and editing parameters.
2. **Operation status.** Each operation has a status, shown in its tree row as an icon **and** a word in the tooltip and inspector, because colour alone never carries meaning:
   - `UpToDate` (`run`), `NeedsRegen` (`hold`), `Generating` (spinner), `Warning` (`hold`), `Error` (`alarm`), `Suppressed` (`ink-muted`, strikethrough).
   - Changing an operation's parameters, its tool, its setup or its source geometry sets it to `NeedsRegen`. Nothing regenerates on its own unless "Auto-generate" is turned on in settings.
3. **Tree behaviour:**
   - Single-click selects the node, highlights its toolpath in the viewport and shows it in the inspector. Double-click renames.
   - The right-click menu has: New operation ▸ (each 2D op), Generate, Duplicate, Suppress/Unsuppress, Delete, Post this setup.
   - Operations can be dragged to reorder within a setup or moved to another setup. The order is the machining order.
   - Selecting more than one operation (Shift or Ctrl) lets you generate, suppress or delete them together.
   - The tree follows the ARIA `tree` pattern: arrow keys move and expand, Enter edits, Delete removes (with a confirmation that names the item).
4. **Inspector.** It shows the selected node's properties:
   - **Setup:** WCS origin (a picker with a small diagram of the stock corners), stock (relative to the model or fixed size), post and its options, and model orientation (see step 3).
   - **Tool:** type, dimensions, and feeds and speeds. Placeholder feeds are labelled "Placeholder — set for your material".
   - **Operation:** Fusion-style tabs **Tool · Geometry · Heights · Passes · Linking**. Each field is `ss-field` with units and validation errors shown inline. The Heights tab includes a small side-view diagram of the five heights that updates as values change.
5. **Generation runs off the UI thread.** The Tauri command `generate(op_ids)` runs in a Rust worker, sends progress events and can be cancelled. Results come back as typed arrays (a `Float32Array` of positions plus a move-kind array), not JSON.
6. **Bottom dock.** The Messages tab lists validator warnings and errors; clicking one selects the operation and frames the move in the viewport. The G-code tab shows the posted output in `GcodeView`, and selecting a line highlights that move in the viewport.
7. **Project files.** New, Open, Save and Save as for `*.stonepath.json`, with an unsaved-changes prompt, recent files, and an asterisk on the project name when there are unsaved changes.

**Acceptance**
- The M1 fixture (a rectangle with a hole) can be rebuilt entirely through the tree and inspector, and it posts byte-identical G-code to the M1 golden file.
- Undo and redo of 20 mixed edits returns exactly to the original project, checked with a store test that compares the serialized JSON.
- Editing a stepdown marks only the affected operation `NeedsRegen`; editing a tool marks every operation that uses it.
- Generating 5 operations doesn't freeze the UI (a frame-time check in a Playwright test), and cancelling works.

---

## Step 3 — 3D model import and viewport

**Goal:** import STL, OBJ, 3MF and STEP, place the model in a setup, and pick faces and edges in a CAD-like viewport.

**Rust: new crate `stonepath-model/`** (kept out of `stonepath-core` so the core stays light; STEP sits behind the `step` feature)
1. **Mesh import:** STL via `stl_io`, OBJ via `tobj`, and 3MF by reading its XML from the zip. Merge duplicate vertices and build an indexed mesh with face adjacency. Units: read 3MF's units; for STL and OBJ, ask the user on import (mm or inch, defaulting to mm, and remembering the last choice).
2. **STEP import:** read with OCCT, keep the B-rep, and triangulate it for display with a set deflection (0.01 mm linear, 0.5° angular). Keep a map from triangles to B-rep faces and from display lines to B-rep edges, so picking returns real faces and edges.
3. **Model handle:** `ModelId` plus a content hash. The display mesh is sent to the frontend as binary buffers: positions, normals, indices, and a face-id per triangle.
4. Add the Tauri command `import_model(path) -> ModelInfo { id, bbox, units, kind: Mesh|Brep, face_count }`, with progress events for large files and a clear error for unsupported files ("This STEP file has no solid bodies. Export it as a solid and try again.").

**Setup placement** (added to the Setup inspector)
- **Model orientation:** choose which model axis is up (+Z by default), or "Pick top face", which makes the selected face's normal the +Z axis, as Fusion's setup orientation does.
- **Stock:** either "Relative box" (the model's bounding box plus offsets on each side, with top and bottom separate) or "Fixed size" (with the model's position inside it).
- **WCS origin:** stock or model corners, the top centre, or a picked point or vertex.
- The setup stores a 4×4 model-to-WCS transform; every derived geometry and toolpath works in WCS coordinates.

**Viewport**
1. Navigation: orbit (middle mouse or Shift+right), pan, zoom to cursor, fit to view (F), standard views (Top, Front, Right, Iso) from a view cube in the top right, perspective or orthographic toggle.
2. Drawing (all colours from tokens, read at runtime from computed CSS variables so theme switches take effect):
   - The model is shaded neutral grey with `line` edges. Hovered faces are tinted `brand-soft`; selected faces are `brand`.
   - The stock is a translucent box with `line-strong` edges.
   - The WCS and axis triad use `axis-x`, `axis-y` and `axis-z`.
   - Toolpaths: feed moves in `ink-muted`, rapids as dashed `line-strong`, and the selected operation's path in `brand`. Leads and ramps can be toggled on and off.
3. Picking: a GPU id buffer, or a raycast with a BVH from `three-mesh-bvh`, returns the face-id or edge-id under the cursor. Selection filters in the viewport toolbar are Faces, Edges, Loops (a chain of edges) and Points/holes. Click to select, Shift+click to add, Ctrl+click to remove, Esc to clear.
4. Performance target: a 1-million-triangle STL orbits at 60 fps on integrated graphics. Use one merged `BufferGeometry` per model and a `LineSegments2` batch per toolpath.

**Acceptance**
- Fixtures are generated in test code rather than downloaded: a block with a stepped pocket, two through holes and a chamfered edge, written as STL, 3MF and STEP (STEP via OCCT's API in a test helper).
- All three import with the correct bounding box (±0.001 mm) and the correct units.
- Clicking the pocket floor of the STEP fixture selects exactly one B-rep face; the same click on the STL selects the matching group of coplanar triangles (see step 4).
- Flipping the orientation with "Pick top face" updates the stock, WCS and viewport, and undoes cleanly.

---

## Step 4 — Getting 2.5D machining geometry from 3D models

**Goal:** operations take their geometry from selections on 3D models, the way Fusion's 2D operations do, and stay linked to the model.

**Rust: `stonepath-model/derive/`**
1. **Face analysis** (for both B-rep and mesh):
   - **B-rep:** classify faces by surface type. A plane with normal ±Z is a *horizontal face*; a plane parallel to Z is a *vertical wall*; a cylinder whose axis is parallel to Z is a *vertical cylinder*, which could be a hole or a boss.
   - **Mesh:** grow regions of coplanar triangles (normal within 0.5°, distance within 0.005 mm). Treat a region with normal +Z as a horizontal face. Fit cylinders to vertical regions so holes can be found in STLs, as well as possible; mark these as "approximate" in the UI.
2. **Turning selections into profiles** (`Profile` gets a `source` field: `Dxf | ModelFace | ModelEdgeChain | Silhouette | Section`, plus `z`):
   - **Face → pocket:** the outer loop is the boundary; inner loops are islands. The floor Z is the face's height.
   - **Face → contour:** the outer loop at the face's height.
   - **Edge chain → contour or trace:** open or closed chains projected to XY at a Z level.
   - **Silhouette:** the model's outline seen from above (the union of all upward-facing triangles projected to XY, using Clipper2), for outside-profile cutouts.
   - **Section at Z:** a slice of the model at a given height.
   - **Holes:** vertical cylinders → hole list (centre, diameter, top Z, bottom Z, through or blind), used by Drill and Bore with a diameter filter.
3. **Heights from the model:** `HeightRef.from` gains `ModelTop`, `ModelBottom`, `SelectedFace(face_ref)` and `HoleTop`/`HoleBottom`. A pocket's bottom defaults to its selected face.
4. **Stable references:** an operation stores `GeometryRef { model_id, model_hash, kind, face_ids | edge_ids, fallback_signature }`. The fallback signature is a face's normal, its area and the centroid of its loop, so a reference can be found again when a STEP file is re-exported with different face ids.
5. **Re-import:** "Replace model…" re-imports the file, re-resolves every reference and sets the affected operations to `NeedsRegen`. A reference that can't be found sets its operation to `Error` with the message "Pocket floor no longer found in bracket.step. Reselect the face."

**UI**
1. **Geometry tab** in the operation inspector:
   - Selection slots that depend on the operation: Pocket has "Pocket selections" (faces or loops); Contour has "Contour selection" (edge chains or faces) and side; Drill has "Holes", with "Select same diameter".
   - Each slot shows a chip per selection ("Face 14 · Z −6.000 mm"). Clicking a chip highlights that selection; the × on a chip removes it.
   - While a slot is active, the viewport limits picking to valid types and shows a hint in a `label` ("Select faces or closed loops. Esc to finish.").
2. **Auto-suggest:** right-clicking a model → "Find features" lists the pockets (horizontal faces enclosed by walls), holes grouped by diameter, and the outside silhouette, each with a "Create operation" action. This only suggests; nothing is created without a click.
3. **Toolpath display per operation:** each operation can be shown or hidden with an eye icon in the tree. Selecting operations shows only their paths (Fusion's default); a toolbar toggle shows all of them.
4. **Simulate mode** (the starting point; the full simulator is M4): the M1 height-map removal, rendered as a surface in the viewport, with a slider for playback position and a stock-versus-model comparison (material left over in `hold` colour, gouges in `alarm` colour, with a legend that names both).

**Acceptance**
- On the STEP fixture: "Find features" finds the stepped pocket (2 floors), both holes (with the right diameter and through or blind), and the outline.
- A 2D Pocket on the lower floor plus a Drill on both holes plus a 2D Contour on the silhouette generates, posts, and matches a golden `.nc` file.
- The same project built on the STL fixture produces toolpaths within 0.01 mm of the STEP version, apart from holes marked "approximate".
- Re-importing a STEP file with a renumbered face resolves through the fallback signature; deleting the pocket from the model sets the operation to `Error` with the expected message.
- Simulate shows no gouges and only the expected leftover material on the fixture project.

## Step 5 — Installers for Windows, macOS and Linux, with auto-update

**Goal:** people who are not developers can download StonePath, install it with the
usual clicks, and get new versions without doing anything special. The repository on
GitHub (github.com/ChantzMakes/StonePath) holds the code, the installers and the
update feed.

**Decisions (2026-12-01, owner):** installers unsigned for now, with step-by-step help
past the operating-system warnings; STEP import included on every platform; the
updater signed with Tauri's own key.

**Build and release** (`.github/workflows/release.yml`)
1. A tag `vX.Y.Z` builds, on GitHub Actions: Windows NSIS installer (per user, no admin
   prompt); macOS `.dmg` for Apple silicon and Intel; Linux AppImage and `.deb`.
   All with `--features step`.
2. The release is a **draft** with every installer, the signed update bundles and
   `latest.json`. It reaches users only when published by hand.
3. The version lives in `app/package.json` only; the workflow refuses a tag that
   doesn't match it, or a version missing from `RELEASE_NOTES.md`.

**In the app**
1. Check for a newer version quietly a few seconds after start (can be turned off).
   Offline or failing, it says nothing.
2. A found update shows **Update available: X** in the app bar (a `run` dot and words).
   Its dialog shows the running version, what's new, **Install and restart** and
   **Later**. Unsaved changes are offered for saving before the restart.
3. Download progress in the app bar; then the app restarts into the new version.
4. **File ▸ Check for updates…** says what it found: the update, "up to date", or what
   went wrong in plain words.
5. Only updates signed with the release key install.

**Docs for users:** `INSTALL.md` (which file to download, what to click past SmartScreen
and Gatekeeper, AppImage permissions), `RELEASE_NOTES.md` (per version, plain words),
a Download section at the top of `README.md`. For the maintainer: `RELEASING.md`.

**Acceptance**
- Vitest: the check, the install with progress and restart, quiet and manual failures,
  and the wording.
- The Release workflow builds the Windows installer from a tag and makes a draft
  release with `latest.json` (0.1.0 is Windows only, decision D55; macOS and Linux follow
  once their builds have been tried).
- 0.1.0 installs on Windows from the downloaded `.exe` by following `INSTALL.md`, and
  opens a STEP file.
- An installed 0.1.0 offers 0.1.1 once 0.1.1 is published, installs it and restarts
  into it, keeping the user's settings and recent files.
- The repository on GitHub has the full history, the README Download section and
  `INSTALL.md`; CI passes on `main`.

---

## Cross-cutting rules for Claude Code

- `stonepath-core` stays free of UI and file system code. The new `stonepath-model` crate depends on core, never the other way round.
- All geometry crossing the Tauri bridge is binary typed arrays; JSON is only for project data and metadata.
- Theme: tokens only, no hex values or one-off colours in components. Any new component gets a section in `/gallery` and a short README next to it, in the style of the StoneSender component READMEs.
- Every status colour (`run`, `hold`, `alarm`) is paired with a word or icon and a text tooltip.
- No silent regeneration and no silent changes to geometry references. The user should always be able to see why an operation changed state.
- Testing: Rust unit and golden tests for import and derivation; Vitest for the store and commands; Playwright for the end-to-end flows in each step's acceptance list.
- At the end of each step, update the checklist in `STONEPATH_PLAN.md` and `CHANGELOG.md`.
