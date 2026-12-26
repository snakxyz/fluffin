// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useState, type CSSProperties } from "react";
import { useStore } from "../lib/store";
import { Fluff } from "./Fluff";

export const greeting = (h = new Date().getHours()) => (h < 5 ? "Still up?" : h < 12 ? "Good morning." : h < 18 ? "Good afternoon." : "Good evening.");
const BARS = [0, 1, 2, 3, 4];

export function Intro() {
  const s = useStore.getState().settings;
  const [phase, setPhase] = useState<"in" | "out" | "off">(() => (s.welcome && s.animation === "full" && !matchMedia("(prefers-reduced-motion: reduce)").matches ? "in" : "off"));
  useEffect(() => {
    if (phase === "off") return;
    const leave = () => setPhase((p) => (p === "in" ? "out" : p));
    const t = setTimeout(phase === "in" ? leave : () => setPhase("off"), phase === "in" ? 2300 : 900);
    addEventListener("keydown", leave);
    return () => { clearTimeout(t); removeEventListener("keydown", leave); };
  }, [phase]);
  if (phase === "off") return null;
  return (
    <div data-out={phase === "out"} className="intro fixed inset-0 z-50 overflow-hidden" onPointerDown={() => setPhase("out")}>
      {BARS.map((i) => <span key={i} aria-hidden className="shutter" style={{ "--i": i } as CSSProperties} />)}
      <div className="intro-words absolute inset-0 flex flex-col items-center justify-center">
        {s.companion && <Fluff size={230} fur={s.fur} hat={s.hat} feeling={phase === "in" ? "excited" : "happy"} className="pop" />}
        <p className="display mt-2 flex overflow-hidden pb-2 text-5xl">{greeting().split(" ").map((w, i) => <span key={i} className="word mr-[0.24em] inline-block" style={{ "--i": i } as CSSProperties}>{w}</span>)}</p>
      </div>
    </div>
  );
}
