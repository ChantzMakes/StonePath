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
- A status uses a StatusBadge (dot and word). A suppressed row (`is-suppressed`) has its name
  in `ink-muted` with a strikethrough, plus the word "Suppressed".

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
