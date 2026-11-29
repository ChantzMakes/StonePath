# DRO

Digital readout of axis positions. A `ss-panel` with a `label` heading ("Work position" / "Machine position") and one `surface-sunken` row per axis.

- Axis letter in `display` 700, coloured `axis-x` / `axis-y` / `axis-z`; the letter itself is the label, so colour is a bonus, not the only cue.
- Values in `mono` (`dro` style) with tabular numerals, right-aligned, fixed 3 decimals in mm, 4 in inches; the unit always shown in `ink-muted`.
- Never animate or tween readout numbers; show exactly what the controller reports.
- Per-row actions (Zero, Go to 0) go at the row's right end as small default buttons.
