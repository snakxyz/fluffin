import { useEffect, useRef } from "react";
import { cx } from "./ui";

/** One highlight that glides between the `data-glide` rows of its parent instead of each row lighting up by itself. */
export function Glide({ className }: { className?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const el = ref.current!, box = el.parentElement!;
    let at: HTMLElement | null = null;
    const over = (e: Event) => {
      const t = (e.target as Element).closest<HTMLElement>("[data-glide]");
      if (!t || t === at || !box.contains(t)) return;
      const [a, b] = [box.getBoundingClientRect(), t.getBoundingClientRect()];
      // Coming in from outside it appears in place; from another row it slides over.
      el.style.transitionProperty = at ? "transform,opacity" : "opacity";
      el.style.transform = `translate3d(${b.left - a.left}px, ${b.top - a.top}px, 0)`;
      el.style.width = `${b.width}px`;
      el.style.height = `${b.height}px`;
      el.style.opacity = "1";
      at = t;
    };
    const out = () => { at = null; el.style.opacity = "0"; };
    box.addEventListener("pointerover", over);
    box.addEventListener("pointerleave", out);
    return () => { box.removeEventListener("pointerover", over); box.removeEventListener("pointerleave", out); };
  }, []);
  return <span ref={ref} aria-hidden className={cx("pointer-events-none absolute top-0 left-0 rounded-lg bg-raised/60 opacity-0 duration-200 ease-(--ease)", className)} />;
}
