import { useEffect, useRef } from "react";

/** One tooltip for the whole window, driven by `data-tip`. Moving between targets shows the next at once. */
export function Tooltips() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = ref.current!;
    let timer = 0, watch = 0, warm = 0, target: HTMLElement | null = null;
    const hide = () => {
      clearTimeout(timer);
      clearInterval(watch);
      if (el.style.opacity === "1") warm = performance.now();
      el.style.opacity = "0";
      target = null;
    };
    const show = (t: HTMLElement) => {
      const text = t.dataset.tip;
      if (!text || !t.isConnected) return;
      el.textContent = text;
      const r = t.getBoundingClientRect(), b = el.getBoundingClientRect();
      const x = Math.min(innerWidth - b.width - 8, Math.max(8, r.left + r.width / 2 - b.width / 2));
      const y = r.bottom + b.height + 12 > innerHeight ? r.top - b.height - 6 : r.bottom + 6;
      el.style.transform = `translate3d(${Math.round(x)}px, ${Math.round(y)}px, 0)`;
      el.style.opacity = "1";
      // The button may vanish or change its meaning under the pointer.
      watch = window.setInterval(() => { if (!t.isConnected || t.dataset.tip !== text) hide(); }, 150);
    };
    const over = (e: Event) => {
      const t = (e.target as Element).closest?.<HTMLElement>("[data-tip]") ?? null;
      if (t === target) return;
      hide();
      if (!t) return;
      target = t;
      timer = window.setTimeout(() => show(t), performance.now() - warm < 250 ? 0 : 420);
    };
    addEventListener("pointerover", over);
    addEventListener("pointerdown", hide);
    addEventListener("scroll", hide, true);
    addEventListener("blur", hide);
    return () => { hide(); removeEventListener("pointerover", over); removeEventListener("pointerdown", hide); removeEventListener("scroll", hide, true); removeEventListener("blur", hide); };
  }, []);
  return <div ref={ref} aria-hidden style={{ opacity: 0 }} className="lift pointer-events-none fixed top-0 left-0 z-70 max-w-72 rounded-md border border-line bg-raised px-2 py-1 text-xs transition-opacity duration-100" />;
}
