// The posted program, line by line (design system GcodeView). Virtualised:
// only the rows in view are in the DOM, so 100k+ line files scroll smoothly.

import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useMemo, useRef } from "react";

/** Row height: the `code` style's line height. */
export const GCODE_ROW = 20;

/** Lines of a program, without the empty string after a final newline. */
export function gcodeLines(text: string): string[] {
  const lines = text.split(/\r?\n/);
  if (lines.length && lines[lines.length - 1] === "") lines.pop();
  return lines;
}

export function GcodeView(props: {
  text: string;
  /** 0-based line to mark (brand-soft + brand bar) and keep in view. */
  activeLine?: number | null;
  /** Lines before this index are shown as done (ink-muted). */
  doneBefore?: number;
  label?: string;
  /** Lines can be selected (click, or Up/Down when focused): a listbox. */
  onSelectLine?: (line: number) => void;
}) {
  const lines = useMemo(() => gcodeLines(props.text), [props.text]);
  const scroller = useRef<HTMLDivElement>(null);
  const v = useVirtualizer({
    count: lines.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => GCODE_ROW,
    overscan: 20,
  });
  const active = props.activeLine ?? null;
  useEffect(() => {
    if (active !== null && active < lines.length) v.scrollToIndex(active, { align: "auto" });
  }, [active, lines.length, v]);
  const digits = String(lines.length).length;
  const pick = props.onSelectLine;
  const rowId = (i: number) => `${props.label ?? "gcode"}-line-${i}`.replace(/\W+/g, "-");

  return (
    <div
      ref={scroller}
      className="ss-code sp-code-scroll"
      role="listbox"
      aria-label={props.label ?? "G-code"}
      aria-activedescendant={pick && active !== null ? rowId(active) : undefined}
      tabIndex={0}
      onKeyDown={(e) => {
        if (!pick) return;
        const at = active ?? -1;
        const to =
          e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? lines.length - 1 : null;
        if (to === null) return;
        e.preventDefault();
        pick(Math.max(0, Math.min(lines.length - 1, to)));
      }}
      style={{ ["--sp-code-num" as string]: `${Math.max(3, digits) + 2}ch` }}
    >
      <div style={{ height: v.getTotalSize(), position: "relative" }}>
        {v.getVirtualItems().map((row) => (
          <div
            role="option"
            onClick={pick ? () => pick(row.index) : undefined}
            id={rowId(row.index)}
            aria-selected={pick ? row.index === active : undefined}
            key={row.index}
            className={
              "ss-code-line" +
              (row.index === active ? " is-active" : "") +
              (props.doneBefore !== undefined && row.index < props.doneBefore ? " is-done" : "")
            }
            style={{ position: "absolute", top: 0, left: 0, right: 0, height: GCODE_ROW, transform: `translateY(${row.start}px)` }}
          >
            <span>{row.index + 1}</span>
            <span>{lines[row.index]}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
