// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useRef, useState } from "react";
import { SHUT, type Mouth } from "../lib/face";
import { still } from "../lib/paint";
import { useStore } from "../lib/store";
import { Fluff } from "./Fluff";
import { cx } from "./ui";

export interface Bite { id: string; title: string; x: number; y: number; width: number; height: number }

const AT_IT: [number, number] = [-1.5, -0.15];
const SIZE = 132, MOUTH = 0.655, BITES = 4, FIRST = 330, EVERY = 230, CHEW = 620;
const EATEN = FIRST + BITES * EVERY, DONE = EATEN + CHEW, LEAVE = DONE + 760;

export function measure(id: string): Omit<Bite, "title"> | null {
  if (still() || !useStore.getState().settings?.companion) return null;
  const r = [...document.querySelectorAll<HTMLElement>("[data-chat]")].find((e) => e.dataset.chat === id)?.getBoundingClientRect();
  return r && r.width > 0 ? { id, x: r.left, y: r.top, width: r.width, height: r.height } : null;
}

export function Snack() {
  const bite = useStore((s) => s.snack);
  return bite ? <Meal key={bite.id} bite={bite} /> : null;
}

function Meal({ bite }: { bite: Bite }) {
  const fur = useStore((s) => s.settings?.fur), hat = useStore((s) => s.settings?.hat);
  const [part, setPart] = useState<"eat" | "yum" | "out">("eat");
  const start = useRef(performance.now());
  const cookie = useRef<HTMLDivElement>(null), crumbs = useRef<HTMLDivElement>(null);
  const jaw = useRef<Mouth>({ ...SHUT });
  const reach = Math.round(bite.width - 6);

  const chewing = () => {
    const t = performance.now() - start.current, m = jaw.current;
    if (t > DONE) return null;
    const u = ((t - FIRST + EVERY) % EVERY) / EVERY;
    m.open = t < FIRST - EVERY ? 0.1 : t < EATEN - 40 ? (u < 0.72 ? 0.25 + 0.75 * Math.sin((u / 0.72) * Math.PI * 0.62) : 0.05) : 0.12 + 0.2 * Math.abs(Math.sin((t - EATEN) / 62));
    m.wide = 0.35;
    m.round = t < EATEN ? 0.35 : 0.5;
    m.teeth = t < EATEN ? 0.5 : 0;
    return m;
  };

  useEffect(() => {
    const timers = Array.from({ length: BITES }, (_, i) => window.setTimeout(() => {
      const from = (reach * i) / BITES, to = i === BITES - 1 ? reach + 12 : (reach * (i + 1)) / BITES;
      cookie.current?.animate?.([{ transform: `translateX(${from}px)` }, { transform: `translateX(${to}px)` }], { duration: 150, fill: "forwards", easing: "cubic-bezier(.3,.8,.4,1)" });
      for (let k = 0; k < 5; k++) {
        const c = document.createElement("i");
        c.className = "crumb";
        crumbs.current?.append(c);
        if (!c.animate) { c.remove(); continue; }
        const dx = -8 - Math.random() * 34, up = 8 + Math.random() * 22, size = 0.6 + Math.random() * 0.8;
        c.animate([
          { transform: `translate(0, 0) scale(${size})`, opacity: 1, easing: "cubic-bezier(.2,.7,.5,1)" },
          { transform: `translate(${dx * 0.55}px, ${-up}px) scale(${size})`, opacity: 1, offset: 0.35, easing: "cubic-bezier(.5,0,.9,.6)" },
          { transform: `translate(${dx}px, 46px) scale(${size * 0.7})`, opacity: 0 },
        ], { duration: 520 + Math.random() * 160 }).onfinish = () => c.remove();
      }
    }, FIRST + i * EVERY));
    timers.push(window.setTimeout(() => setPart("yum"), DONE), window.setTimeout(() => setPart("out"), LEAVE));
    timers.push(window.setTimeout(() => useStore.setState((s) => (s.snack?.id === bite.id ? { snack: null } : {})), LEAVE + 200));
    return () => timers.forEach(clearTimeout);
  }, []);

  const middle = bite.y + bite.height / 2;
  return (
    <div aria-hidden className="snack pointer-events-none fixed inset-0 z-40 overflow-hidden">
      <div className={cx("absolute", part === "out" ? "snack-out" : "snack-in")} style={{ left: bite.x + reach - SIZE / 2 + 21, top: middle - SIZE * MOUTH, width: SIZE, height: SIZE }}>
        <Fluff size={SIZE} fur={fur} hat={hat} to={0} gaze={part === "eat" ? AT_IT : undefined} playful={false} mouth={chewing} feeling={part === "eat" ? "happy" : "love"} />
      </div>
      <div className="bitten absolute overflow-hidden" style={{ left: bite.x, top: bite.y, width: reach, height: bite.height }}>
        <div ref={cookie} className="sheet flex h-full items-center rounded-lg px-3" style={{ width: bite.width }}><span className="truncate">{bite.title}</span></div>
      </div>
      <div ref={crumbs} className="absolute" style={{ left: bite.x + reach, top: middle }} />
    </div>
  );
}
