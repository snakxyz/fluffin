import { AnimatePresence, motion } from "motion/react";
import { Check, Info, TriangleAlert, X } from "lucide-react";
import { useEffect, useId, useLayoutEffect, useRef, type ButtonHTMLAttributes, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { LEVEL } from "../lib/format";
import { still } from "../lib/paint";
import { Glyph } from "./brand";
import { dismissToast, useStore } from "../lib/store";
import type { Level } from "../lib/types";

export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

type Variant = "primary" | "secondary" | "ghost" | "danger";
const LOOK: Record<Variant, string> = {
  primary: "bg-text text-bg hover:opacity-88",
  secondary: "bg-raised hover:bg-line",
  ghost: "text-muted hover:bg-raised hover:text-text",
  danger: "bg-bad/12 text-bad hover:bg-bad/20",
};
export function Button({ variant = "secondary", busy, className, children, disabled, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; busy?: boolean }) {
  return (
    <button type="button" disabled={disabled || busy} aria-busy={busy || undefined} className={cx("inline-flex h-9 shrink-0 items-center justify-center gap-2 rounded-lg px-3.5 text-sm font-medium whitespace-nowrap transition-[background-color,color,transform,opacity] active:scale-[0.95] active:duration-50 disabled:pointer-events-none disabled:opacity-45", LOOK[variant], className)} {...p}>
      {busy && <Spinner />}
      {children}
    </button>
  );
}
export function IconButton({ label, className, children, active, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; active?: boolean }) {
  return (
    <button type="button" aria-label={label} data-tip={label} aria-pressed={active} className={cx("inline-flex size-9 shrink-0 items-center justify-center rounded-lg transition-[background-color,color,transform] hover:bg-raised hover:text-text active:scale-[0.92] active:duration-50 disabled:pointer-events-none disabled:opacity-40", active ? "bg-raised text-text" : "text-muted", className)} {...p}>
      {children}
    </button>
  );
}
export const Spinner = ({ className }: { className?: string }) => <span aria-hidden className={cx("size-3.5 animate-spin rounded-full border-2 border-current border-r-transparent", className)} />;

export function LevelBadge({ level }: { level: Level }) {
  const l = LEVEL[level];
  return (
    <span className="inline-flex shrink-0 items-center gap-1.5 text-xs font-medium whitespace-nowrap">
      <span className={cx("size-2 rounded-full bg-current", l.color)} aria-hidden />
      {l.label}
    </span>
  );
}
export const Tag = ({ children, title }: { children: ReactNode; title?: string }) => (
  <span data-tip={title} className="inline-flex items-center rounded bg-raised px-1.5 text-xs leading-5 whitespace-nowrap text-muted">
    {children}
  </span>
);

/** A part of a page: a heading on a rule, then its content. No box around it. */
export function Panel({ title, action, children, className }: { title?: ReactNode; action?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={cx("min-w-0", className)}>
      {title && (
        <header className="flex min-h-12 items-center justify-between gap-3 border-b border-line pb-2">
          <h2 className="text-lg font-semibold tracking-tight">{title}</h2>
          {action}
        </header>
      )}
      {children}
    </section>
  );
}
/** The top of a page. */
export function Title({ children, sub, action }: { children: ReactNode; sub?: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-4">
      <div className="min-w-0"><h1 className="display text-3xl">{children}</h1>{sub && <div className="mt-2.5 text-muted">{sub}</div>}</div>
      {action && <div className="flex flex-wrap items-center gap-2">{action}</div>}
    </div>
  );
}
export function Empty({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="appear flex flex-col items-start py-8">
      <Glyph seed="rest" size={36} quiet />
      <p className="mt-3 text-lg font-semibold tracking-tight">{title}</p>
      {children && <p className="mt-1 max-w-lg text-muted">{children}</p>}
      {action && <div className="mt-5 flex gap-2">{action}</div>}
    </div>
  );
}
export const Skeleton = ({ className }: { className?: string }) => <div className={cx("skeleton rounded-lg", className)} />;

/** A number whose digits roll into place, for the few figures a page is about. */
export function Roll({ children: text, className }: { children: string; className?: string }) {
  const chars = [...text];
  return (
    <span className={cx("tnum", className)}>
      <span className="sr-only">{text}</span>
      {/* Keyed from the end, so units stay units when a number gets longer. */}
      <span aria-hidden className="roll">{chars.map((c, i) => (/\d/.test(c) ? <i key={chars.length - i} data-d="" style={{ "--n": c } as CSSProperties} /> : <i key={chars.length - i} style={{ "--n": 0 } as CSSProperties}>{c}</i>))}</span>
    </span>
  );
}
/** A number that counts to its new value, written straight to the page so React does not re-render. */
export function Num({ value, format }: { value: number; format: (v: number) => string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const at = useRef(value);
  const fmt = useRef(format);
  fmt.current = format;
  useLayoutEffect(() => {
    const el = ref.current!;
    const from = at.current, t0 = performance.now();
    if (from === value || still()) {
      at.current = value;
      el.textContent = fmt.current(value);
      return;
    }
    let id = 0;
    const step = (now: number) => {
      const t = Math.min(1, Math.max(0, (now - t0) / 420));
      at.current = from + (value - from) * (1 - (1 - t) ** 3);
      const text = fmt.current(at.current);
      if (el.textContent !== text) el.textContent = text;
      if (t < 1) id = requestAnimationFrame(step);
    };
    id = requestAnimationFrame(step);
    return () => cancelAnimationFrame(id);
  }, [value]);
  return <span ref={ref} className="tnum">{format(at.current)}</span>;
}

export function Notice({ tone = "info", children, action }: { tone?: "info" | "warn" | "bad" | "good"; children: ReactNode; action?: ReactNode }) {
  const Icon = tone === "good" ? Check : tone === "info" ? Info : TriangleAlert;
  const color = { info: "text-muted", warn: "text-limited", bad: "text-bad", good: "text-great" }[tone];
  return (
    <div role={tone === "bad" ? "alert" : "note"} className="flex items-start gap-2.5 rounded-lg bg-panel px-4 py-3 text-sm">
      <Icon size={16} className={cx("mt-0.5 shrink-0", color)} aria-hidden />
      <div className="selectable min-w-0 flex-1">{children}</div>
      {action}
    </div>
  );
}

export function Toggle({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button type="button" role="switch" aria-checked={checked} aria-label={label} disabled={disabled} onClick={() => onChange(!checked)} className={cx("relative h-5 w-9 shrink-0 rounded-full border transition-colors disabled:opacity-40", checked ? "border-text bg-text" : "border-faint/70 bg-transparent hover:border-text")}>
      <span className={cx("absolute top-1/2 left-0.5 size-3.5 -translate-y-1/2 rounded-full transition-transform duration-420 ease-(--spring)", checked ? "translate-x-4 bg-bg" : "bg-muted")} />
    </button>
  );
}
export function Segmented<V extends string>({ value, options, onChange, label }: { value: V; options: [V, string][]; onChange: (v: V) => void; label: string }) {
  const id = useId();
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-lg bg-raised/60 p-0.5">
      {options.map(([v, l]) => (
        <button key={v} type="button" role="radio" aria-checked={v === value} onClick={() => onChange(v)} className={cx("relative h-8 rounded-md px-3.5 text-sm transition-colors", v === value ? "text-bg" : "text-muted hover:text-text")}>
          {v === value && <motion.span layoutId={id} transition={{ type: "spring", duration: 0.42, bounce: 0.18 }} className="absolute inset-0 rounded-md bg-text" />}
          <span className="relative">{l}</span>
        </button>
      ))}
    </div>
  );
}

function useTrap(open: boolean, onClose: () => void) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    if (!open) return;
    const before = document.activeElement as HTMLElement | null;
    const el = ref.current;
    (el?.querySelector<HTMLElement>("[data-autofocus]") ?? el)?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        close.current();
      }
      if (e.key !== "Tab" || !el) return;
      const f = [...el.querySelectorAll<HTMLElement>("button:not(:disabled),input,select,textarea,a[href],[tabindex='0']")].filter((x) => x.offsetParent);
      const [first, last] = [f[0], f[f.length - 1]];
      if (first && last && (e.shiftKey ? document.activeElement === first : document.activeElement === last)) {
        e.preventDefault();
        (e.shiftKey ? last : first).focus();
      }
    };
    el?.addEventListener("keydown", key);
    return () => {
      el?.removeEventListener("keydown", key);
      before?.focus?.();
    };
  }, [open]);
  return ref;
}

export function Modal({ open, onClose, title, children, footer, width = "max-w-lg", side }: { open: boolean; onClose: () => void; title: ReactNode; children: ReactNode; footer?: ReactNode; width?: string; side?: boolean }) {
  const ref = useTrap(open, onClose);
  const id = useId();
  return createPortal(
    <AnimatePresence>
      {open && (
        <div className={cx("pointer-events-none fixed inset-0 z-40 flex", side ? "justify-end" : "items-center justify-center p-6")}>
          <motion.div className="pointer-events-auto absolute inset-0 bg-[#0009]" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, pointerEvents: "none" }} transition={{ duration: 0.15 }} onClick={onClose} />
          <motion.div
            ref={ref}
            role="dialog"
            aria-modal="true"
            aria-labelledby={id}
            tabIndex={-1}
            initial={{ transform: side ? "translateX(120px)" : "translateY(18px) scale(0.95)", opacity: 0 }}
            animate={{ transform: side ? "translateX(0px)" : "translateY(0px) scale(1)", opacity: 1 }}
            exit={{ transform: side ? "translateX(40px)" : "translateY(4px) scale(0.99)", opacity: 0, pointerEvents: "none", transition: { duration: 0.13 } }}
            transition={{ type: "spring", duration: side ? 0.46 : 0.4, bounce: side ? 0 : 0.2 }}
            className={cx("lift pointer-events-auto relative flex max-h-full w-full flex-col bg-panel outline-none", side ? "h-full" : "rounded-xl", width)}
          >
            <header className="flex items-start justify-between gap-4 pt-6 pr-4 pb-3 pl-7">
              <h2 id={id} className="display min-w-0 text-2xl">
                {title}
              </h2>
              <IconButton label="Close" onClick={onClose}>
                <X size={16} />
              </IconButton>
            </header>
            <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
            {footer && <footer className="flex items-center justify-end gap-2 px-7 pt-3 pb-6">{footer}</footer>}
          </motion.div>
        </div>
      )}
    </AnimatePresence>,
    document.body,
  );
}
export function Confirm({ open, title, children, action, danger, busy, onConfirm, onClose }: { open: boolean; title: string; children: ReactNode; action: string; danger?: boolean; busy?: boolean; onConfirm: () => void; onClose: () => void }) {
  return (
    <Modal open={open} onClose={onClose} title={title} width="max-w-md" footer={
      <>
        <Button onClick={onClose} data-autofocus>Cancel</Button>
        <Button variant={danger ? "danger" : "primary"} busy={busy} onClick={onConfirm}>{action}</Button>
      </>
    }>
      <div className="px-7 py-2 text-muted">{children}</div>
    </Modal>
  );
}

export function Toasts() {
  const toasts = useStore((s) => s.toasts);
  return (
    <div role="status" aria-live="polite" className="pointer-events-none fixed bottom-5 left-6 z-50 flex w-96 flex-col gap-2">
      <AnimatePresence>
        {toasts.map((t) => (
          <motion.div key={t.id} layout initial={{ opacity: 0, transform: "translateY(24px) scale(0.94)" }} animate={{ opacity: 1, transform: "translateY(0px) scale(1)" }} exit={{ opacity: 0, transform: "translateY(4px) scale(0.98)", transition: { duration: 0.12 } }} transition={{ type: "spring", duration: 0.45, bounce: 0.25 }} className="lift pointer-events-auto flex items-start gap-2.5 rounded-lg bg-raised py-3 pr-2.5 pl-4 text-sm">
            <span className={cx("mt-1.5 size-2 shrink-0 rounded-full", { info: "bg-muted", good: "bg-great", bad: "bg-bad" }[t.tone])} />
            <p className="selectable min-w-0 flex-1 break-words">{t.text}</p>
            <button type="button" aria-label="Dismiss" onClick={() => dismissToast(t.id)} className="p-0.5 text-faint hover:text-text">
              <X size={14} />
            </button>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}
export const Bar = ({ value, label, tone = "bg-accent" }: { value: number; label: string; tone?: string }) => (
  <div role="progressbar" aria-label={label} aria-valuenow={Math.round(value)} aria-valuemin={0} aria-valuemax={100} className="ticks h-3 overflow-hidden bg-cell">
    <div className={cx("h-full origin-left transition-transform duration-500 ease-linear", tone)} style={{ transform: `scaleX(${Math.min(100, Math.max(0, value)) / 100})` }} />
  </div>
);
