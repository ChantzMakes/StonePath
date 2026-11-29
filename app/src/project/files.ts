// Project files (M2 redesign plan §2): New / Open / Save / Save as, a prompt
// before unsaved changes are lost, and recent files.

import { backend } from "../backend";
import { newProject, type Project } from "../model";
import { ask } from "../ui/Dialog";
import { errText, toast } from "../ui/toast";
import { projectName, useProject } from "./store";

export const RECENT_KEY = "stonepath.recent";
export const RECENT_MAX = 8;

const prefs = (): Storage | null => (typeof localStorage === "undefined" ? null : localStorage);

/** Recent project paths, newest first (desktop app: full paths). */
export function recentFiles(): string[] {
  try {
    const v = JSON.parse(prefs()?.getItem(RECENT_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, RECENT_MAX) : [];
  } catch {
    return [];
  }
}

/** `list` with `path` moved to the front (case-insensitive on Windows paths). */
export function withRecent(list: string[], path: string): string[] {
  const same = (a: string) => a.toLowerCase() === path.toLowerCase();
  return [path, ...list.filter((p) => !same(p))].slice(0, RECENT_MAX);
}

function remember(path: string) {
  prefs()?.setItem(RECENT_KEY, JSON.stringify(withRecent(recentFiles(), path)));
}

export function forget(path: string) {
  prefs()?.setItem(RECENT_KEY, JSON.stringify(recentFiles().filter((p) => p !== path)));
}

/** Recent files work where a path can be opened again (not plain browsers). */
export async function recentSupported(): Promise<boolean> {
  return (await backend()).kind === "tauri";
}

/** If there are unsaved changes, ask whether to save them first. Resolves
 *  true when it is fine to go on (saved, or the user chose not to). */
export async function confirmDiscard(action: string): Promise<boolean> {
  const s = useProject.getState();
  if (!s.dirty) return true;
  const r = await ask({
    title: `Save changes to ${projectName(s.path)}?`,
    body: `Your changes will be lost if you ${action} without saving.`,
    actions: [
      { label: "Don't save", value: "discard" as const, danger: true },
      { label: "Save", value: "save" as const, primary: true },
    ],
  });
  if (r === "save") return save(false);
  return r === "discard";
}

function opened(p: Project, path: string | null) {
  useProject.getState().load(p, path);
  if (path) remember(path);
}

export async function newFile() {
  if (!(await confirmDiscard("start a new project"))) return;
  opened(newProject(), null);
}

export async function open() {
  if (!(await confirmDiscard("open another project"))) return;
  try {
    const r = await (await backend()).openProject();
    if (!r) return;
    opened(r.project, r.path);
    toast(`Opened ${projectName(r.path)}`);
  } catch (e) {
    toast(errText(e), "error");
  }
}

export async function openRecent(path: string) {
  if (!(await confirmDiscard("open another project"))) return;
  try {
    opened(await (await backend()).openProjectPath(path), path);
    toast(`Opened ${projectName(path)}`);
  } catch (e) {
    forget(path);
    toast(`${errText(e)} — removed from recent files`, "error");
  }
}

/** Save (or Save as with `as`). Resolves true when the file was written. */
export async function save(as: boolean): Promise<boolean> {
  const s = useProject.getState();
  const b = await backend();
  try {
    // No path yet: the backend asks where (a browser downloads instead).
    const written = await b.saveProject(s.project, as ? null : s.path);
    if (!written) return false;
    useProject.getState().markSaved(written);
    remember(written);
    toast(`Saved ${projectName(written)}`);
    return true;
  } catch (e) {
    toast(errText(e), "error");
    return false;
  }
}
