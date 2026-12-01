// Modal questions (confirm delete, unsaved changes). `ask()` opens one and
// resolves with the chosen action's value, or null for Cancel / Escape.
// <DialogHost/> renders it, once, at the root of the shell.

import { useEffect, useRef, type ReactNode } from "react";
import { create } from "zustand";
import { Button } from "./components";

export interface DialogAction<T> {
  label: string;
  value: T;
  /** The one recommended answer (brand fill). */
  primary?: boolean;
  /** Destructive answers are labelled with what they destroy. */
  danger?: boolean;
}

export interface DialogSpec<T> {
  title: string;
  body: ReactNode;
  actions: DialogAction<T>[];
  /** Label of the cancel button (default "Cancel"). */
  cancel?: string;
}

interface Open {
  spec: DialogSpec<unknown>;
  resolve: (v: unknown) => void;
}

const useDialog = create<{ open: Open | null }>(() => ({ open: null }));

export function ask<T>(spec: DialogSpec<T>): Promise<T | null> {
  return new Promise((resolve) => {
    useDialog.getState().open?.resolve(null);
    useDialog.setState({ open: { spec: spec as DialogSpec<unknown>, resolve: resolve as (v: unknown) => void } });
  });
}

/** Answer the open dialog with `v` (for buttons inside a dialog's body). */
export function answerDialog(v: unknown) {
  const o = useDialog.getState().open;
  useDialog.setState({ open: null });
  o?.resolve(v);
}

/** "Delete X?" with a Delete button naming nothing else. */
export async function confirmDelete(what: string, detail?: string): Promise<boolean> {
  const r = await ask({
    title: `Delete ${what}?`,
    body: detail ?? "You can undo this with Ctrl+Z.",
    actions: [{ label: "Delete", value: true, danger: true, primary: true }],
  });
  return r === true;
}

export function DialogHost() {
  const open = useDialog((s) => s.open);
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal?.();
    if (!open && d.open) d.close();
  }, [open]);
  const done = answerDialog;
  return (
    <dialog
      ref={ref}
      className="ss-dialog"
      aria-labelledby="ss-dialog-title"
      onCancel={(e) => {
        e.preventDefault();
        done(null);
      }}
    >
      {open && (
        <form method="dialog" onSubmit={(e) => e.preventDefault()}>
          <h2 id="ss-dialog-title" className="ss-dialog-title">
            {open.spec.title}
          </h2>
          <div className="ss-dialog-body">{open.spec.body}</div>
          <div className="ss-dialog-actions">
            <Button onClick={() => done(null)}>{open.spec.cancel ?? "Cancel"}</Button>
            {open.spec.actions.map((a) => (
              <Button
                key={a.label}
                primary={a.primary && !a.danger}
                className={a.danger ? "ss-btn-stop" : undefined}
                autoFocus={a.primary}
                onClick={() => done(a.value)}
              >
                {a.label}
              </Button>
            ))}
          </div>
        </form>
      )}
    </dialog>
  );
}
