import { useEffect, useRef, type RefObject } from "react";
import { css, fit, loop, mix, still, type RGB } from "../lib/paint";

export type Mood = "idle" | "think" | "write" | "sleep";
interface Hair { x: number; y: number; dx: number; dy: number; len: number; shade: number; phase: number; bend: number; v: number }

const LIGHT: RGB = [255, 233, 150], BASE: RGB = [255, 206, 58], DEEP: RGB = [184, 120, 12], INK: RGB = [43, 32, 14], FOOT: RGB = [138, 86, 22];
const SHADES = 7;
/** The five bars of the mark, worn as a tuft. */
const TUFT = [1, 0.62, 0.42, 0.62, 1];

/** Always the same creature: a small fixed random sequence instead of Math.random. */
function dice(seed: number) {
  return () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 2 ** 32; };
}
/** Hair roots over a unit disc, ordered so that lower hair lies on top. */
function coat(n: number): Hair[] {
  const r = dice(7), out: Hair[] = [];
  for (let i = 0; i < n; i++) {
    const d = Math.sqrt((i + 0.5) / n), a = i * 2.39996, x = Math.cos(a) * d, y = Math.sin(a) * d;
    // Hair points outwards near the edge and hangs down across the front.
    const dx = x * 0.95 + (r() - 0.5) * 0.55, dy = y * 0.85 + 0.34 * (1 - d) + (r() - 0.5) * 0.35, k = Math.hypot(dx, dy) || 1;
    const light = 0.5 - 0.34 * y - 0.2 * x + (r() - 0.5) * 0.34;
    out.push({ x, y, dx: dx / k, dy: dy / k, len: 0.17 + r() * 0.13, shade: Math.min(SHADES - 1, Math.max(0, Math.round(light * (SHADES - 1)))), phase: r() * 6.28, bend: 0, v: 0 });
  }
  return out.sort((p, q) => p.y - q.y);
}

/**
 * The companion: a ball of fur that shows what the model is doing. It breathes when idle, looks
 * up and ripples while the model thinks, bounces with the text that arrives (`beat`), sleeps
 * without an engine, and its fur gives way to the pointer.
 */
export function Fluff({ mood, size, beat, className }: { mood: Mood; size: number; beat?: RefObject<number>; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const want = useRef(mood);
  const wake = useRef(() => {});
  const cheer = useRef(0);
  useEffect(() => {
    // A finished reply earns a hop.
    if (want.current === "write" && mood === "idle") cheer.current = 1;
    want.current = mood;
    wake.current();
  }, [mood]);
  useEffect(() => {
    const el = canvas.current!;
    const hair = coat(Math.round(Math.min(900, 60 + size * 4.4)));
    const inks = Array.from({ length: SHADES }, (_, i) => { const t = i / (SHADES - 1); return css(t < 0.5 ? mix(DEEP, BASE, t * 2) : mix(BASE, LIGHT, t * 2 - 1)); });
    const mouse = { x: 0, y: 0, near: false };
    let seen = true, shut = 0, blink = 1.5, look = [0, 0] as [number, number], hop = 0, hv = 0, squash = 0, sv = 0, lean = 0, poke = 0, held = 0;
    const l = loop((step, now) => {
      // At rest half the frames are enough; the processor may be busy with a model.
      held += step;
      const rest = (want.current === "idle" || want.current === "sleep") && !mouse.near && !hop && !hv && !poke && !cheer.current;
      if (rest && held < 30) return true;
      const dt = Math.min(50, held);
      held = 0;
      const f = fit(el);
      if (!f) return false;
      const { g, w, h } = f, calm = still(), m = want.current, s = Math.min(dt, 32) / 1000, t = calm ? 0 : now / 1000;
      const R = Math.min(w, h) * 0.285, fed = Math.min(1, beat?.current ?? 0);
      if (cheer.current && !calm) { hv = -5.4; sv = -3; cheer.current = 0; }
      if (m === "write" && !calm && hop === 0 && fed > 0.2) hv = -1.3 - fed * 1.2;
      // A hop is a throw under gravity; landing presses the body flat for a moment.
      if (hv || hop) { hop += hv * s; hv += 21 * s; if (hop >= 0) { sv += Math.min(5, hv * 0.9); hop = hv = 0; } }
      sv += ((poke ? 0.24 : 0) - squash) * 260 * s - sv * 13 * s;
      squash = Math.max(-0.35, Math.min(0.35, squash + sv * s));
      const breath = Math.sin(t * (m === "sleep" ? 1.2 : 2.1)) * (m === "sleep" ? 0.035 : 0.02);
      const sx = 1 + squash * 0.6 - breath * 0.5, sy = 1 - squash * 0.7 + breath;
      lean += ((m === "think" ? Math.sin(t * 1.6) * 0.09 : 0) - lean) * (1 - Math.exp(-dt / 200));
      const cx = w / 2, foot = h * 0.9, cy = foot - R * 1.36 * sy + hop * R * 0.55;
      const mx = (mouse.x - cx) / R, my = (mouse.y - cy) / R, md = Math.hypot(mx, my) || 1;
      const goal: [number, number] = m === "think" ? [Math.sin(t * 0.9) * 0.7, -0.8] : mouse.near ? [mx / Math.max(1, md), my / Math.max(1, md)] : m === "write" ? [Math.sin(t * 2.6) * 0.5, 0.5] : [Math.sin(t * 0.37) * 0.35, 0];
      const e = calm ? 1 : 1 - Math.exp(-dt / 110);
      look = [look[0] + (goal[0] - look[0]) * e, look[1] + (goal[1] - look[1]) * e];
      if ((blink -= s) < -0.13) blink = 1.6 + ((now * 7919) % 3000) / 1000;
      const closed = m === "sleep" || (!calm && blink < 0) ? 1 : 0;
      shut = calm ? closed : shut + (closed - shut) * (1 - Math.exp(-dt / 28));

      g.clearRect(0, 0, w, h);
      g.lineCap = "round";
      // Shadow and feet stay on the ground, so a hop reads as a hop.
      const air = Math.min(1, -hop * 1.2);
      g.fillStyle = `rgb(0 0 0 / ${0.2 - air * 0.1})`;
      g.beginPath(); g.ellipse(cx, foot + R * 0.04, R * (0.82 - air * 0.25) * sx, R * 0.09, 0, 0, 7); g.fill();
      g.strokeStyle = css(FOOT); g.lineWidth = R * 0.17;
      for (const k of [-1, 1]) { g.beginPath(); g.moveTo(cx + k * R * 0.34, cy + R * 0.8 * sy); g.lineTo(cx + k * R * 0.36, Math.min(foot, cy + R * 1.4)); g.stroke(); }
      g.save();
      g.translate(cx, cy);
      g.transform(sx, 0, lean, sy, 0, 0);
      g.fillStyle = css(mix(DEEP, BASE, 0.72));
      g.beginPath(); g.arc(0, 0, R, 0, 7); g.fill();
      const stroke = (c: string, x: number, y: number, dx: number, dy: number, len: number, bend: number, wide: number) => {
        const nx = -dy, ny = dx, tipX = x + dx * len + nx * bend * len, tipY = y + dy * len + ny * bend * len;
        g.strokeStyle = c; g.lineWidth = wide;
        g.beginPath(); g.moveTo(x * R, y * R); g.quadraticCurveTo((x + dx * len * 0.55) * R, (y + dy * len * 0.55) * R, tipX * R, tipY * R); g.stroke();
      };
      // The tuft first, so it grows out from behind the crown.
      TUFT.forEach((k, i) => { const x = (i - 2) * 0.17; for (const j of [-2, -1, 0, 1, 2]) stroke(inks[(i === 2 ? 5 : 3) + (j & 1)]!, x + j * 0.018, -0.86 + Math.abs(i - 2) * 0.03, x * 0.7 + j * 0.05, -1, (0.34 + 0.34 * k) * (1 - Math.abs(j) * 0.09), Math.sin(t * 2.2 + i) * 0.09 + squash - lean * 2, Math.max(1, R * 0.036)); });
      const wide = Math.max(1, R * 0.034), wind = m === "think" ? 0.42 : m === "write" ? 0.2 + fed * 0.35 : 0.13;
      for (const q of hair) {
        let to = calm ? 0 : Math.sin(t * (m === "think" ? 5 : 2.3) + q.phase * 0.35 + q.x * 3 + q.y * 2) * wind - lean * 1.6 + squash * q.x * 2;
        if (mouse.near && !calm) {
          const ax = q.x - mx, ay = q.y - my, d = ax * ax + ay * ay;
          if (d < 0.5) to += (-q.dy * ax + q.dx * ay) * 5 * Math.exp(-d * 7);
        }
        if (calm) q.bend = to;
        else { q.v += ((to - q.bend) * 190 - q.v * 15) * s; q.bend += q.v * s; }
        stroke(inks[q.shade]!, q.x, q.y, q.dx, q.dy, q.len * (1 + Math.max(0, squash)), q.bend, wide);
      }
      // Eyes are two upright bars, like everything else here.
      const ex = look[0] * 0.13, ey = -0.08 + look[1] * 0.11, tall = 0.26 * (1 - shut) + 0.012;
      g.strokeStyle = css(INK); g.lineWidth = R * 0.125;
      for (const k of [-1, 1]) {
        const x = (ex + k * 0.25) * R;
        g.beginPath();
        if (shut > 0.6) { g.lineWidth = R * 0.07; g.arc(x, ey * R, R * 0.095, 0.25, Math.PI - 0.25); }
        else { g.moveTo(x, (ey - tall / 2) * R); g.lineTo(x, (ey + tall / 2) * R); }
        g.stroke();
        if (shut < 0.3) { g.fillStyle = "#fff"; g.beginPath(); g.arc(x + R * 0.02, (ey - 0.09) * R, R * 0.028, 0, 7); g.fill(); }
      }
      if (m !== "sleep") { g.lineWidth = R * 0.045; g.beginPath(); g.arc(ex * R, (ey + 0.2) * R, R * 0.075, 0.35, Math.PI - 0.35); g.stroke(); }
      g.restore();
      return !calm && seen && !document.hidden;
    });
    wake.current = l.wake;
    l.wake();
    const move = (e: PointerEvent) => { const r = el.getBoundingClientRect(), z = r.width / el.clientWidth || 1; [mouse.x, mouse.y] = [(e.clientX - r.left) / z, (e.clientY - r.top) / z]; mouse.near = Math.hypot(e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height / 2) < 420; };
    const down = () => { poke = 1; l.wake(); };
    const up = () => { if (!poke) return; poke = 0; cheer.current = 1; };
    addEventListener("pointermove", move, { passive: true });
    el.addEventListener("pointerdown", down);
    addEventListener("pointerup", up);
    addEventListener("pointercancel", up);
    document.addEventListener("visibilitychange", l.wake);
    const io = new IntersectionObserver(([x]) => { seen = !!x?.isIntersecting; if (seen) l.wake(); });
    io.observe(el);
    const mo = new MutationObserver(l.wake);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-animation"] });
    return () => { l.stop(); io.disconnect(); mo.disconnect(); removeEventListener("pointermove", move); el.removeEventListener("pointerdown", down); removeEventListener("pointerup", up); removeEventListener("pointercancel", up); document.removeEventListener("visibilitychange", l.wake); };
  }, [size]);
  return <canvas ref={canvas} aria-hidden data-fluff={mood} className={`block shrink-0 ${className ?? ""}`} style={{ width: size, height: size }} />;
}
