// The feature tree (M2 redesign plan §2): Project → Models / Tools / Setups →
// Setup N → operations, numbered in order.
//
// ARIA tree with one tab stop: Up/Down move, Right/Left expand, collapse or
// go to the parent, Home/End, Enter selects, F2 renames, Delete deletes
// (after asking), Shift+F10 or the menu key opens the context menu.
// Click selects; Ctrl+click adds or removes an operation; Shift+click selects
// a run of operations; double-click renames. Operations drag to another
// place or setup.

import { useEffect, useMemo, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from "react";
import type { ModelRef, Project, Tool } from "../model";
import { importModel, replaceModelFile } from "../models/importer";
import { openFindFeatures } from "./FindFeatures";
import { useView } from "../viewport/store";
import { useModels, type ModelEntry } from "../models/store";
import { openMenu, type MenuEntry } from "../ui/Menu";
import { attempt } from "../ui/toast";
import {
  NEW_OP_TYPES,
  addSetupFrom,
  cannotAdd,
  deleteSelected,
  dropOps,
  duplicateSelected,
  generateOps,
  newOperation,
  postSetup,
  rename,
  toggleSuppress,
} from "./actions";
import { findOp, setModelVisible } from "./commands";
import { OP_KINDS } from "./opkinds";
import { generate } from "./generate";
import { STATUS_VIEW, allStatuses, type OpStatus } from "./status";
import { useProject, type Selection } from "./store";
import { legacy } from "./bridge";

type Kind = "project" | "models" | "drawing" | "model" | "tools" | "tool" | "setups" | "setup" | "op";

interface Row {
  key: string;
  level: number;
  kind: Kind;
  label: string;
  title?: string;
  meta?: string;
  parent: string | null;
  children: boolean;
  sel: Selection | null;
  setup?: number;
  /** Index of the operation in its setup. */
  index?: number;
  opId?: number;
  toolId?: number;
  modelId?: number;
  status?: OpStatus;
}

const round = (v: number) => Math.round(v * 1000) / 1000;

const TOOL_SHORT: Record<Tool["kind"]["type"], string> = {
  FlatEndmill: "flat",
  BallEndmill: "ball",
  Drill: "drill",
  VBit: "V-bit",
  Chamfer: "chamfer",
};

export function toolLabel(t: Tool): string {
  return `T${t.number} ${round(t.diameter)} mm ${TOOL_SHORT[t.kind.type]}`;
}

function modelMeta(m: ModelRef, e: ModelEntry | undefined): string {
  const kind = m.kind === "Brep" ? "solid" : "mesh";
  if (!e || e.state === "loading") return `${kind}, loading…`;
  if (e.state === "failed") return `${kind}, not loaded`;
  return kind;
}

function buildRows(p: Project, name: string, open: Set<string>, st: Record<number, OpStatus>, loaded: Record<number, ModelEntry>): Row[] {
  const rows: Row[] = [];
  const add = (r: Row) => rows.push(r);
  const shown = (k: string) => open.has(k);
  add({ key: "project", level: 1, kind: "project", label: name, parent: null, children: true, sel: { kind: "none" } });
  if (!shown("project")) return rows;
  add({ key: "models", level: 2, kind: "models", label: "Models", parent: "project", children: p.geometry.length > 0 || (p.models ?? []).length > 0, sel: { kind: "models" } });
  if (shown("models"))
    for (const m of p.models ?? [])
      add({
        key: `model:${m.id}`,
        level: 3,
        kind: "model",
        label: m.name,
        title: m.path,
        meta: modelMeta(m, loaded[m.id]),
        parent: "models",
        children: false,
        sel: { kind: "model", id: m.id },
        modelId: m.id,
      });
  if (shown("models") && p.geometry.length)
    add({
      key: "drawing",
      level: 3,
      kind: "drawing",
      label: "Drawing",
      meta: `${p.geometry.length} profiles`,
      parent: "models",
      children: false,
      sel: { kind: "models" },
    });
  add({ key: "tools", level: 2, kind: "tools", label: "Tools", parent: "project", children: p.tools.length > 0, sel: null });
  if (shown("tools"))
    for (const t of p.tools)
      add({
        key: `tool:${t.id}`,
        level: 3,
        kind: "tool",
        label: toolLabel(t),
        title: t.name,
        meta: t.name,
        parent: "tools",
        children: false,
        sel: { kind: "tool", id: t.id },
        toolId: t.id,
      });
  add({ key: "setups", level: 2, kind: "setups", label: "Setups", parent: "project", children: p.setups.length > 0, sel: null });
  if (shown("setups"))
    p.setups.forEach((s, si) => {
      const sk = `setup:${si}`;
      add({
        key: sk,
        level: 3,
        kind: "setup",
        label: s.name,
        meta: `${s.operations.length} ops`,
        parent: "setups",
        children: s.operations.length > 0,
        sel: { kind: "setup", index: si },
        setup: si,
      });
      if (shown(sk))
        s.operations.forEach((o, i) => {
          const tool = p.tools.find((t) => t.id === o.tool_id);
          add({
            key: `op:${o.id}`,
            level: 4,
            kind: "op",
            label: `${i + 1}. ${o.name}`,
            title: `${OP_KINDS[o.type as keyof typeof OP_KINDS]?.title ?? o.type} — ${STATUS_VIEW[st[o.id!]].word}`,
            meta: tool ? `T${tool.number}` : "no tool",
            parent: sk,
            children: false,
            sel: { kind: "ops", ids: [o.id!] },
            setup: si,
            index: i,
            opId: o.id,
            status: st[o.id!],
          });
        });
    });
  return rows;
}

const ICON: Record<OpStatus, string> = {
  UpToDate: "✓",
  NeedsRegen: "↻",
  Generating: "",
  Warning: "!",
  Error: "✕",
  Suppressed: "⊘",
};

/** Status as an icon with its word as tooltip and for screen readers. */
export function StatusIcon({ status }: { status: OpStatus }) {
  const v = STATUS_VIEW[status];
  return (
    <span className={`sp-status-icon sp-status-${v.badge}${status === "Generating" ? " is-spinning" : ""}`} title={`${v.word}: ${v.tip}`}>
      <span aria-hidden="true">{ICON[status]}</span>
      <span className="sp-visually-hidden">{v.word}</span>
    </span>
  );
}

function isSelected(sel: Selection, r: Row): boolean {
  if (!r.sel) return false;
  if (sel.kind === "ops" && r.kind === "op") return sel.ids.includes(r.opId!);
  if (r.kind === "drawing") return false;
  return JSON.stringify(sel) === JSON.stringify(r.sel) && sel.kind !== "none";
}

export function FeatureTree({ name }: { name: string }) {
  const project = useProject((s) => s.project);
  const selection = useProject((s) => s.selection);
  const gen = useProject((s) => s.gen);
  const job = useProject((s) => s.job);
  const outlinesHidden = useProject((s) => s.outlinesHidden);
  const hiddenOps = useView((s) => s.hiddenOps);
  const loaded = useModels((s) => s.entries);
  const current = job?.current ?? null;
  const st = useMemo(() => allStatuses(project, gen, new Set(current ? [current] : [])), [project, gen, current]);
  const [open, setOpen] = useState<Set<string>>(() => new Set(["project", "models", "tools", "setups", "setup:0"]));
  // New setups start expanded.
  useEffect(() => {
    setOpen((o) => {
      const n = new Set(o);
      project.setups.forEach((_, i) => {
        if (!o.has(`seen:${i}`)) n.add(`setup:${i}`).add(`seen:${i}`);
      });
      return n;
    });
  }, [project.setups.length]);
  const rows = useMemo(() => buildRows(project, name, open, st, loaded), [project, name, open, st, loaded]);
  const [focus, setFocus] = useState("project");
  const [editing, setEditing] = useState<string | null>(null);
  const [drop, setDrop] = useState<{ key: string; where: "before" | "after" | "into" } | null>(null);
  const anchor = useRef<string | null>(null);
  const box = useRef<HTMLDivElement>(null);

  // The selected row takes the focus stop (e.g. after selecting from the dock).
  useEffect(() => {
    const r = rows.find((r) => isSelected(selection, r));
    if (r) setFocus(r.key);
  }, [selection]);
  const focusKey = rows.some((r) => r.key === focus) ? focus : "project";
  const focusRow = (key: string) => {
    setFocus(key);
    requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`)?.focus());
  };

  const select = (r: Row, e?: { ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean }) => {
    const s = useProject.getState();
    if (r.kind === "op" && (e?.ctrlKey || e?.metaKey)) {
      const cur = s.selection.kind === "ops" ? s.selection.ids : [];
      const ids = cur.includes(r.opId!) ? cur.filter((x) => x !== r.opId) : [...cur, r.opId!];
      s.select(ids.length ? { kind: "ops", ids } : { kind: "none" });
      anchor.current = r.key;
      return;
    }
    if (r.kind === "op" && e?.shiftKey && anchor.current) {
      const ops = rows.filter((x) => x.kind === "op");
      const a = ops.findIndex((x) => x.key === anchor.current);
      const b = ops.findIndex((x) => x.key === r.key);
      if (a >= 0 && b >= 0) {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        s.select({ kind: "ops", ids: ops.slice(lo, hi + 1).map((x) => x.opId!) });
        return;
      }
    }
    anchor.current = r.key;
    if (r.sel) s.select(r.sel);
  };
  const toggle = (key: string, to?: boolean) =>
    setOpen((o) => {
      const n = new Set(o);
      if (to ?? !n.has(key)) n.add(key);
      else n.delete(key);
      return n;
    });

  /** The selection a menu or key acts on: the row's, or the multi-selection it belongs to. */
  const actOn = (r: Row): Selection | null => {
    const s = useProject.getState().selection;
    if (r.kind === "op" && s.kind === "ops" && s.ids.includes(r.opId!)) return s;
    return r.sel;
  };

  const menu = (r: Row, x: number, y: number) => {
    const p = useProject.getState().project;
    const target = actOn(r);
    if (target && r.kind !== "drawing" && r.kind !== "project") useProject.getState().select(target);
    const setup = r.setup ?? useProject.getState().setupIndex;
    const newOps: MenuEntry = {
      label: "New operation",
      disabled: !p.setups.length,
      title: p.setups.length ? undefined : "Create a setup first",
      submenu: NEW_OP_TYPES.map((t) => {
        const why = cannotAdd(p, t);
        return { label: OP_KINDS[t].title, disabled: !!why, title: why ?? undefined, onSelect: () => newOperation(t, setup, r.opId) };
      }),
    };
    const items: MenuEntry[] = [];
    if (r.kind === "op" && target?.kind === "ops") {
      const ids = target.ids;
      const ops = ids.map((id) => findOp(p, id)?.op).filter((o) => !!o);
      const allOff = ops.every((o) => !o.enabled);
      items.push(
        newOps,
        "separator",
        { label: ids.length > 1 ? `Generate ${ids.length} operations` : "Generate", onSelect: () => generateOps(ids) },
        { label: "Duplicate", shortcut: "Ctrl+D", onSelect: () => duplicateSelected(ids) },
        { label: allOff ? "Unsuppress" : "Suppress", onSelect: () => toggleSuppress(ids) },
        { label: "Rename", shortcut: "F2", disabled: ids.length > 1, onSelect: () => setEditing(r.key) },
        { label: "Delete", shortcut: "Del", onSelect: () => void deleteSelected(target) },
        "separator",
        { label: "Post this setup", onSelect: () => postSetup(setup) },
      );
    } else if (r.kind === "setup") {
      items.push(
        newOps,
        "separator",
        { label: "Generate", onSelect: () => void generate({ setup }) },
        { label: "Post this setup", onSelect: () => postSetup(setup) },
        "separator",
        { label: "Add setup", onSelect: () => addSetupFrom(setup) },
        { label: "Rename", shortcut: "F2", onSelect: () => setEditing(r.key) },
        { label: "Delete", shortcut: "Del", disabled: p.setups.length < 2, onSelect: () => void deleteSelected(r.sel!) },
      );
    } else if (r.kind === "setups") {
      items.push(
        p.setups.length
          ? { label: "Add setup", onSelect: () => addSetupFrom(useProject.getState().setupIndex) }
          : { label: "Create setup…", onSelect: () => useProject.getState().select({ kind: "newsetup" }) },
      );
    } else if (r.kind === "tool") {
      items.push(
        { label: "New tool…", onSelect: () => useProject.getState().select({ kind: "newtool" }) },
        { label: "Store in tool library…", onSelect: () => legacy.toLibrary(r.toolId!) },
        { label: "Rename", shortcut: "F2", onSelect: () => setEditing(r.key) },
        { label: "Delete", shortcut: "Del", onSelect: () => void deleteSelected(r.sel!) },
      );
    } else if (r.kind === "tools") {
      items.push(
        { label: "New tool…", onSelect: () => useProject.getState().select({ kind: "newtool" }) },
        { label: "Tool library…", onSelect: () => legacy.openLibrary() },
      );
    } else if (r.kind === "model") {
      const m = p.models?.find((x) => x.id === r.modelId);
      items.push(
        { label: "Find features…", onSelect: () => m && void openFindFeatures(m.id) },
        { label: "Replace model…", onSelect: () => m && void replaceModelFile(m.id) },
        "separator",
        { label: "Import model…", onSelect: () => void importModel() },
        { label: "Show in view", checked: !!m?.visible, onSelect: () => m && toggleModel(m) },
        "separator",
        { label: "Remove", shortcut: "Del", onSelect: () => void deleteSelected(r.sel!) },
      );
    } else if (r.kind === "models" || r.kind === "drawing") {
      items.push(
        { label: "Import model…", onSelect: () => void importModel() },
        { label: "Import DXF…", onSelect: () => legacy.importDxf() },
        {
          label: "Show drawing",
          checked: !useProject.getState().outlinesHidden,
          disabled: !p.geometry.length,
          onSelect: () => useProject.getState().setOutlinesHidden(!useProject.getState().outlinesHidden),
        },
      );
    } else {
      items.push({ label: "Expand all", onSelect: () => setOpen(new Set(rows.map((x) => x.key).concat(["project", "models", "tools", "setups"], p.setups.map((_, i) => `setup:${i}`)))) });
    }
    openMenu(x, y, items, `${r.label} actions`);
  };

  const onKey = (e: KeyboardEvent) => {
    if (editing) return;
    const i = rows.findIndex((r) => r.key === focusKey);
    const r = rows[i];
    if (!r) return;
    const go = (j: number, extend = false) => {
      const t = rows[Math.max(0, Math.min(rows.length - 1, j))];
      focusRow(t.key);
      if (extend && t.kind === "op") select(t, { shiftKey: true });
    };
    switch (e.key) {
      case "ArrowDown":
        go(i + 1, e.shiftKey);
        break;
      case "ArrowUp":
        go(i - 1, e.shiftKey);
        break;
      case "Home":
        go(0);
        break;
      case "End":
        go(rows.length - 1);
        break;
      case "ArrowRight":
        if (r.children && !open.has(r.key)) toggle(r.key, true);
        else if (r.children) go(i + 1);
        break;
      case "ArrowLeft":
        if (r.children && open.has(r.key)) toggle(r.key, false);
        else if (r.parent) focusRow(r.parent);
        break;
      case "Enter":
      case " ":
        select(r, { ctrlKey: e.ctrlKey || (e.key === " " && e.ctrlKey) });
        break;
      case "F2":
        if (r.kind === "op" || r.kind === "setup" || r.kind === "tool") setEditing(r.key);
        break;
      case "Delete":
        if (r.sel && (r.kind === "op" || r.kind === "setup" || r.kind === "tool")) void deleteSelected(actOn(r)!);
        else if (r.kind === "model") void deleteSelected(r.sel!);
        break;
      case "ContextMenu":
      case "F10": {
        if (e.key === "F10" && !e.shiftKey) return;
        const el = (e.target as HTMLElement).getBoundingClientRect();
        menu(r, el.left + 24, el.bottom);
        break;
      }
      default:
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "d" && r.kind === "op") {
          duplicateSelected(actOn(r)?.kind === "ops" ? (actOn(r) as { ids: number[] }).ids : []);
          break;
        }
        return;
    }
    e.preventDefault();
    e.stopPropagation();
  };

  // -------------------------------------------------------------- drag ----
  const dragIds = (r: Row) => {
    const t = actOn(r);
    return t?.kind === "ops" ? t.ids : [r.opId!];
  };
  const onDragOver = (e: DragEvent, r: Row) => {
    if (!e.dataTransfer.types.includes("application/x-stonepath-ops")) return;
    if (r.kind !== "op" && r.kind !== "setup") return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const where = r.kind === "setup" ? "into" : e.clientY < box.top + box.height / 2 ? "before" : "after";
    if (drop?.key !== r.key || drop.where !== where) setDrop({ key: r.key, where });
  };
  const onDrop = (e: DragEvent, r: Row) => {
    const data = e.dataTransfer.getData("application/x-stonepath-ops");
    setDrop(null);
    if (!data) return;
    e.preventDefault();
    const ids = JSON.parse(data) as number[];
    const p = useProject.getState().project;
    if (r.kind === "setup") return dropOps(ids, r.setup!, p.setups[r.setup!].operations.length);
    const where = drop?.where ?? "before";
    dropOps(ids, r.setup!, r.index! + (where === "after" ? 1 : 0));
  };

  return (
    <div className="sp-tree-wrap">
      <div ref={box} className="ss-tree" role="tree" aria-label="Project" aria-multiselectable="true" onKeyDown={onKey}>
        {rows.map((r) => {
          const sel = isSelected(selection, r);
          const suppressed = r.status === "Suppressed";
          const dropCls = drop?.key === r.key ? ` is-drop-${drop.where}` : "";
          return (
            <div
              role="treeitem"
              key={r.key}
              data-key={r.key}
              className={`ss-tree-row${suppressed ? " is-suppressed" : ""}${dropCls}`}
              style={{ ["--depth" as string]: r.level - 1 }}
              aria-level={r.level}
              aria-selected={sel}
              aria-expanded={r.children ? open.has(r.key) : undefined}
              tabIndex={r.key === focusKey ? 0 : -1}
              title={r.title}
              draggable={r.kind === "op" && editing !== r.key}
              onClick={(e: MouseEvent) => {
                setFocus(r.key);
                select(r, e);
              }}
              onDoubleClick={() => (r.kind === "op" || r.kind === "setup" || r.kind === "tool" ? setEditing(r.key) : r.children && toggle(r.key))}
              onContextMenu={(e) => {
                e.preventDefault();
                setFocus(r.key);
                menu(r, e.clientX, e.clientY);
              }}
              onDragStart={(e) => {
                const ids = dragIds(r);
                e.dataTransfer.setData("application/x-stonepath-ops", JSON.stringify(ids));
                e.dataTransfer.effectAllowed = "move";
              }}
              onDragOver={(e) => onDragOver(e, r)}
              onDragLeave={() => drop?.key === r.key && setDrop(null)}
              onDrop={(e) => onDrop(e, r)}
              onDragEnd={() => setDrop(null)}
            >
              <button
                type="button"
                className="ss-tree-twisty"
                tabIndex={-1}
                aria-hidden="true"
                disabled={!r.children}
                onClick={(e) => {
                  e.stopPropagation();
                  toggle(r.key);
                }}
              >
                {r.children ? (open.has(r.key) ? "▾" : "▸") : ""}
              </button>
              {r.status && <StatusIcon status={r.status} />}
              {editing === r.key ? (
                <RenameInput
                  initial={r.kind === "op" ? (findOp(project, r.opId!)?.op.name ?? "") : r.kind === "tool" ? (project.tools.find((t) => t.id === r.toolId)?.name ?? "") : r.label}
                  label={`New name for ${r.label}`}
                  onDone={(v) => {
                    setEditing(null);
                    focusRow(r.key);
                    if (v !== null && r.sel) rename(r.sel, v);
                  }}
                />
              ) : (
                <span className="ss-tree-name">{r.label}</span>
              )}
              {r.meta && editing !== r.key && <span className="ss-tree-meta">{r.meta}</span>}
              {r.kind === "op" && (
                <EyeButton
                  shown={!hiddenOps.includes(r.opId!)}
                  what={`the toolpaths of ${r.label}`}
                  onToggle={() => useView.getState().setOpPathVisible(r.opId!, hiddenOps.includes(r.opId!))}
                />
              )}
              {r.kind === "model" && (
                <EyeButton
                  shown={!!project.models?.find((m) => m.id === r.modelId)?.visible}
                  what={r.label}
                  onToggle={() => {
                    const m = project.models?.find((x) => x.id === r.modelId);
                    if (m) toggleModel(m);
                  }}
                />
              )}
              {r.kind === "models" && (
                <button
                  type="button"
                  className="sp-eye"
                  tabIndex={-1}
                  aria-pressed={!outlinesHidden}
                  title={outlinesHidden ? "Show the drawing in the view" : "Hide the drawing in the view"}
                  disabled={!project.geometry.length}
                  onClick={(e) => {
                    e.stopPropagation();
                    useProject.getState().setOutlinesHidden(!outlinesHidden);
                  }}
                >
                  <span aria-hidden="true">{outlinesHidden ? "◌" : "◉"}</span>
                  <span className="sp-visually-hidden">{outlinesHidden ? "Hidden" : "Shown"}</span>
                </button>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function toggleModel(m: ModelRef) {
  attempt(() => useProject.getState().exec(`${m.visible ? "Hide" : "Show"} ${m.name}`, (q) => setModelVisible(q, m.id, !m.visible)));
}

function EyeButton(props: { shown: boolean; what: string; onToggle: () => void }) {
  return (
    <button
      type="button"
      className="sp-eye"
      tabIndex={-1}
      aria-pressed={props.shown}
      title={props.shown ? `Hide ${props.what} in the view` : `Show ${props.what} in the view`}
      onClick={(e) => {
        e.stopPropagation();
        props.onToggle();
      }}
    >
      <span aria-hidden="true">{props.shown ? "◉" : "◌"}</span>
      <span className="sp-visually-hidden">{props.shown ? "Shown" : "Hidden"}</span>
    </button>
  );
}

function RenameInput(props: { initial: string; label: string; onDone: (v: string | null) => void }) {
  const [v, setV] = useState(props.initial);
  const done = useRef(false);
  const finish = (x: string | null) => {
    if (done.current) return;
    done.current = true;
    props.onDone(x !== null && x.trim() && x.trim() !== props.initial ? x : null);
  };
  return (
    <input
      className="ss-input sp-rename"
      aria-label={props.label}
      value={v}
      autoFocus
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setV(e.target.value)}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(v);
        else if (e.key === "Escape") finish(null);
      }}
      onBlur={() => finish(v)}
    />
  );
}
