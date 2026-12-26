// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";
import { loop, still } from "../src/lib/paint";

type Way = "pin" | "pass" | "rise";
interface Item { el: HTMLElement; way: Way; now: number; shown: number; tell?: (p: number) => void }
const items = new Set<Item>();
const after = new Set<() => void>();
const clamp = (v: number) => Math.min(1, Math.max(0, v));

const l = loop((dt) => {
  let moving = false;
  const h = innerHeight, k = still() ? 1 : 1 - Math.exp(-dt / 85);
  const goals = [...items].map((i) => { const r = i.el.getBoundingClientRect(); return i.way === "pin" ? clamp(-r.top / Math.max(1, r.height - h)) : clamp((h - r.top) / (i.way === "rise" ? r.height : h + r.height)); });
  let n = 0;
  for (const i of items) {
    const goal = goals[n++]!;
    i.now = i.shown < 0 ? goal : i.now + (goal - i.now) * k;
    if (Math.abs(goal - i.now) < 0.0004) i.now = goal; else moving = true;
    if (i.now === i.shown) continue;
    i.shown = i.now;
    i.el.style.setProperty("--p", i.now.toFixed(4));
    i.tell?.(i.now);
  }
  after.forEach((f) => f());
  return moving;
});
addEventListener("scroll", l.wake, { passive: true });
addEventListener("resize", l.wake);

export const onScrub = (f: () => void) => { after.add(f); return () => { after.delete(f); }; };

export function useScrub<T extends HTMLElement>(way: Way, tell?: (p: number) => void) {
  const ref = useRef<T>(null), say = useRef(tell);
  say.current = tell;
  useEffect(() => {
    const item: Item = { el: ref.current!, way, now: 0, shown: -1, tell: (p) => say.current?.(p) };
    items.add(item);
    l.wake();
    return () => { items.delete(item); };
  }, [way]);
  return ref;
}

export function Pinned({ id, length, className = "", feel, tell, children, light }: { id: string; length: number; className?: string; feel: string; tell?: (p: number) => void; children: ReactNode; light?: boolean }) {
  const ref = useScrub<HTMLElement>("pin", tell);
  return (
    <section ref={ref} id={id} data-room={light ? "light" : "dark"} data-feel={feel} className={`pinned ${light ? "light" : ""} ${className}`} style={{ "--long": length } as CSSProperties}>
      {light && <Seam />}
      <div className="stage" data-stage>{children}</div>
    </section>
  );
}

const TALL = Array.from({ length: 56 }, (_, i) => ((Math.sin(i * 12.9898) * 43758.5453) % 1 + 1) % 1);
export function Seam() {
  const ref = useScrub<HTMLDivElement>("pass");
  return <div ref={ref} aria-hidden className="seam">{TALL.map((d, i) => <i key={i} style={{ "--d": d.toFixed(3) } as CSSProperties} />)}</div>;
}
