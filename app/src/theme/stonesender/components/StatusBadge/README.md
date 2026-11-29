# StatusBadge

The machine's state, shown once in the app bar and wherever a job is listed. States: Idle (`ink-muted`), Run (`run`), Hold (`hold`), Alarm (`alarm`), Disconnected (`ink-muted`, hollow dot).

- Always a dot **and** a word: colour alone never carries the state.
- Uppercase `label` style on a `surface-sunken` pill, `radius-pill`.
- Mirror the controller's own state names (e.g. GRBL `Idle`, `Run`, `Hold`, `Alarm`, `Door`, `Check`) rather than inventing new ones.
