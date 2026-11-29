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

## Generate progress (`sp-progress`)

In the app bar while generating: a spinner, "Generating n of m: name", a bar in `brand`
and Cancel. Cancel stops before the next operation and changes nothing.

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
