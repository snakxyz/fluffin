import { useEffect, useId, useRef, useState } from "react";
import { UNKNOWN } from "../lib/format";
import { color, css, fit, loop, still } from "../lib/paint";
import { Num, cx } from "./ui";

export interface Point { at: string; v: number | null }
/** Points arrive once a second. Showing them a moment late lets the line glide instead of jump. */
const LAG = 1100;

export function LiveChart({ title, points, max, format, unavailable, note, wide, span = 60 }: { wide?: boolean; title: string; points: Point[]; max?: number; format: (v: number) => string; unavailable: string; note?: string; span?: number }) {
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
      const X = (t: number) => w - ((now - t) / (s.span * 1000)) * w;
      const Y = (v: number) => h - 1.5 - (Math.min(v, s.top) / s.top) * (h - 6);
      g.clearRect(0, 0, w, h);
      const [line, accent] = [color("line"), color("accent")];
      g.lineWidth = 1;
      g.strokeStyle = css(line);
      for (const k of [0, 0.5, 1]) { g.beginPath(); g.moveTo(0, Math.round(Y(s.top * k)) + 0.5); g.lineTo(w, Math.round(Y(s.top * k)) + 0.5); g.stroke(); }
      let seg: [number, number][] = [];
      const draw = () => {
        if (seg.length > 1) {
          const path = new Path2D();
          path.moveTo(...seg[0]!);
          // Monotone curve: smooth, but it never overshoots a measurement.
          const k = seg.slice(1).map((p, i) => (p[1] - seg[i]![1]) / (p[0] - seg[i]![0] || 1));
          const m = seg.map((_, i) => { const [a, b] = [k[i - 1], k[i]]; return a == null ? b! : b == null ? a : a * b <= 0 ? 0 : (2 * a * b) / (a + b); });
          for (let i = 1; i < seg.length; i++) {
            const [a, b] = [seg[i - 1]!, seg[i]!];
            const d = (b[0] - a[0]) / 3;
            path.bezierCurveTo(a[0] + d, a[1] + m[i - 1]! * d, b[0] - d, b[1] - m[i]! * d, b[0], b[1]);
          }
          g.lineWidth = 2;
          g.lineJoin = "round";
          g.strokeStyle = css(accent);
          g.stroke(path);
          path.lineTo(seg[seg.length - 1]![0], h);
          path.lineTo(seg[0]![0], h);
          g.fillStyle = css(accent, 0.09);
          g.fill(path);
        }
        seg = [];
      };
      for (const p of ps) p.v == null ? draw() : seg.push([X(p.t), Y(p.v)]);
      draw();
      if (s.x != null) {
        let best = -1, d = 1e9;
        ps.forEach((p, i) => { const e = Math.abs(X(p.t) - s.x!); if (e < d && X(p.t) <= w + 1) [best, d] = [i, e]; });
        const p = ps[best];
        if (p) {
          const x = X(p.t);
          g.fillStyle = css(color("faint"));
          g.fillRect(Math.round(x), 0, 1, h);
          if (p.v != null) { g.beginPath(); g.arc(x, Y(p.v), 4, 0, 7); g.fillStyle = css(accent); g.fill(); g.lineWidth = 2; g.strokeStyle = css(color("panel")); g.stroke(); }
        }
        setHover(best >= 0 ? best : null);
      }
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
    <figure className={cx("px-5 py-4", wide && "lg:col-span-2")} aria-labelledby={id}>
      <figcaption className="flex items-baseline justify-between gap-3">
        <span id={id} className="text-sm text-muted">{title}</span>
        <span className="tnum text-xl font-semibold tracking-tight">{shown ? (shown.v == null ? UNKNOWN : format(shown.v)) : last == null ? <span className="text-sm font-normal tracking-normal text-faint">{unavailable}</span> : <Num value={last} format={format} />}</span>
      </figcaption>
      <canvas ref={canvas} role="img" aria-label={`${title}, last ${span} seconds`} className="mt-3 block w-full" style={{ height: wide ? 132 : 96 }} onPointerMove={(e) => { live.current.x = e.clientX - e.currentTarget.getBoundingClientRect().left; wake.current(); }} onPointerLeave={() => { live.current.x = null; setHover(null); }} />
      <div className="mt-2 flex justify-between gap-3 text-xs text-faint">
        <span className="whitespace-nowrap">{shown ? new Date(shown.at).toLocaleTimeString() : `Last ${span} seconds`}</span>
        <span className="truncate">{note}</span>
      </div>
    </figure>
  );
}
