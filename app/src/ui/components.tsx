// Thin React wrappers over the StoneSender design system's CSS components
// (theme/stonesender/components/bundle.css, class prefix `ss-`) and the
// StonePath additions in theme/stonepath.css. They add semantics (real
// buttons, aria state) and nothing visual of their own.

import type { ButtonHTMLAttributes, HTMLAttributes, ReactNode } from "react";

const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

// ----------------------------------------------------------------- Button ----

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** Primary: the one main action of a panel (brand fill). */
  primary?: boolean;
}

/** A command. Labels are verbs in sentence case ("Import model…"). */
export function Button({ primary, className, type = "button", ...rest }: ButtonProps) {
  return <button type={type} className={cx("ss-btn", primary && "ss-btn-primary", className)} {...rest} />;
}

// ------------------------------------------------------------ StatusBadge ----

export type Status = "run" | "hold" | "alarm" | "idle" | "offline";

/** A state: always a dot and a word, never colour alone. */
export function StatusBadge({ status, children, title }: { status: Status; children: ReactNode; title?: string }) {
  const cls = status === "idle" ? "" : `ss-status-${status}`;
  return (
    <span className={cx("ss-status", cls)} title={title}>
      {children}
    </span>
  );
}

// -------------------------------------------------------------------- Seg ----

export interface SegOption<T extends string> {
  value: T;
  label: string;
  title?: string;
}

/** Segmented control: one pressed button out of a few. */
export function Seg<T extends string>(props: {
  options: SegOption<T>[];
  value: T;
  onChange: (v: T) => void;
  label: string;
  className?: string;
}) {
  return (
    <div className={cx("ss-seg", props.className)} role="group" aria-label={props.label}>
      {props.options.map((o) => (
        <button
          key={o.value}
          type="button"
          aria-pressed={o.value === props.value}
          title={o.title}
          onClick={() => props.onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ Label ----

/** Uppercase panel heading text (`label` style, ink-muted). */
export function Label({ children, as = "span", id }: { children: ReactNode; as?: "span" | "h2" | "h3"; id?: string }) {
  const Tag = as;
  return (
    <Tag className="ss-label" id={id}>
      {children}
    </Tag>
  );
}

// ------------------------------------------------------------------ Panel ----

export interface PanelProps extends Omit<HTMLAttributes<HTMLElement>, "title"> {
  title?: ReactNode;
  /** Buttons at the right of the title row. */
  actions?: ReactNode;
}

/** A raised panel with an optional label heading. */
export function Panel({ title, actions, className, children, ...rest }: PanelProps) {
  return (
    <section className={cx("ss-panel", className)} {...rest}>
      {(title || actions) && (
        <header className="sp-panel-head">
          {title && <Label as="h2">{title}</Label>}
          {actions && <div className="sp-panel-actions">{actions}</div>}
        </header>
      )}
      {children}
    </section>
  );
}

// ----------------------------------------------------------------- AppBar ----

/** The StoneSender mark, drawn with currentColor so it follows the theme
 *  (geometry from theme/stonesender/assets/Logos/stonesender-mark-*.svg). */
export function Mark({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-hidden="true" className="sp-mark">
      <rect x="4" y="4" width="56" height="56" rx="18" fill="none" stroke="currentColor" strokeWidth="4.5" />
      <g transform="translate(7.7 8.4) scale(0.76)">
        <rect x="27" y="4" width="10" height="16" rx="2" fill="currentColor" />
        <rect x="28" y="22" width="8" height="12" fill="currentColor" />
        <path d="M28 27 L36 23 M28 32 L36 28" stroke="var(--surface-raised)" strokeWidth="1.6" />
        <polygon points="28,34 36,34 32,39" fill="currentColor" />
        <path
          d="M10 50 C10 43 20 41 32 41 C46 41 54 44 54 50 C54 56 46 58 32 58 C18 58 10 56 10 50 Z"
          fill="var(--brand)"
        />
        <polygon points="17,35 22,33 21,38" fill="var(--brand)" />
        <polygon points="43,32 48,35 43,37" fill="var(--brand)" />
        <polygon points="13,41 16,39 16,42" fill="var(--brand)" />
      </g>
    </svg>
  );
}

/** Mark + wordmark: "Stone" in mark-ink, "Path" in brand-text (decision D47). */
export function Lockup() {
  return (
    <div className="ss-brand">
      <Mark />
      <span>
        Stone<b>Path</b>
      </span>
    </div>
  );
}

/** Top bar of the window. Children go left to right; use <Spacer/> to push
 *  the rest to the right. */
export function AppBar({ children, label = "Application" }: { children: ReactNode; label?: string }) {
  return (
    <header className="ss-appbar" aria-label={label}>
      {children}
    </header>
  );
}

export function Spacer() {
  return <div className="ss-spacer" />;
}

// ----------------------------------------------------------------- Field ----

/** A labelled input with its unit and an inline error (stonepath.css). */
export function Field(props: {
  label: string;
  unit?: string;
  value: string;
  onChange: (v: string) => void;
  error?: string | null;
  hint?: string;
  id: string;
}) {
  const err = props.error ? `${props.id}-err` : undefined;
  return (
    <div className={cx("ss-field", props.error && "is-invalid")}>
      <label htmlFor={props.id}>{props.label}</label>
      <div className="ss-field-control">
        <input
          id={props.id}
          className="ss-input"
          inputMode="decimal"
          value={props.value}
          aria-invalid={!!props.error}
          aria-describedby={err}
          onChange={(e) => props.onChange(e.target.value)}
        />
        {props.unit && <span className="ss-field-unit">{props.unit}</span>}
      </div>
      {props.error ? (
        <span className="ss-field-error" id={err}>
          {props.error}
        </span>
      ) : props.hint ? (
        <span className="ss-field-hint">{props.hint}</span>
      ) : null}
    </div>
  );
}

// ------------------------------------------------------------------ Chip ----

/** One selected thing (a face, an edge, a hole) with a remove button. A
 *  problem chip says so in words ("Missing:") as well as colour. */
export function Chip(props: { children: ReactNode; onRemove?: () => void; removeLabel?: string; problem?: string }) {
  return (
    <span className={cx("ss-chip", props.problem && "is-problem")} title={props.problem}>
      {props.problem && <span className="ss-chip-flag">Missing:</span>}
      <span className="ss-chip-text">{props.children}</span>
      {props.onRemove && (
        <button type="button" className="ss-chip-x" aria-label={props.removeLabel ?? "Remove"} title={props.removeLabel ?? "Remove"} onClick={props.onRemove}>
          ×
        </button>
      )}
    </span>
  );
}

// ------------------------------------------------------------------ Tabs ----

export interface Tab<T extends string> {
  value: T;
  label: ReactNode;
}

/** ARIA tabs: arrow keys move between tabs. The panel is the caller's, with
 *  id `${id}-panel` and aria-labelledby the active tab (`${id}-${value}`). */
export function Tabs<T extends string>(props: {
  id: string;
  tabs: Tab<T>[];
  value: T;
  onChange: (v: T) => void;
  label: string;
  className?: string;
}) {
  const move = (i: number) => {
    const t = props.tabs[(i + props.tabs.length) % props.tabs.length];
    props.onChange(t.value);
    document.getElementById(`${props.id}-${t.value}`)?.focus();
  };
  return (
    <div className={cx("ss-tabs", props.className)} role="tablist" aria-label={props.label}>
      {props.tabs.map((t, i) => {
        const on = t.value === props.value;
        return (
          <button
            key={t.value}
            id={`${props.id}-${t.value}`}
            type="button"
            role="tab"
            aria-selected={on}
            aria-controls={`${props.id}-panel`}
            tabIndex={on ? 0 : -1}
            onClick={() => props.onChange(t.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowRight") move(i + 1);
              else if (e.key === "ArrowLeft") move(i - 1);
              else if (e.key === "Home") move(0);
              else if (e.key === "End") move(props.tabs.length - 1);
              else return;
              e.preventDefault();
            }}
          >
            {t.label}
          </button>
        );
      })}
    </div>
  );
}
