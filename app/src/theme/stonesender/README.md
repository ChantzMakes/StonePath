# StoneSender: design system

StoneSender is desktop CNC control software. The look is a workshop instrument: calm dark surfaces, clear numbers, one spindle-orange accent that marks the tool and the action. It comes from the logo: a spindle bit cutting a stone inside a rounded frame.

## Voice

- Short, plain, operator language: "Start job", "Feed hold", "Zero X", "Load file…". Verbs first, sentence case.
- Use machine terms exactly (work zero, DRO, feed rate, spindle, G-code). Always show units (mm, in, mm/min, RPM).
- Errors say what happened and what to do: "Alarm 2: soft limit. Jog away from the limit, then Unlock." No exclamation marks, no emoji.

## Logo

The mark (Logos group) is the framed spindle and stone. The wordmark is live text, not an image: **Stone** in `mark-ink` + **Sender** in `brand-text` (large sizes may use `brand`), Space Grotesk 600, letter-spacing −0.02em, set 10px to the right of the mark at about 0.65× the mark's height. Use the small mark below 24px and the app icon for the OS icon.

## Colour

Two themes; **Dark is the default** (and the first theme, so unthemed values fall back to it); Light is for bright shops and printouts.

- Surfaces stack `surface` → `surface-raised` (panels) → `surface-sunken` (wells inside panels). No shadows; panels are separated by `line` hairlines and `space-6` gaps.
- `brand` (spindle orange) is rare: the primary button, the active G-code line marker, the logo. Small orange text uses `brand-text`.
- Machine state colours `run`, `hold`, `alarm` are only for state, and always come with a word.
- Axis colours `axis-x`, `axis-y`, `axis-z` tint axis letters only.

## Type

- `display` (Space Grotesk): window titles, panel titles, axis letters, wordmark.
- `sans` (Inter): all UI text; `body` 14/20 is the base size; `label` 12/16 uppercase, 0.06em tracking, `ink-muted` for panel headings.
- `mono` (JetBrains Mono): every number the machine reports (`dro`, `dro-s`) and G-code (`code`). Tabular numerals always.
- All three are Google Fonts; bundle them with the app (desktop apps shouldn't depend on network fonts).

## Layout (main window)

Minimum window 1280×800. App bar across the top (AppBar). Below it, three columns with `space-6` gaps and `space-4` panel padding:

1. Left, ~320px: file and GcodeView.
2. Centre, fluid: 3D toolpath viewport on `surface-sunken`; toolpath lines in `ink-muted`, completed cut in `brand`, tool position as a `brand` dot.
3. Right, ~340px: DRO on top, JogPad below, then spindle/feed overrides.

A console strip (mono, `code`) can dock along the bottom. Panels use `radius-lg`; controls use `radius-md`.

## Components

CSS-only, in `components/bundle.css` (class prefix `ss-`): Button, StatusBadge, DRO, JogPad, AppBar, GcodeView. Each component's README states its rules. They are plain HTML + CSS, so port the classes to whatever UI framework the app uses (React, Svelte, Qt stylesheets…), keeping the token names.

## Accessibility and safety

- Text meets 4.5:1 on its stated surfaces in both themes; control borders and focus rings 3:1.
- Every interactive element is a real `<button>`/`<input>` with a visible `focus-ring`.
- Targets at least `control-h`; jog keys `jog-size` for gloved hands.
- The on-screen Stop is a software stop and is labelled "Stop", never "E-stop". The machine's hardware emergency stop remains the safety device.

## For Claude Code

Read `tokens.json` for every value and `components/bundle.css` for the reference implementation. Expose tokens as CSS custom properties named after each token (`--surface`, `--brand`, `--space-4`, `--radius-md`, `--font-mono`…), with the theme switched by a `data-theme="dark|light"` attribute on the root element and Dark as the default. Copy the logo SVGs from the Logos group as files; don't redraw them.
