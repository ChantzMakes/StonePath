# StonePath theme

`stonesender/` is the StoneSender design system, copied unchanged (decision D44). Read its
`README.md` and component READMEs first. `stonesender/tokens.css` is generated from
`tokens.json` with `npm run tokens`; never edit it by hand.

`stonepath.css` adds the components below, following the same rules: tokens only (no colour
values), real `<button>`/`<input>` elements, a 2px `focus-ring` offset 2px, and targets at
least `control-h`. React wrappers are in `src/ui/`, and every component has a section in the
dev-only gallery (`npm run dev`, then open `/gallery`).

## Tree (`ss-tree`, `ss-tree-row`)

The project browser, following the ARIA `tree` pattern: rows are `role="treeitem"`.

- Rows are `control-h` tall and indented by `--depth` × `space-4`.
- The selected row has `aria-selected="true"`: a `brand-soft` fill and a 3px `brand` bar on the
  left, the same as the active G-code line.
- A row holds a twisty, the name and a meta (`ss-tree-meta`, mono, `ink-muted`). The name
  keeps its width; the meta takes what is left and ends in an ellipsis.
- An operation's status is an icon (`sp-status-icon`): ✓ Up to date (`run`), ↻ Needs
  regenerating and ! Warning (`hold`), × Error (`alarm`), ⊘ Suppressed (`brand`), and a
  spinner (`sp-spinner`) while generating. The word is in the icon's tooltip and read out;
  the inspector repeats it as a StatusBadge. A suppressed row (`is-suppressed`) has its
  name in `ink-muted` with a strikethrough.
- Renaming (double-click or F2) puts a `ss-input` in the row. While dragging operations, a
  2px `brand` line shows where they land (`is-drop-before` / `is-drop-after`); a setup
  they would move into gets a dashed `brand` outline (`is-drop-into`).

## Input and field (`ss-input`, `ss-field`)

- The input has a `surface-sunken` fill, a `line-strong` border and `radius-sm`.
- The value is `mono` with tabular numerals. The unit (`ss-field-unit`) is in `ink-muted` and
  always shown.
- An error sits under the input in `alarm`, prefixed "Error:", and says what to enter
  ("Enter a depth above 0 mm."). The input gets `aria-invalid` and `aria-describedby`.

## Tabs (`ss-tabs`)

The inspector's Tool · Geometry · Heights · Passes · Linking, and the dock's tabs.

- `role="tablist"`; the arrow keys, Home and End move between tabs.
- The selected tab is in `ink` with a 2px `brand` underline; the other tabs are in
  `ink-muted`.

## Menu (`ss-menu`)

Context menus: `role="menu"` on `surface-raised` with a `line-strong` border.

- Items are `control-h` tall.
- `role="separator"` rules are drawn in `line`.
- Shortcuts are shown in `ss-menu-key`.
- Floating menus (`sp-menu-float`, from `openMenu` in `src/ui/Menu.tsx`) open at the
  pointer or under a button and stay inside the window. Arrow keys move, Right/Left open
  and close a submenu (▸), Escape closes. Checkable items are `menuitemcheckbox` with a
  ✓ in `brand-text`. A disabled item keeps its label and says why in its tooltip.

## Dialog (`ss-dialog`)

A modal `<dialog>` (`src/ui/Dialog.tsx`) on `surface-raised`: title in the display face,
body in `ink-muted`, actions on the right. Focus moves into it and back when it closes;
Escape cancels. A destructive action is `ss-btn-stop` and names the item ('Delete
operation "Pocket"?'); unsaved changes ask Save / Don't save / Cancel.

## Inspector (`sp-insp`)

The right panel: a head (kind label, title, status) and groups split by `line` rules.
Forms use `SpecForm` (`src/ui/SpecForm.tsx`) with the `ss-field` layout above.

- WCS picker (`sp-wcs`): a radio group beside a stock drawing; the dot marks G54 zero.
- Heights diagram (`sp-heights`): a side view of the five heights against the stock,
  labelled in work Z; lines use `ink-muted`, the stock `surface-sunken` and `line-strong`.
- Placeholder feeds carry the hint "Placeholder — set for your material".

## Chip (`ss-chip`)

A selected face, edge or hole on the Geometry tab: a mono label on `surface-sunken` with a
`line-strong` border and a × button that removes it ("Remove Face 14 · Z −6.000 mm").
A selection that is gone gets an `alarm` border and the word "Missing:" (colour never
alone), with the message in `sp-error` above the chips.

## Geometry slots (`sp-slots`, `project/ModelGeometry.tsx`)

One `sp-slot` per kind an operation takes from the model (Floor faces, Outline faces,
Edge chains, Holes, Silhouette, Section), each with a `line` rule above, its chips and
**Select in view**. While a slot is active it has a 3px `brand` bar, its button is
pressed (primary, "Done"), the view picks only that kind and the view hint shows what to
click in `brand`.

## Find features (`sp-features`, `project/FindFeatures.tsx`)

A dialog listing what the placed model suggests: one `sp-feature` card per pocket, hole
size and outline (`surface-sunken`, `radius-md`), the kind in bold, a description, and a
**Create operation: …** button per suggestion.

## Viewport (`sp-viewport-inner`, `src/viewport/`)

The 3D view (React Three Fiber, Z up). Every colour is a token read from the computed CSS
variables (`viewport/colors.ts`) and re-read when the theme changes: model `ink-muted` with
`line` edges, hover `brand-soft`, selected `brand`, stock `line-strong` (translucent),
WCS and triad `axis-x/y/z`, feed `ink-muted`, rapids dashed `line-strong`, the selected
operation's path `brand`.

- **Toolbar** (`sp-view-toolbar`, top left): Select filter Faces / Edges / Loops /
  Points (`Seg`), Persp / Ortho, Fit (F), Simulate.
- **Move legend** (`sp-view-legend`, bottom): one checkbox per move kind with its colour
  swatch; leads and ramps can be hidden.
- **View cube** (`sp-viewcube`, top right): CSS 3D faces turned with the camera; a face
  click shows that view, Iso the isometric one. Only faces turned towards the viewer take
  clicks. The axis triad beside it uses the axis tokens.
- **All paths** (move legend): when operations are selected only their toolpaths show; All
  paths shows the others too, dimmed. Each operation row in the tree has an eye
  (`sp-eye`) that hides its toolpaths whatever is selected.
- **Compare with model** (`sp-compare-panel`, `viewport/SimCompare.tsx`): in Simulate,
  the stock surface is coloured per cell (leftover `hold`, gouge `alarm`, matching `run`)
  and a legend on `surface-raised` names each with its cell count and largest depth.
  Playing on ends the comparison; the legend then offers Compare again.
- **Hint** (`sp-view-hint`): navigation help, what is under the pointer, or, in `brand`
  (`sp-view-request`), what a waiting pick wants ("Click the face … that should face up").

## Model panels (`project/ModelPanels.tsx`)

- **Setup ▸ Model:** a select of the project's models ("The 2D drawing only" first), Up
  (an axis, or the picked face) with **Pick top face**, and the stock: `Seg` Around the
  model (Sides / Top / Bottom allowances) or Fixed size (size and the model's position in
  it). Fields apply on blur or Enter; a bad value shows `ss-field-error` and changes
  nothing.
- **Model inspector:** name and path, kind, size, units (and whether they were chosen on
  import), face / edge / triangle counts, which setups machine it, Show/Hide and Remove.
- **WCS picker** gains Model top front-left, Model top centre and Picked point once a
  setup holds a model.

## Generate progress (`sp-progress`)

In the app bar while generating: a spinner, "Generating n of m: name", a bar in `brand`
and Cancel. Cancel stops before the next operation and changes nothing. A model import
shows the same way: "Importing block.step: Triangulating".

## Toolbar (`ss-toolbar`)

Viewport tools: a `surface-raised` strip of quiet buttons (`ss-btn ss-btn-quiet`), with
`ss-toolbar-sep` between groups.

## Dock (`ss-dock`) and resize handle (`ss-split`)

- The bottom dock is a panel with a tab row and a Hide/Show button (`aria-expanded`).
- Resize handles are buttons in the `space-6` gap between panels:
  - drag one with the mouse, or focus it and use the arrow keys (16 px a step);
  - the grip appears in `line-strong` on hover and focus.
- Sizes are saved per user and kept within limits, so the viewport never drops below
  400 × 240 px.
