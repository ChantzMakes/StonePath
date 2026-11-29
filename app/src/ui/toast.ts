// Short messages at the bottom of the viewport (#toast, role=status). Errors
// stay longer and start with "Error:" (legacy.css), so colour is not the only cue.

let timer = 0;

export function toast(msg: string, kind: "info" | "error" = "info") {
  const t = document.getElementById("toast");
  if (!t) return;
  t.textContent = msg;
  t.className = `show ${kind}`;
  clearTimeout(timer);
  timer = window.setTimeout(() => (t.className = ""), kind === "error" ? 8000 : 3500);
}

export function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** Run `fn`; an exception becomes an error toast. Returns false if it threw. */
export function attempt(fn: () => void): boolean {
  try {
    fn();
    return true;
  } catch (e) {
    toast(errText(e), "error");
    return false;
  }
}
