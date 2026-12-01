// Auto-update (M2 plan step 5, decision D55). The desktop app asks GitHub
// Releases whether a newer signed build exists. On start it asks quietly:
// offline or failing, nothing is shown. "Check for updates…" asks out loud
// and says what it found. Nothing downloads or installs until the user says
// so. The browser dev build has no updater.
//
// The plugin calls sit behind `UpdaterApi`, so the logic here is tested
// with a fake (updates.test.ts).

import { create } from "zustand";

/** An update the server offered. */
export interface FoundUpdate {
  version: string;
  /** Release notes, plain text (may be empty). */
  notes: string;
  /** Publication date as given (ISO 8601), or null. */
  date: string | null;
  /** Download and install it; `progress` gets bytes done and the total if known. */
  install(progress: (done: number, total: number | null) => void): Promise<void>;
}

export interface UpdaterApi {
  /** The running version. */
  current(): Promise<string>;
  /** A newer version, or null when this one is the latest. */
  check(): Promise<FoundUpdate | null>;
  /** Start the installed version. */
  relaunch(): Promise<void>;
}

export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking"; manual: boolean }
  | { kind: "current"; version: string }
  | { kind: "available"; version: string; current: string; notes: string; date: string | null }
  | { kind: "downloading"; version: string; done: number; total: number | null }
  | { kind: "restarting"; version: string }
  | { kind: "failed"; message: string; during: "check" | "install" };

interface UpdateStore {
  state: UpdateState;
  /** The update behind an "available" state. */
  found: FoundUpdate | null;
  /** The running version, once known. */
  current: string;
}

export const useUpdates = create<UpdateStore>(() => ({ state: { kind: "idle" }, found: null, current: "" }));

export const AUTO_KEY = "stonepath.updates.auto";

/** Whether to check on start: on unless turned off. */
export function parseAuto(raw: string | null): boolean {
  return raw !== "off";
}

export function autoCheck(): boolean {
  try {
    return parseAuto(localStorage.getItem(AUTO_KEY));
  } catch {
    return true;
  }
}

export function setAutoCheck(on: boolean) {
  try {
    localStorage.setItem(AUTO_KEY, on ? "on" : "off");
  } catch {
    // Not kept; checks stay on.
  }
}

/** Plugin and network errors in words a user can act on. */
export function friendlyError(e: unknown, during: "check" | "install"): string {
  const raw = e instanceof Error ? e.message : String(e);
  const net = /network|dns|connect|timed? ?out|offline|resolve|request|fetch|tls|certificate/i.test(raw);
  if (during === "check")
    return net
      ? "StonePath couldn't reach GitHub to check for updates. Check your internet connection and try again."
      : `StonePath couldn't check for updates (${raw}). Try again later, or download the latest version from github.com/ChantzMakes/StonePath/releases.`;
  if (/signature/i.test(raw))
    return "The downloaded update failed its signature check, so it was not installed. Try again later, or download it from github.com/ChantzMakes/StonePath/releases.";
  return net
    ? "The download stopped. Check your internet connection and try again. Nothing was changed."
    : `The update could not be installed (${raw}). Nothing was changed. You can download it from github.com/ChantzMakes/StonePath/releases.`;
}

const set = (state: UpdateState, found?: FoundUpdate | null) =>
  useUpdates.setState(found === undefined ? { state } : { state, found });

/** Ask for an update. `manual`: the user asked, so errors and "up to date"
 *  are kept for the dialog; a quiet check that fails goes back to idle. */
export async function checkForUpdates(api: UpdaterApi, manual: boolean): Promise<UpdateState> {
  const busy = useUpdates.getState().state.kind;
  if (busy === "downloading" || busy === "restarting") return useUpdates.getState().state;
  set({ kind: "checking", manual });
  try {
    const [current, found] = await Promise.all([api.current(), api.check()]);
    useUpdates.setState({ current });
    if (!found) set(manual ? { kind: "current", version: current } : { kind: "idle" }, null);
    else
      set(
        { kind: "available", version: found.version, current, notes: found.notes.trim(), date: found.date },
        found,
      );
  } catch (e) {
    set(manual ? { kind: "failed", message: friendlyError(e, "check"), during: "check" } : { kind: "idle" }, null);
  }
  return useUpdates.getState().state;
}

/** Download and install the offered update, then restart into it. On
 *  Windows the installer closes the app itself before the restart. */
export async function installUpdate(api: UpdaterApi): Promise<boolean> {
  const { state, found } = useUpdates.getState();
  if (state.kind !== "available" || !found) return false;
  const version = found.version;
  set({ kind: "downloading", version, done: 0, total: null });
  try {
    await found.install((done, total) => set({ kind: "downloading", version, done, total }));
  } catch (e) {
    set({ kind: "failed", message: friendlyError(e, "install"), during: "install" });
    return false;
  }
  set({ kind: "restarting", version });
  await api.relaunch();
  return true;
}

/** Close a result: back to the offered update if there is one, else idle. */
export function dismissUpdate() {
  const { state, found, current } = useUpdates.getState();
  if (state.kind !== "current" && state.kind !== "failed") return;
  set(
    found
      ? { kind: "available", version: found.version, current, notes: found.notes.trim(), date: found.date }
      : { kind: "idle" },
  );
}

/** "45 %", or the size so far when the total isn't known. */
export function progressText(done: number, total: number | null): string {
  if (!done && !total) return "starting";
  if (total && total > 0) return `${Math.min(100, Math.floor((done / total) * 100))} %`;
  return `${(done / 1048576).toFixed(1)} MB`;
}

/** The real updater, in the desktop app; null in the browser. */
export async function tauriUpdater(): Promise<UpdaterApi | null> {
  if (!("__TAURI_INTERNALS__" in window)) return null;
  const [{ check }, { relaunch }, { getVersion }] = await Promise.all([
    import("@tauri-apps/plugin-updater"),
    import("@tauri-apps/plugin-process"),
    import("@tauri-apps/api/app"),
  ]);
  return {
    current: getVersion,
    relaunch,
    async check() {
      const u = await check({ timeout: 30_000 });
      if (!u) return null;
      return {
        version: u.version,
        notes: u.body ?? "",
        date: u.date ?? null,
        async install(progress) {
          let done = 0;
          let total: number | null = null;
          await u.downloadAndInstall((ev) => {
            if (ev.event === "Started") total = ev.data.contentLength ?? null;
            else if (ev.event === "Progress") done += ev.data.chunkLength;
            progress(done, total);
          });
        },
      };
    },
  };
}
