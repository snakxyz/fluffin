import { Check, ChevronDown } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "./ui";

export interface Option<V extends string> { value: V; label: string; hint?: ReactNode }

/** A menu that looks and moves like the rest of the app, with the keyboard behaviour of a native one. */
export function Select<V extends string>({ label, value, options, onChange, className, disabled, active, children }: { label: string; value: V; options: Option<V>[]; onChange: (v: V) => void; className?: string; disabled?: boolean; active?: boolean; children?: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const [box, setBox] = useState<{ left: number; top?: number; bottom?: number; width: number; max: number } | null>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const typed = useRef({ text: "", at: 0 });
  const id = useId();
  const current = options.find((o) => o.value === value);

  const show = () => {
    const r = btn.current!.getBoundingClientRect();
    const below = innerHeight - r.bottom - 14;
    const up = below < 220 && r.top > below;
    setBox({ left: Math.min(r.left, innerWidth - Math.max(r.width, 180) - 10), ...(up ? { bottom: innerHeight - r.top + 5 } : { top: r.bottom + 5 }), width: r.width, max: Math.min(340, up ? r.top - 14 : below) });
    setAt(Math.max(0, options.findIndex((o) => o.value === value)));
    setOpen(true);
  };
  const pick = (i: number) => {
    const o = options[i];
    setOpen(false);
    if (o && o.value !== value) onChange(o.value);
  };
  useLayoutEffect(() => {
    if (open) list.current?.children[at]?.scrollIntoView({ block: "nearest" });
  }, [open, at]);
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => !(e.target instanceof Node && (btn.current?.contains(e.target) || list.current?.contains(e.target))) && setOpen(false);
    addEventListener("pointerdown", away, true);
    addEventListener("scroll", away, true);
    addEventListener("resize", away);
    return () => { removeEventListener("pointerdown", away, true); removeEventListener("scroll", away, true); removeEventListener("resize", away); };
  }, [open]);
  const key = (e: React.KeyboardEvent) => {
    const move = (n: number) => { e.preventDefault(); setAt(Math.min(options.length - 1, Math.max(0, n))); };
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) { e.preventDefault(); show(); }
      return;
    }
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); setOpen(false); }
    else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); pick(at); }
    else if (e.key === "Tab") setOpen(false);
    else if (e.key === "ArrowDown") move(at + 1);
    else if (e.key === "ArrowUp") move(at - 1);
    else if (e.key === "Home") move(0);
    else if (e.key === "End") move(options.length - 1);
    else if (e.key.length === 1) {
      const now = Date.now();
      typed.current = { text: (now - typed.current.at < 700 ? typed.current.text : "") + e.key.toLowerCase(), at: now };
      const i = options.findIndex((o) => o.label.toLowerCase().startsWith(typed.current.text));
      if (i >= 0) move(i);
    }
  };
  return (
    <>
      <button ref={btn} type="button" role="combobox" aria-label={label} aria-haspopup="listbox" aria-expanded={open} aria-controls={open ? id : undefined} aria-activedescendant={open ? `${id}-${at}` : undefined} disabled={disabled} onClick={() => (open ? setOpen(false) : show())} onKeyDown={key}
        className={cx("group inline-flex h-8 min-w-0 items-center gap-1.5 rounded-md border bg-panel pr-2 pl-2.5 text-left text-sm transition-colors hover:border-faint/60 disabled:opacity-50", active ? "border-accent/60 text-text" : open ? "border-faint/60" : "border-line", className)}>
        <span className="min-w-0 flex-1 truncate">{children ?? current?.label ?? ""}</span>
        <ChevronDown size={14} className={cx("shrink-0 text-faint transition-transform duration-200", open && "rotate-180")} />
      </button>
      {createPortal(
        <AnimatePresence>
          {open && box && (
            <motion.ul ref={list} id={id} role="listbox" aria-label={label} initial={{ opacity: 0, transform: `translateY(${box.top != null ? -4 : 4}px) scale(0.985)` }} animate={{ opacity: 1, transform: "translateY(0px) scale(1)" }} exit={{ opacity: 0, transition: { duration: 0.08 } }} transition={{ duration: 0.15, ease: [0.22, 0.8, 0.24, 1] }}
              style={{ left: box.left, top: box.top, bottom: box.bottom, minWidth: Math.max(box.width, 180), maxHeight: box.max, transformOrigin: box.top != null ? "top left" : "bottom left" }} className="lift fixed z-60 max-w-96 overflow-y-auto rounded-lg border border-line bg-panel p-1 text-sm">
              {options.map((o, i) => (
                <li key={o.value} id={`${id}-${i}`} role="option" aria-selected={o.value === value} onPointerMove={() => setAt(i)} onClick={() => pick(i)} className={cx("flex min-h-8 items-center gap-2.5 rounded px-2 py-1", i === at && "bg-raised")}>
                  <Check size={14} className={cx("shrink-0 text-accent", o.value !== value && "invisible")} />
                  <span className="min-w-0 flex-1 truncate">{o.label}</span>
                  {o.hint && <span className="tnum shrink-0 text-xs text-faint">{o.hint}</span>}
                </li>
              ))}
            </motion.ul>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}
