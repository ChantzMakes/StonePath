# shell

The main window: app bar, side panels, viewport, dock (`Shell.tsx`), the window
preferences (`prefs.ts`, `store.ts`), and updates.

## Updates (M2 plan step 5, decision D55)

- `updates.ts`: the logic and its store, `useUpdates`. `checkForUpdates(api, manual)`
  and `installUpdate(api)` work against `UpdaterApi`; `tauriUpdater()` is the real one
  (Tauri updater and process plugins) and is null in the browser. A quiet check
  (on start) that fails or finds nothing goes back to `idle`; a manual one keeps
  `current` or `failed` for its dialog. `friendlyError` turns plugin errors into
  something to do.
- `UpdateNotice.tsx`: `UpdateStatus` / `UpdateBadge` in the app bar (**Update
  available: X** with a `run` dot, then "Downloading StonePath X: 45 %" and
  "Restarting into StonePath X…"); `offerUpdate()` (what's new, **Install and restart**
  or **Later**, unsaved changes first); `checkNow()` for File ▸ Check for updates…;
  `startUpdateChecks()` from the shell's first render.
- The "Check for updates when StonePath starts" checkbox in both dialogs stores
  `stonepath.updates.auto` (`on` / `off`, on when missing).
- Gallery: **Updates** section.
