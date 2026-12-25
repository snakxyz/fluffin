import { useEffect, useRef } from "react";
import { color, css, fit, loop, mix, still } from "../lib/paint";

const PITCH = 6, WIDTH = 3;
/**
 * Progress as a row of bars. Each stands up when its share arrives, a ripple runs through the
 * finished ones while data flows, and all of them jump once when the work is complete.
 */
export function Progress({ value, label, active, tone = "accent", height = 22 }: { value: number; label: string; active: boolean; tone?: "accent" | "bad" | "faint"; height?: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const props = useRef({ value, active, tone });
  props.current = { value, active, tone };
  const wake = useRef(() => {});
  useEffect(() => {
    const el = canvas.current!;
    let len: number[] = [], speed: number[] = [], at = props.current.value / 100, cheer = at >= 1 ? 9 : 0;
    const l = loop((dt, now) => {
      const f = fit(el);
      if (!f) return false;
      const { g, w, h } = f, p = props.current, calm = still();
      const n = Math.max(1, Math.floor((w + PITCH - WIDTH) / PITCH));
      if (len.length !== n) [len, speed] = [Array(n).fill(0), Array(n).fill(0)];
      const goal = Math.min(1, Math.max(0, p.value / 100));
      at = calm ? goal : at + (goal - at) * (1 - Math.exp(-dt / 260));
      if (goal >= 1 && at > 0.985) cheer += dt / 1000;
      else if (goal < 1) cheer = 0;
      const [rest, lit] = [color("cell"), color(p.tone)];
      const s = Math.min(dt, 32) / 1000;
      let moving = (p.active && !calm) || Math.abs(goal - at) > 0.001 || (goal >= 1 && cheer < 1.4);
      g.clearRect(0, 0, w, h);
      for (let i = 0; i < n; i++) {
        const on = Math.min(1, Math.max(0, at * n - i));
        const wave = p.active && !calm ? 0.13 * Math.sin(now / 170 - i * 0.42) : 0;
        const jump = calm ? 0 : 0.3 * Math.exp(-(((cheer - 0.1 - (i / n) * 0.6) / 0.09) ** 2));
        const to = 0.2 + on * (0.5 + wave) + jump;
        if (calm) len[i] = to;
        else {
          speed[i]! += ((to - len[i]!) * 300 - speed[i]! * 22) * s;
          len[i]! += speed[i]! * s;
          if (Math.abs(to - len[i]!) + Math.abs(speed[i]!) * 0.1 > 0.004) moving = true;
        }
        const t = Math.min(1, Math.max(0.1, len[i]!)) * h;
        g.fillStyle = css(mix(rest, lit, on));
        g.fillRect(i * PITCH, h - t, WIDTH, t);
      }
      return moving;
    });
    wake.current = l.wake;
    l.wake();
    const ro = new ResizeObserver(l.wake);
    ro.observe(el);
    const mo = new MutationObserver(l.wake);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => { l.stop(); ro.disconnect(); mo.disconnect(); };
  }, []);
  useEffect(() => wake.current(), [value, active, tone]);
  return <canvas ref={canvas} role="progressbar" aria-label={label} aria-valuenow={Math.round(value)} aria-valuemin={0} aria-valuemax={100} className="block w-full" style={{ height }} />;
}
