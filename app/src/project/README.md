# Project layer (`src/project/`)

The open project, its history and its generated output, plus the feature tree and
inspector that edit it. M2 redesign step 2; decisions D49–D53.

## Data flow

```
 tree / inspector / app bar / legacy panels
        │ actions.ts (questions, toasts)
        ▼
 store.exec(label, command)  ──►  undo / redo stacks (snapshots)
        │ commands.ts: pure Project → Project
        ▼
 project ──► status.ts: fingerprint each op ──► NeedsRegen / UpToDate / …
        │
        ▼ generate.ts (button, Ctrl+G, or Auto-generate)
 backend job (Rust worker thread, src-tauri/src/jobs.rs)
        │ poll progress · cancel between ops · binary paths (paths.ts)
        ▼
 store.output: G-code, issues, estimate, toolpaths ──► viewport, Messages, G-code dock
```

## Files

| File | What it holds |
|---|---|
| `store.ts` | `useProject` (Zustand): project, path, dirty mark, selection, picks, undo/redo, the running job and the last output. Selectors `statuses`, `freshOutput`, `postBlocked`. |
| `commands.ts` | Pure edits (`addOp`, `editOp`, `moveOps`, `duplicateOps`, `editTool`, `createSetup`, …). Each returns a new project and throws on a bad request. |
| `status.ts` | Operation status, derived: an op's fingerprint (it, its tool, the profiles it reads, its setup's stock/WCS/post) against the one it was generated with. Editing a stepdown marks one op; editing a tool marks the ops using it; undo brings the old status back. |
| `actions.ts` | What the user can do (new operation, delete with a question, duplicate, suppress, rename, drag, generate, post), with toasts. |
| `generate.ts` | Starts a job, polls it every 60 ms for progress, cancels, decodes the result; Auto-generate (off by default) regenerates 600 ms after the last edit. |
| `paths.ts` | Decodes the binary toolpath buffer (format v2: runs, moves, G-code line → move map, f32 vertices) into typed arrays the viewport (`src/viewport/`) draws. |
| `files.ts` | New / Open / Open recent / Save / Save as, the unsaved-changes question, recent files. |
| `opkinds.ts`, `specs.ts` | Field specs and builders for every operation type, setups and tools; `opFormValues` and `setupFromForm` turn a filled form into model values. |
| `FeatureTree.tsx` | The ARIA tree: Project → Models / Tools / Setups → numbered operations. Keyboard, context menus, rename, drag to reorder or move between setups, Shift/Ctrl multi-select. |
| `Inspector.tsx` | Properties of the selection: setup (WCS picker, stock, post), tool (shape, feeds), operation (tabs Tool · Geometry · Heights · Passes · Linking, heights diagram), and the forms for a new setup, tool or operation. |
| `placement.ts` | How a setup holds a 3D model: `place` (orientation → 4×4 transform and placed box), `stockFor` / `stockModeError` (relative or fixed stock), `makePlacement`. |
| `ModelPanels.tsx` | The model inspector, the Models list with Import, and a setup's Model section (model, which way up, Pick top face, stock); `pickWcsPoint`. |
| `modelgeom.ts` | Step 4 (D54): operations on 3D model geometry. Geometry slots per operation type, chips ("Face 14 · Z −6.000 mm"), picking into a slot (a plain click toggles, Shift adds, Ctrl removes), Find features suggestions, and Replace model… (`applyReplacement`: place again, find every selection again, one command). |
| `ModelGeometry.tsx` | The Geometry tab's model section: a slot per kind with its chips. Select in view limits the view's picking to that kind and shows the hint until Done or Esc; Take silhouette and Take section for selections taken whole. |
| `FindFeatures.tsx` | Model ▸ Find features…: the stepped pocket (each floor), holes by diameter and the outline. Create operation opens the new-operation form with the selection filled in and nothing invented. |
| `bridge.ts` | Hooks into the not-yet-ported `legacy.ts` (DXF import, tool library, simulation, framing a move; `pickProfile` for clicks on drawing outlines), filled in when it starts. |

## Rules

- Change the project only through `store.exec` with a command; never mutate it.
- A new operation is added only when its form is complete: depths, stepovers and the like
  have no defaults to invent, and a blank number would not load.
- Nothing regenerates by itself unless Auto-generate is on.
- A selection on a model that Replace model… can't find makes its operation Error at once
  (`status.ts` `opProblem`), with what to do; it is never dropped silently.
- Tests: `modelgeom.test.ts` (chips, slot toggling, suggestions, heights from the
  selection, Error for a missing selection, the commands), `store.test.ts` (undo of 20 edits, what marks what), `m1_rebuild.test.ts` (the M1
  fixture rebuilt through the forms equals the fixture), `paths.test.ts`.
