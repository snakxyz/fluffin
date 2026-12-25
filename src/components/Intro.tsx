import { useState, type CSSProperties } from "react";
import { useStore } from "../lib/store";

const M: [top: number, tall: number][] = [[0, 1], [0, 0.58], [0.25, 0.58], [0, 0.58], [0, 1]];
/** On start the five bars of the mark stand up, then open like shutters onto the page. Clicks pass through. */
export function Intro() {
  const [show, setShow] = useState(() => useStore.getState().settings.animation === "full" && !matchMedia("(prefers-reduced-motion: reduce)").matches);
  if (!show) return null;
  return (
    <div aria-hidden className="pointer-events-none fixed inset-0 z-50 overflow-hidden">
      {M.map((_, i) => <span key={i} className="shutter" style={{ "--i": i } as CSSProperties} />)}
      <div className="intro-mark" onAnimationEnd={(e) => e.target === e.currentTarget && setShow(false)}>
        {M.map(([top, tall], i) => <i key={i} className={i === 2 ? "bg-accent" : "bg-text"} style={{ "--i": i, top: `${top * 100}%`, height: `${tall * 100}%` } as CSSProperties} />)}
      </div>
    </div>
  );
}
