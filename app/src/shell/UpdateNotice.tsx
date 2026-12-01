// Update notice and dialogs (M2 plan step 5). The app bar shows "Update
// available" once a check finds a newer version, and the download progress
// while one installs. Install asks to save unsaved changes first, since the
// app restarts. File ▸ Check for updates… says what it found either way.

import { useState } from "react";
import { confirmDiscard } from "../project/files";
import { Button } from "../ui/components";
import { ask } from "../ui/Dialog";
import {
  autoCheck,
  checkForUpdates,
  dismissUpdate,
  installUpdate,
  progressText,
  setAutoCheck,
  tauriUpdater,
  useUpdates,
  type UpdateState,
} from "./updates";

/** Ask quietly once the window is up, unless turned off. */
export function startUpdateChecks() {
  if (!autoCheck()) return;
  window.setTimeout(async () => {
    const api = await tauriUpdater();
    if (api) await checkForUpdates(api, false);
  }, 4000);
}

/** File ▸ Check for updates…: check, then say what was found. */
export async function checkNow() {
  const api = await tauriUpdater();
  if (!api) {
    await ask({
      title: "Updates",
      body: "This is the development build in a browser. The installed desktop app checks for updates itself.",
      actions: [],
      cancel: "Close",
    });
    return;
  }
  const s = await checkForUpdates(api, true);
  if (s.kind === "available") await offerUpdate();
  else if (s.kind === "current" || s.kind === "failed") {
    await ask({
      title: s.kind === "current" ? "StonePath is up to date" : "Couldn't check for updates",
      body: s.kind === "current" ? <UpToDate version={s.version} /> : <p className="sp-error">{s.message}</p>,
      actions: [],
      cancel: "Close",
    });
    dismissUpdate();
  }
}

/** The "new version" dialog: notes, then Install and restart or Later. */
export async function offerUpdate() {
  const s = useUpdates.getState().state;
  if (s.kind !== "available") return;
  const go = await ask({
    title: `StonePath ${s.version} is available`,
    body: <UpdateNotes state={s} />,
    actions: [{ label: "Install and restart", value: true, primary: true }],
    cancel: "Later",
  });
  if (!go) return;
  if (!(await confirmDiscard("restart StonePath to update"))) return;
  const api = await tauriUpdater();
  if (!api) return;
  if (!(await installUpdate(api))) {
    const f = useUpdates.getState().state;
    if (f.kind === "failed")
      await ask({ title: "The update was not installed", body: <p className="sp-error">{f.message}</p>, actions: [], cancel: "Close" });
    dismissUpdate();
  }
}

function UpToDate({ version }: { version: string }) {
  return (
    <>
      <p>You have the latest version, {version}.</p>
      <AutoCheckBox />
    </>
  );
}

export function UpdateNotes({ state }: { state: Extract<UpdateState, { kind: "available" }> }) {
  return (
    <>
      <p>
        {state.current ? `You have ${state.current}. ` : ""}
        Installing takes a minute; StonePath closes and opens again on the new version. Save your work first. You'll be asked if
        anything is unsaved.
      </p>
      {state.notes && (
        <div className="sp-update-notes" aria-label="What's new">
          <strong>What's new</strong>
          <p>{state.notes}</p>
        </div>
      )}
      <AutoCheckBox />
    </>
  );
}

function AutoCheckBox() {
  const [on, setOn] = useState(autoCheck);
  return (
    <label className="sp-check-row">
      <input
        className="sp-check"
        type="checkbox"
        checked={on}
        onChange={(e) => {
          setAutoCheck(e.target.checked);
          setOn(e.target.checked);
        }}
      />
      Check for updates when StonePath starts
    </label>
  );
}

/** App bar: the offered update, or the download in progress. */
export function UpdateStatus() {
  const s = useUpdates((x) => x.state);
  return <UpdateBadge state={s} onOpen={() => void offerUpdate()} />;
}

/** What UpdateStatus draws for a state (also in the gallery). */
export function UpdateBadge({ state: s, onOpen }: { state: UpdateState; onOpen: () => void }) {
  if (s.kind === "available")
    return (
      <Button className="sp-update-btn" onClick={onOpen} title={`StonePath ${s.version} is ready to install`}>
        <span className="sp-update-dot" aria-hidden="true" />
        Update available: {s.version}
      </Button>
    );
  if (s.kind === "downloading" || s.kind === "restarting")
    return (
      <div className="sp-progress" role="status" aria-live="polite">
        <span className="sp-spinner" aria-hidden="true" />
        <span>
          {s.kind === "restarting"
            ? `Restarting into StonePath ${s.version}…`
            : `Downloading StonePath ${s.version}: ${progressText(s.done, s.total)}`}
        </span>
        {s.kind === "downloading" && s.total ? (
          <progress max={s.total} value={s.done} aria-label="Update download progress" />
        ) : null}
      </div>
    );
  return null;
}
