import { useEffect, useRef, type RefObject } from "react";
import { color, css, fit, loop, mix, still } from "../lib/paint";

const PITCH = 7, WIDTH = 3;
/** The mark, as five blocks of bars: how tall each is, and how far it hangs above the ground. */
const M: [tall: number, lift: number][] = [[1, 0], [0.58, 0.42], [0.58, 0.17], [0.58, 0.42], [1, 0]];

/**
 * A line of bars that stands up while a model works. `beat` is raised by whoever feeds it,
 * for instance by each piece of text that arrives, so the height follows real activity.
 * With `mark` it rests in the shape of the logo instead of lying flat.
 */
export function Voice({ active, beat, height = 40, mark, className }: { active: boolean; mark?: boolean; beat?: RefObject<number>; height?: number; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const on = useRef(active);
  on.current = active;
  const wake = useRef<() => void>(() => {});
  useEffect(() => {
    const el = canvas.current!;
    let len: number[] = [], speed: number[] = [], level = 0;
    const l = loop((dt, now) => {
      const f = fit(el);
      if (!f) return false;
      const { g, w, h } = f;
      const n = Math.max(1, Math.floor((w + PITCH - WIDTH) / PITCH));
      if (len.length !== n) [len, speed] = [Array(n).fill(0), Array(n).fill(0)];
      const calm = still();
      const fed = beat ? Math.min(1, beat.current) : 0.55;
      if (beat) beat.current *= Math.exp(-dt / 420);
      const goal = on.current ? 0.16 + 0.84 * fed : 0;
      level += (goal - level) * (1 - Math.exp(-dt / 140));
      const [rest, lit, ink] = [color("cell"), color("accent"), color("text")];
      const glow = calm ? (on.current ? 1 : 0) : Math.min(1, level * 5);
      g.clearRect(0, 0, w, h);
      const s = Math.min(dt, 32) / 1000, t = now / 1000;
      let moving = on.current && !calm;
      for (let i = 0; i < n; i++) {
        // Three slow waves that never line up read as speech rather than as a pattern.
        const a = Math.sin(i * 0.19 + t * 3.1) + Math.sin(i * 0.47 - t * 4.3) + Math.sin(i * 0.083 + t * 1.7);
        const u = (i / n) * 5, block = Math.min(4, u | 0);
        const seam = u - block < 6 / n && block > 0;
        const idle = !mark || seam ? 0 : M[block]![0];
        const to = calm ? (on.current ? 0.3 : idle) : idle * (1 - glow) + level * (0.12 + 0.88 * Math.max(0, a / 3 + 0.35));
        if (calm) len[i] = to;
        else {
          speed[i]! += ((to - len[i]!) * 190 - speed[i]! * 21) * s;
          len[i]! += speed[i]! * s;
          if (Math.abs(to - len[i]!) + Math.abs(speed[i]!) > 0.004) moving = true;
        }
        if (mark && seam && glow < 0.02) continue;
        const v = Math.max(0, len[i]!), tall = 3 + v * (h - 3);
        const lift = mark ? M[block]![1] * (1 - glow) * Math.min(1, v / M[block]![0]) * h : 0;
        g.fillStyle = css(mark ? mix(block === 2 ? lit : ink, lit, glow) : mix(rest, lit, Math.min(1, v * 6)));
        g.fillRect(i * PITCH, h - lift - tall, WIDTH, tall);
      }
      return moving || level > 0.004;
    });
    wake.current = l.wake;
    l.wake();
    const ro = new ResizeObserver(l.wake);
    ro.observe(el);
    const mo = new MutationObserver(l.wake);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => { l.stop(); ro.disconnect(); mo.disconnect(); };
  }, []);
  useEffect(() => wake.current(), [active]);
  return <canvas ref={canvas} aria-hidden className={`block w-full ${className ?? ""}`} style={{ height }} />;
}
