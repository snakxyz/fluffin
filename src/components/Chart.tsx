import { useEffect, useId, useRef, useState } from "react";
import { UNKNOWN } from "../lib/format";
import { color, css, fit, loop, still } from "../lib/paint";
import { Num, cx } from "./ui";

export interface Point { at: string; v: number | null }
/** Points arrive once a second. Showing them a moment late lets the bars glide instead of jump. */
const LAG = 1100;

export function LiveChart({ title, points, max, format, unavailable, note, wide, model, span = 60 }: { wide?: boolean; model?: boolean; title: string; points: Point[]; max?: number; format: (v: number) => string; unavailable: string; note?: string; span?: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const id = useId();
  const live = useRef({ points, max, span, x: null as number | null, top: 0 });
  live.current.points = points;
  live.current.max = max;
  const wake = useRef<() => void>(() => {});
  const last = points[points.length - 1]?.v ?? null;
  const shown = hover != null ? points[hover] : undefined;

  useEffect(() => {
    const el = canvas.current!;
    const l = loop((dt) => {
      const f = fit(el);
      if (!f) return false;
      const { g, w, h } = f;
      const s = live.current;
      const calm = still();
      const ps = s.points.map((p) => ({ t: Date.parse(p.at), v: p.v }));
      const vals = ps.flatMap((p) => (p.v == null ? [] : [p.v]));
      const want = s.max ?? Math.max(1, ...vals) * 1.15;
      s.top = !s.top || calm ? want : s.top + (want - s.top) * (1 - Math.exp(-dt / 160));
      const now = calm ? (ps[ps.length - 1]?.t ?? 0) : Date.now() - LAG;
      const step = w / s.span, wide = Math.max(2, Math.min(6, step * 0.5));
      const X = (t: number) => w - ((now - t) / 1000) * step - wide;
      const Y = (v: number) => h - 1 - (Math.min(v, s.top) / s.top) * (h - 4);
      g.clearRect(0, 0, w, h);
      const [cell, paint] = [color("cell"), color(model ? "accent" : "used")];
      // One short bar for every second there is room for, so an empty chart still shows its scale.
      g.fillStyle = css(cell);
      const end = ps[ps.length - 1]?.t ?? now;
      for (let i = 0; i <= s.span + 2; i++) g.fillRect(X(end - i * 1000), h - 4, wide, 4);
      let best = -1, d = 1e9;
      if (s.x != null) ps.forEach((p, i) => { const e = Math.abs(X(p.t) + wide / 2 - s.x!); if (e < d && X(p.t) <= w) [best, d] = [i, e]; });
      const [solid, dim] = [css(paint), css(paint, 0.4)];
      ps.forEach((p, i) => {
        const x = X(p.t);
        if (p.v == null || x > w || x < -wide) return;
        // A new bar stands up as it arrives.
        const up = calm ? 1 : Math.min(1, Math.max(0, (now - p.t) / 260 + 0.2));
        const y = Y(p.v), tall = Math.max(4, h - y) * (1 - (1 - up) ** 3);
        g.fillStyle = best < 0 || best === i ? solid : dim;
        g.fillRect(x, h - tall, wide, tall);
      });
      if (s.x != null) setHover(best >= 0 ? best : null);
      return !calm && ps.length > 0;
    });
    wake.current = l.wake;
    l.wake();
    const ro = new ResizeObserver(() => l.wake());
    ro.observe(el);
    return () => { l.stop(); ro.disconnect(); };
  }, []);
  useEffect(() => wake.current(), [points]);

  return (
    <figure className={cx("min-w-0", wide && "lg:col-span-2")} aria-labelledby={id}>
      <figcaption className="flex items-baseline justify-between gap-3">
        <span id={id} className="font-medium">{title}</span>
        <span className="tnum text-2xl font-semibold tracking-tight">{shown ? (shown.v == null ? UNKNOWN : format(shown.v)) : last == null ? <span className="text-sm font-normal tracking-normal text-faint">{unavailable}</span> : <Num value={last} format={format} />}</span>
      </figcaption>
      <canvas ref={canvas} role="img" aria-label={`${title}, last ${span} seconds`} className="mt-3 block w-full" style={{ height: wide ? 150 : 92 }} onPointerMove={(e) => { live.current.x = e.clientX - e.currentTarget.getBoundingClientRect().left; wake.current(); }} onPointerLeave={() => { live.current.x = null; setHover(null); }} />
      <div className="mt-2 flex justify-between gap-3 text-xs text-faint">
        <span className="whitespace-nowrap">{shown ? new Date(shown.at).toLocaleTimeString() : `Last ${span} seconds`}</span>
        <span className="truncate">{note}</span>
      </div>
    </figure>
  );
}
