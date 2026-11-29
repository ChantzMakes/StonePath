# JogPad

Manual axis movement. A 4-column grid of `jog-size` keys: XY cross on the left three columns, Z+ / Z− in the fourth. Centre key is Home (`brand-soft` fill, `brand` border, `brand-text` label).

- Each key shows axis letter (axis colour) and direction sign: "X+", "Z−" (true minus sign).
- Step size is a segmented control (`ss-seg`) under the pad, in `mono`; the pressed segment uses `aria-pressed`.
- Keyboard jogging is opt-in and only while the jog panel has focus; never bind global keys.
- Disable the whole pad while a job runs or the machine is in Alarm.
