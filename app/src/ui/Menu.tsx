// Context and drop-down menus (ARIA menu pattern, `ss-menu`). `openMenu()`
// shows one at a point; <MenuHost/> renders it, once, at the shell root.
// Keyboard: Up/Down move, Home/End, Right opens a submenu, Left / Escape
// close, Enter / Space choose. Focus returns to where it was.

import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { create } from "zustand";

export interface MenuItem {
  label: string;
  onSelect?: () => void;
  disabled?: boolean;
  /** Shown at the right, e.g. "Ctrl+Z". */
  shortcut?: string;
  /** A checkable item (menuitemcheckbox). */
  checked?: boolean;
  submenu?: MenuItem[];
  /** Why it is disabled (tooltip). */
  title?: string;
}
export type MenuEntry = MenuItem | "separator";

interface OpenMenu {
  x: number;
  y: number;
  items: MenuEntry[];
  label: string;
  back: HTMLElement | null;
}

const useMenu = create<{ open: OpenMenu | null }>(() => ({ open: null }));

export function openMenu(x: number, y: number, items: MenuEntry[], label: string) {
  useMenu.setState({ open: { x, y, items, label, back: document.activeElement as HTMLElement | null } });
}

/** Open below `el` (a menu button). */
export function openMenuAt(el: HTMLElement, items: MenuEntry[], label: string) {
  const r = el.getBoundingClientRect();
  openMenu(r.left, r.bottom + 4, items, label);
}

export function closeMenu() {
  const o = useMenu.getState().open;
  useMenu.setState({ open: null });
  o?.back?.focus?.();
}

export function MenuHost() {
  const open = useMenu((s) => s.open);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!(e.target as HTMLElement).closest?.(".ss-menu")) closeMenu();
    };
    const blur = () => closeMenu();
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("blur", blur);
    };
  }, [open]);
  if (!open) return null;
  return <MenuList key={`${open.x},${open.y}`} items={open.items} x={open.x} y={open.y} label={open.label} onClose={closeMenu} />;
}

function MenuList(props: {
  items: MenuEntry[];
  x: number;
  y: number;
  label: string;
  onClose: () => void;
  /** Close only this submenu (Left arrow). */
  onBack?: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [sub, setSub] = useState<{ index: number; x: number; y: number } | null>(null);
  const [pos, setPos] = useState({ x: props.x, y: props.y });
  // Keep the menu inside the window, then focus its first item.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const x = Math.max(4, Math.min(props.x, window.innerWidth - r.width - 4));
    const y = Math.max(4, Math.min(props.y, window.innerHeight - r.height - 4));
    setPos({ x, y });
    items()[0]?.focus();
  }, []);
  const items = () => Array.from(ref.current?.querySelectorAll<HTMLButtonElement>(":scope > button:not(:disabled)") ?? []);
  const openSub = (i: number, el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    setSub({ index: i, x: r.right - 2, y: r.top - 4 });
  };
  const onKey = (e: KeyboardEvent) => {
    const list = items();
    const at = list.indexOf(document.activeElement as HTMLButtonElement);
    const go = (i: number) => list[(i + list.length) % list.length]?.focus();
    switch (e.key) {
      case "ArrowDown":
        go(at + 1);
        break;
      case "ArrowUp":
        go(at - 1);
        break;
      case "Home":
        go(0);
        break;
      case "End":
        go(list.length - 1);
        break;
      case "ArrowRight": {
        const el = list[at];
        const i = el ? Number(el.dataset.index) : -1;
        const it = props.items[i];
        if (it && it !== "separator" && it.submenu) openSub(i, el);
        break;
      }
      case "ArrowLeft":
        if (props.onBack) props.onBack();
        break;
      case "Escape":
        if (props.onBack) props.onBack();
        else props.onClose();
        break;
      case "Tab":
        props.onClose();
        break;
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
  };
  return (
    <>
      <div
        ref={ref}
        className="ss-menu sp-menu-float"
        role="menu"
        aria-label={props.label}
        style={{ left: pos.x, top: pos.y }}
        onKeyDown={onKey}
      >
        {props.items.map((it, i) =>
          it === "separator" ? (
            <div key={i} role="separator" />
          ) : (
            <button
              key={i}
              type="button"
              role={it.checked !== undefined ? "menuitemcheckbox" : "menuitem"}
              aria-checked={it.checked}
              aria-haspopup={it.submenu ? "menu" : undefined}
              aria-expanded={it.submenu ? sub?.index === i : undefined}
              tabIndex={-1}
              disabled={it.disabled}
              title={it.title}
              data-index={i}
              onPointerEnter={(e) => (it.submenu ? openSub(i, e.currentTarget) : setSub(null))}
              onClick={(e) => {
                if (it.submenu) return openSub(i, e.currentTarget);
                props.onClose();
                it.onSelect?.();
              }}
            >
              {it.checked !== undefined && <span className="sp-menu-check">{it.checked ? "✓" : ""}</span>}
              {it.label}
              {it.shortcut && <span className="ss-menu-key">{it.shortcut}</span>}
              {it.submenu && <span className="ss-menu-key" aria-hidden="true">▸</span>}
            </button>
          ),
        )}
      </div>
      {sub && (() => {
        const it = props.items[sub.index];
        if (it === "separator" || !it?.submenu) return null;
        return (
          <MenuList
            key={sub.index}
            items={it.submenu}
            x={sub.x}
            y={sub.y}
            label={it.label}
            onClose={props.onClose}
            onBack={() => {
              setSub(null);
              (ref.current?.querySelector(`[data-index="${sub.index}"]`) as HTMLElement | null)?.focus();
            }}
          />
        );
      })()}
    </>
  );
}
