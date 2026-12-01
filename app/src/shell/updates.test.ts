// Step 5: the update check and install, against a fake updater.

import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  checkForUpdates,
  dismissUpdate,
  friendlyError,
  installUpdate,
  parseAuto,
  progressText,
  useUpdates,
  type FoundUpdate,
  type UpdaterApi,
} from "./updates";

function fake(opts: { found?: Partial<FoundUpdate> | null; checkError?: string; installError?: string } = {}) {
  const relaunch = vi.fn(async () => {});
  const install = vi.fn(async (progress: (d: number, t: number | null) => void) => {
    progress(0, 2_000_000);
    progress(1_000_000, 2_000_000);
    if (opts.installError) throw new Error(opts.installError);
    progress(2_000_000, 2_000_000);
  });
  const api: UpdaterApi = {
    current: async () => "0.1.0",
    check: async () => {
      if (opts.checkError) throw new Error(opts.checkError);
      return opts.found === null || opts.found === undefined
        ? null
        : { version: "0.2.0", notes: "  Faster pockets.\n", date: "2026-12-02T10:00:00Z", install, ...opts.found };
    },
    relaunch,
  };
  return { api, relaunch, install };
}

beforeEach(() => useUpdates.setState({ state: { kind: "idle" }, found: null, current: "" }));

describe("checking", () => {
  it("offers a newer version with its notes, trimmed", async () => {
    const { api } = fake({ found: {} });
    const s = await checkForUpdates(api, false);
    expect(s).toEqual({ kind: "available", version: "0.2.0", current: "0.1.0", notes: "Faster pockets.", date: "2026-12-02T10:00:00Z" });
  });

  it("says up to date only when the user asked", async () => {
    expect(await checkForUpdates(fake().api, true)).toEqual({ kind: "current", version: "0.1.0" });
    expect(await checkForUpdates(fake().api, false)).toEqual({ kind: "idle" });
  });

  it("stays quiet when a start-up check fails, and explains when the user asked", async () => {
    const { api } = fake({ checkError: "error sending request: dns error" });
    expect(await checkForUpdates(api, false)).toEqual({ kind: "idle" });
    const s = await checkForUpdates(api, true);
    expect(s.kind).toBe("failed");
    expect(s.kind === "failed" && s.message).toMatch(/couldn't reach GitHub.*internet connection/);
  });

  it("closing a result goes back to the offered update, or idle", async () => {
    await checkForUpdates(fake().api, true);
    dismissUpdate();
    expect(useUpdates.getState().state).toEqual({ kind: "idle" });
    const { api } = fake({ found: {}, installError: "connection reset" });
    await checkForUpdates(api, false);
    await installUpdate(api);
    expect(useUpdates.getState().state.kind).toBe("failed");
    dismissUpdate();
    expect(useUpdates.getState().state).toMatchObject({ kind: "available", version: "0.2.0", current: "0.1.0" });
  });
});

describe("installing", () => {
  it("downloads with progress, then restarts", async () => {
    const { api, relaunch } = fake({ found: {} });
    await checkForUpdates(api, false);
    const seen: string[] = [];
    const off = useUpdates.subscribe((s) => s.state.kind === "downloading" && seen.push(progressText(s.state.done, s.state.total)));
    expect(await installUpdate(api)).toBe(true);
    off();
    expect(seen).toEqual(["starting", "0 %", "50 %", "100 %"]);
    expect(useUpdates.getState().state).toEqual({ kind: "restarting", version: "0.2.0" });
    expect(relaunch).toHaveBeenCalledOnce();
  });

  it("does nothing without an offered update, and doesn't restart after a failed install", async () => {
    const none = fake();
    expect(await installUpdate(none.api)).toBe(false);
    const bad = fake({ found: {}, installError: "signature verification failed" });
    await checkForUpdates(bad.api, false);
    expect(await installUpdate(bad.api)).toBe(false);
    expect(bad.relaunch).not.toHaveBeenCalled();
    const s = useUpdates.getState().state;
    expect(s.kind === "failed" && s.message).toMatch(/signature check, so it was not installed/);
  });

  it("a check while downloading leaves the download alone", async () => {
    const { api } = fake({ found: {} });
    await checkForUpdates(api, false);
    useUpdates.setState({ state: { kind: "downloading", version: "0.2.0", done: 5, total: 10 } });
    expect(await checkForUpdates(api, true)).toEqual({ kind: "downloading", version: "0.2.0", done: 5, total: 10 });
  });
});

describe("words and settings", () => {
  it("checks on start unless turned off", () => {
    expect(parseAuto(null)).toBe(true);
    expect(parseAuto("on")).toBe(true);
    expect(parseAuto("off")).toBe(false);
  });

  it("shows percent, or megabytes when the size is unknown", () => {
    expect(progressText(512, 1024)).toBe("50 %");
    expect(progressText(3_145_728, null)).toBe("3.0 MB");
    expect(progressText(0, null)).toBe("starting");
  });

  it("names what went wrong without jargon", () => {
    expect(friendlyError(new Error("operation timed out"), "install")).toMatch(/download stopped.*Nothing was changed/);
    expect(friendlyError("404 Not Found", "check")).toMatch(/couldn't check for updates \(404 Not Found\)/);
  });
});
