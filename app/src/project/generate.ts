// Generation off the UI thread (M2 redesign plan §2, decision D50). The
// backend runs a setup's operations on a worker thread; this polls its
// progress, shows the operation being generated, and can cancel (the backend
// stops before the next operation). Results arrive as one binary buffer.
//
// Nothing here runs by itself unless Auto-generate is on.

import { backend } from "../backend";
import { errText, toast } from "../ui/toast";
import { decodePaths } from "./paths";
import { freshOutput, postBlocked, projectName, useProject } from "./store";

const POLL_MS = 60;
const AUTO_DELAY_MS = 600;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Generate setup `setup` (default: the one shown). `force` = operation ids
 *  to regenerate even if nothing they read changed. Resolves true when the
 *  job finished (with or without errors), false if cancelled or failed. */
export async function generate(opts: { setup?: number; force?: number[]; quiet?: boolean } = {}): Promise<boolean> {
  const st = useProject.getState();
  if (st.job) return false;
  const setup = opts.setup ?? st.setupIndex;
  const project = st.project;
  const s = project.setups[setup];
  if (!s) {
    toast("Create a setup first", "error");
    return false;
  }
  const enabled = s.operations.filter((o) => o.enabled);
  if (!enabled.length) {
    toast(`${s.name} has no operations to generate`, "error");
    return false;
  }
  const b = await backend();
  let id: number;
  try {
    id = await b.generateStart(project, setup, opts.force);
  } catch (e) {
    toast(errText(e), "error");
    return false;
  }
  st.beginJob({ id, setup, done: 0, total: enabled.length, current: enabled[0].id ?? null, cancelling: false });
  try {
    for (;;) {
      await sleep(POLL_MS);
      const j = await b.generateStatus(id);
      if (j.state === "running") {
        useProject.getState().progressJob(j.done, j.current);
        continue;
      }
      if (j.state === "cancelled") {
        useProject.getState().endJob();
        if (!opts.quiet) toast("Generation cancelled — nothing changed");
        return false;
      }
      if (j.state === "failed" || !j.report) {
        useProject.getState().endJob();
        toast(j.error ?? "Generation failed", "error");
        return false;
      }
      const paths = decodePaths(await b.generatePaths(id));
      useProject.getState().finishJob(project, setup, j.report, paths);
      const errors = j.report.issues.filter((i) => i.severity === "Error").length;
      if (!opts.quiet) {
        if (errors) toast(`${errors} error(s) — the G-code is blocked until they are fixed (see Messages)`, "error");
        else toast(`${s.name}: ${enabled.length} operation(s) generated`);
      }
      return true;
    }
  } catch (e) {
    useProject.getState().endJob();
    toast(errText(e), "error");
    return false;
  }
}

/** Ask the running job to stop before its next operation. */
export async function cancelGenerate() {
  const j = useProject.getState().job;
  if (!j || j.cancelling) return;
  useProject.setState({ job: { ...j, cancelling: true } });
  try {
    await (await backend()).generateCancel(j.id);
  } catch (e) {
    toast(errText(e), "error");
  }
}

/** Write the G-code of setup `setup` (default: the one shown). With
 *  `generateFirst`, a setup that is not up to date is generated first (the
 *  user asked to post it, so this is not a silent regeneration). */
export async function post(opts: { setup?: number; generateFirst?: boolean } = {}) {
  const st = useProject.getState();
  const setup = opts.setup ?? st.setupIndex;
  if (postBlocked(st, setup) && opts.generateFirst && !st.job) {
    if (!(await generate({ setup, quiet: true }))) return;
  }
  const now = useProject.getState();
  const why = postBlocked(now, setup);
  if (why) return toast(why, "error");
  const out = freshOutput(now, setup)!;
  const stem = projectName(now.path).replace(/\.stonepath\.json$|\.json$/i, "") || "part";
  const s = now.project.setups[setup];
  // One file per setup: name it after the setup when there are several.
  const name = now.project.setups.length > 1 ? `${stem}-${s.name.replace(/[^\w.-]+/g, "_")}` : stem;
  try {
    const p = await (await backend()).exportNc(out.gcode!, `${name}.nc`);
    if (p) toast(`Posted ${projectName(p)}`);
  } catch (e) {
    toast(errText(e), "error");
  }
}

/** With Auto-generate on, generate the shown setup shortly after it changes. */
export function installAutoGenerate() {
  let timer = 0;
  return useProject.subscribe((s, before) => {
    if (!s.autoGenerate) return;
    if (s.project === before.project && s.autoGenerate === before.autoGenerate && s.setupIndex === before.setupIndex) return;
    clearTimeout(timer);
    timer = window.setTimeout(() => {
      const now = useProject.getState();
      const sp = now.project.setups[now.setupIndex];
      if (!now.autoGenerate || now.job || !sp?.operations.some((o) => o.enabled)) return;
      if (!freshOutput(now)) void generate({ quiet: true });
    }, AUTO_DELAY_MS);
  });
}
