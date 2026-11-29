# Button

Commands the operator issues: start, hold, load, stop. **Primary** (`brand` fill, `on-brand` text) once per panel, for the main action (Start job, Connect). Default buttons use `surface-raised` with a `line-strong` border. **Stop** uses `alarm` / `on-alarm` and sits apart from Start, never next to it without a gap of `space-6`.

- Labels are verbs, sentence case: "Start job", "Load file…".
- Height `control-h`; radius `radius-md`; focus ring `focus-ring`, 2px, offset 2px.
- Disabled at 45% opacity; keep the label so the operator knows what will become available.
- The on-screen Stop sends a software stop. It is not a safety device and never replaces the machine's hardware E-stop; don't label it "E-stop".
