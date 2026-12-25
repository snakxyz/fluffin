import { useEffect, useRef, type RefObject } from "react";
import { drawFace, LOOKS, SHUT, type Feeling, type Look, type Mouth, type Spot } from "../lib/face";
import { drawFur, furIsCostly, type Coat, type Part } from "../lib/fur";
import { fit, loop, still } from "../lib/paint";

export interface FluffProps {
  feeling: Feeling;
  size: number;
  /** Rises with arriving text; without a voice the mouth follows it. */
  beat?: RefObject<number>;
  /** The mouth right now while he speaks aloud, or null when he does not. */
  mouth?: () => Mouth | null;
  /** How far he may walk to the left, in pixels. */
  roam?: number;
  onPoke?: () => void;
  className?: string;
}

/** A value on a spring: it overshoots a little and settles, which is what makes him look alive. */
class Spring {
  v = 0;
  constructor(public x: number, private k = 170, private d = 17) {}
  to(goal: number, s: number) {
    // Two half steps keep it stable when a frame is late.
    for (let i = 0; i < 2; i++) { this.v += ((goal - this.x) * this.k - this.v * this.d) * (s / 2); this.x += this.v * (s / 2); }
    return this.x;
  }
  set(x: number) { this.x = x; this.v = 0; }
}
const KEYS = Object.keys(LOOKS.calm) as (keyof Look)[];
const BODY: [number, number, number] = [1, 0.93, 0.92];
type Act = "none" | "look" | "hop" | "wave" | "wiggle" | "stretch";
interface Heart { x: number; y: number; t: number; w: number }

/**
 * The companion: a plush creature with a face. It breathes, blinks, looks around, walks, shows
 * a feeling, moves its mouth with the voice, and reacts to the pointer: click to make it hop, stroke it to
 * make it happy.
 */
export function Fluff(props: FluffProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const now = useRef(props);
  const wake = useRef(() => {});
  now.current = props;
  useEffect(() => wake.current(), [props.feeling]);
  useEffect(() => {
    const el = canvas.current!;
    const look = Object.fromEntries(KEYS.map((k) => [k, new Spring(LOOKS[now.current.feeling][k], k === "open" ? 420 : 150, k === "open" ? 34 : 15)])) as Record<keyof Look, Spring>;
    const s = { yaw: new Spring(0, 90, 15), pitch: new Spring(0, 90, 15), roll: new Spring(0, 70, 11), squash: new Spring(0, 300, 13), sx: new Spring(0, 60, 7), sy: new Spring(0, 60, 7), ex: new Spring(0, 260, 26), ey: new Spring(0, 260, 26), ear: new Spring(0, 200, 9), armL: new Spring(0, 130, 12), armR: new Spring(0, 130, 12), touch: new Spring(0, 160, 20) };
    const mouth: Mouth = { ...SHUT };
    const mouse = { x: 0, y: 0, near: false, over: false };
    let x = 0, goal = 0, vx = 0, step = 0, hop = 0, hv = 0, blink = 1.5, act: Act = "none", actT = 0, next = 2.5, pet = 0, joy = 0, shock = 0, held = 0, seen = true, mutter = 0, wasFeeling = now.current.feeling, rate = 16, quality = 1, settled = 0, gaze: [number, number] = [0, 0];
    const hearts: Heart[] = [];
    const rnd = Math.random;

    const l = loop((frame, time) => {
      const p = now.current, calm = still(), speaking = p.mouth?.() ?? null;
      const busy = speaking || act !== "none" || hop || hv || x !== goal || pet > 0.05 || joy > 0 || shock > 0 || mouse.near || (p.beat?.current ?? 0) > 0.02 || p.feeling === "thinking" || p.feeling !== wasFeeling;
      // At rest half the frames are enough; the computer may be busy with a model.
      held += frame;
      if (!calm && !busy && held < 30) return seen && !document.hidden;
      // When frames come late, for example because a model uses the graphics card, the fur gets lighter.
      if (busy && !calm && seen) {
        rate += (Math.min(60, frame) - rate) * 0.06;
        if (++settled > 45 && quality > 0 && rate > 21) { quality = Math.max(0, quality - 0.34); settled = 0; }
      }
      const dt = Math.min(0.05, held / 1000), t = time / 1000;
      held = 0;
      const f = fit(el);
      if (!f) return false;
      const { g, w, h } = f;
      if (p.feeling !== wasFeeling) {
        if (["excited", "happy", "proud"].includes(p.feeling)) hv = Math.max(hv, 3.4);
        if (p.feeling === "surprised") { hv = 2.6; s.squash.v = -4; }
        s.ear.v += 5;
        wasFeeling = p.feeling;
      }
      const feeling: Feeling = shock > 0 ? "surprised" : pet > 0.5 ? "love" : joy > 0 ? "happy" : p.feeling;
      const L = LOOKS[feeling], asleep = feeling === "sleepy";
      joy = Math.max(0, joy - dt); shock = Math.max(0, shock - dt); pet = Math.max(0, pet - dt * 0.45);

      // Small things to do while nothing happens.
      actT += dt; next -= dt;
      if (act !== "none" && actT > (act === "look" ? 1.8 : 1.3)) act = "none";
      if (next < 0 && !calm && !asleep) {
        next = 2.5 + rnd() * 4.5;
        if (!speaking && !hop && x === goal) {
          const r = rnd();
          [act, actT] = [r < 0.42 ? "look" : r < 0.56 ? "wiggle" : r < 0.68 ? "wave" : r < 0.8 ? "stretch" : "none", 0];
          gaze = [(rnd() - 0.5) * 1.7, (rnd() - 0.4) * 0.8];
          if (r > 0.72 && p.roam) goal = -rnd() * Math.max(0, Math.min(p.roam, (el.offsetParent?.clientWidth ?? 0) - p.size - 24));
        } else if (speaking) gaze = [(rnd() - 0.5) * 0.7, (rnd() - 0.5) * 0.3];
      }
      // Walking: speed eases in and out; feet and body follow the distance covered.
      if (calm) { goal = Math.max(-(p.roam ?? 0), goal); x = goal; vx = 0; }
      const far = goal - x, top = 74 + p.size * 0.3;
      vx += (Math.max(-top, Math.min(top, far * 3)) - vx) * (1 - Math.exp(-dt * 7));
      if (Math.abs(far) < 0.6 && Math.abs(vx) < 5) { x = goal; vx = 0; } else x += vx * dt;
      const pace = Math.min(1, Math.abs(vx) / 40);
      step += (Math.abs(vx) * dt) / (p.size * 0.085);
      // A hop is a throw under gravity, and the landing presses the body flat for a moment.
      if (hv || hop) { hop += hv * dt; hv -= 15 * dt; if (hop <= 0) { s.squash.v += Math.min(6, -hv * 1.5); s.ear.v -= 6; hop = hv = 0; } }
      if (act === "hop") act = "none";

      const R = h * 0.27, cx = w / 2, foot = h * 0.93;
      const mx = (mouse.x - x - cx) / R, my = (foot - R * 1.28 - mouse.y) / R, md = Math.hypot(mx, my) || 1;
      const talk = speaking ? Math.sin(t * 3.1) * 0.5 + Math.sin(t * 5.3) * 0.3 : 0;
      let to: [number, number] = act === "look" ? gaze : speaking ? gaze : [Math.sin(t * 0.4) * 0.2, 0];
      if (feeling === "thinking") to = [0.55 + Math.sin(t * 0.7) * 0.25, 0.75];
      else if (mouse.near && !speaking) to = [mx / Math.max(1.4, md) * 0.95, my / Math.max(1.4, md) * 0.8];
      if (pace > 0.2) to = [Math.sign(vx) * 1.5, 0];
      if (asleep) to = [0, -0.4];
      const ease = <K extends keyof typeof s>(k: K, v: number) => (calm ? (s[k].set(v), v) : s[k].to(v, dt));
      ease("yaw", to[0] * 0.5 + talk * 0.1); ease("pitch", to[1] * 0.3 + talk * 0.06);
      ease("ex", to[0]); ease("ey", to[1]);
      ease("roll", L.roll * (1 + 0.4 * Math.sin(t * 0.8)) + Math.sin(step) * 0.07 * pace + (act === "wiggle" ? Math.sin(actT * 17) * 0.1 * (1.3 - actT) : 0) + talk * 0.035);
      ease("squash", act === "stretch" ? -0.16 * Math.sin(Math.min(1, actT / 1.2) * Math.PI) : 0);
      ease("sx", -vx / 260 - s.yaw.v * 0.12 + Math.sin(t * 1.3) * 0.05); ease("sy", -hv * 0.16);
      ease("ear", 0);
      ease("touch", mouse.over ? 1 : 0);
      const swing = Math.sin(step) * 0.5 * pace, up = L.arms;
      ease("armL", up + swing + (speaking ? Math.max(0, Math.sin(t * 2.3)) * 0.45 : 0) + (L.energy > 1.4 ? Math.sin(t * 13) * 0.18 : 0));
      ease("armR", act === "wave" ? 1.25 + Math.sin(actT * 15) * 0.28 : up - swing + (speaking ? Math.max(0, Math.sin(t * 1.9 + 2)) * 0.45 : 0) + (L.energy > 1.4 ? Math.sin(t * 13 + 1) * 0.18 : 0));

      if ((blink -= dt) < -0.11) blink = rnd() < 0.18 ? 0.12 : 1.8 + rnd() * 3.4;
      const face = Object.fromEntries(KEYS.map((k) => { const v = k === "open" && blink < 0 && !calm ? 0 : L[k]; if (calm) look[k].set(v); return [k, calm ? v : look[k].to(v, dt)]; })) as unknown as Look;
      // The mouth follows the voice; without one it mumbles along with the text that arrives.
      const b = Math.min(1, p.beat?.current ?? 0);
      mutter = b > 0.08 && !p.mouth ? mutter + dt * 15 : 0;
      const say = speaking ?? (mutter ? { open: b * (0.35 + 0.35 * Math.sin(mutter) + 0.2 * Math.sin(mutter * 1.7)), wide: 0.4 + 0.4 * Math.sin(mutter * 0.6), round: 0.2, teeth: 0 } : feeling === "surprised" ? { open: 0.45, wide: 0, round: 1, teeth: 0 } : feeling === "excited" ? { open: 0.5, wide: 0.7, round: 0, teeth: 0.4 } : SHUT);
      const q = calm ? 1 : 1 - Math.exp(-dt * (speaking ? 45 : 18));
      for (const k of ["open", "wide", "round", "teeth"] as const) mouth[k] += (Math.max(0, say[k]) - mouth[k]) * q;

      const breath = calm ? 0 : Math.sin(t * (asleep ? 1.3 : 2.2)) * (asleep ? 0.028 : 0.014);
      const press = s.squash.x + (mouth.open - 0.3) * -0.02, bob = Math.abs(Math.sin(step)) * 0.07 * pace;
      const [kx, ky] = [1 + press * 0.55 - breath * 0.4, 1 - press * 0.75 + breath];
      const ear = face.ears + s.ear.x * 0.06, lift = (o: number) => Math.max(0, Math.sin(step + o)) * 0.16 * pace;
      const arm = (k: number, a: number): Part => ({ at: [k * (0.86 + a * 0.1), -0.3 + a * 0.34, 0.24], size: [0.15, 0.27, 0.15], turn: k * (0.45 + a * 1.75), lean: -0.25, fur: 0.1 });
      const parts: Part[] = [
        { at: [0, 0, 0], size: BODY, fur: 0.2 },
        { at: [-0.5, 0.86 + ear * 0.05, -0.05], size: [0.2, 0.26, 0.13], turn: 0.75 - ear * 0.42, fur: 0.13 },
        { at: [0.5, 0.86 + ear * 0.05, -0.05], size: [0.2, 0.26, 0.13], turn: -0.75 + ear * 0.42, fur: 0.13 },
        arm(-1, s.armL.x), arm(1, s.armR.x),
        { at: [-0.36, -0.98 + lift(0), 0.2 + Math.cos(step) * 0.12 * pace], size: [0.22, 0.14, 0.27], fur: 0.09, pale: 0.55 },
        { at: [0.36, -0.98 + lift(Math.PI), 0.2 - Math.cos(step) * 0.12 * pace], size: [0.22, 0.14, 0.27], fur: 0.09, pale: 0.55 },
      ];
      const dir = (a: number, c: number): [number, number, number] => [a, c, Math.sqrt(Math.max(0, 1 - a * a - c * c))];
      const coat: Coat = { parts, yaw: s.yaw.x, pitch: s.pitch.x, roll: 0, sway: [s.sx.x * 1.6 + Math.sin(t * 1.7) * 0.05, s.sy.x, 0], touch: [mx, my, s.touch.x], marks: [dir(-0.36, 0.03), dir(0.36, 0.03), dir(0, -0.235)] };

      el.style.transform = x ? `translateX(${x.toFixed(1)}px)` : "";
      g.clearRect(0, 0, w, h);
      const air = Math.min(1, hop);
      g.fillStyle = `rgb(0 0 0 / ${0.22 - air * 0.12})`;
      g.beginPath(); g.ellipse(cx, foot, R * (0.72 - air * 0.2) * kx, R * 0.075, 0, 0, 7); g.fill();
      g.save();
      g.translate(cx, foot - R * 0.06 - (hop * 0.5 + bob) * R);
      g.rotate(s.roll.x);
      g.scale(kx, ky);
      g.translate(0, -R * 1.14);
      if (quality === 1 && furIsCostly()) quality = 0.33;
      const scale = (devicePixelRatio || 1) * (quality < 0.6 ? 0.75 : 1) * (quality < 0.3 ? 0.75 : 1), side = Math.min(w, h) * 1.1, px = Math.round(side * scale), fur = drawFur(coat, px, R / (side / 2), quality);
      if (fur) g.drawImage(fur, 0, 0, px, px, -side / 2, -side / 2, side, side);
      else plain(g, R, coat);
      const at = (a: number, c: number): Spot => {
        const d = dir(a, c), thin = 1 - 0.13 * d[1] - 0.05 * d[1] * d[1];
        const turn = (v: number[]) => { const [cy, sy, cp, sp] = [Math.cos(coat.yaw), Math.sin(coat.yaw), Math.cos(coat.pitch), Math.sin(coat.pitch)], X = cy * v[0]! + sy * v[2]!, Z = -sy * v[0]! + cy * v[2]!; return [X, cp * v[1]! + sp * Z, -sp * v[1]! + cp * Z]; };
        const P = turn([d[0] * BODY[0] * thin * 1.05, d[1] * BODY[1] * 1.05, d[2] * BODY[2] * thin * 1.05]), n = turn(d);
        return { x: P[0]! * R, y: -P[1]! * R, sx: Math.max(0.05, n[2]! / Math.hypot(n[0]!, n[2]!)), sy: Math.max(0.05, n[2]! / Math.hypot(n[1]!, n[2]!)), seen: n[2]! };
      };
      drawFace(g, R, face, mouth, [s.ex.x, s.ey.x], at);
      g.restore();

      if (asleep && !calm) zzz(g, cx + R * 0.7, foot - R * 2.3, R, t);
      if (pet > 0.55 && hearts.length < 3 && rnd() < dt * 2.2) hearts.push({ x: cx + (rnd() - 0.5) * R * 1.3, y: foot - R * 2.2, t: 0, w: rnd() * 6 });
      for (const o of hearts) { o.t += dt; heart(g, o.x + Math.sin(o.t * 3 + o.w) * R * 0.09, o.y - o.t * R * 0.5, R * 0.1, Math.min(1, o.t * 5) * Math.max(0, 1 - o.t / 1.5)); }
      while (hearts[0] && hearts[0].t > 1.5) hearts.shift();
      return !calm && seen && !document.hidden;
    });
    wake.current = l.wake;
    l.wake();

    const move = (e: PointerEvent) => {
      const r = el.getBoundingClientRect(), z = r.width / el.clientWidth || 1, [px, py] = [mouse.x, mouse.y];
      // `r` already contains the walk, so measure from the place where he started.
      [mouse.x, mouse.y] = [(e.clientX - r.left) / z + x, (e.clientY - r.top) / z];
      const d = Math.hypot(e.clientX - r.left - r.width / 2, e.clientY - r.top - r.height * 0.6);
      mouse.near = d < 380;
      mouse.over = d < r.width * 0.3;
      if (mouse.over) pet = Math.min(1.4, pet + Math.hypot(mouse.x - px, mouse.y - py) / 620);
    };
    const down = (e: PointerEvent) => { move(e); if (mouse.over && e.button === 0) { s.squash.v += 7; shock = 0.28; pet = 0; } };
    const up = () => { if (shock > 0) { hv = 4.6; joy = 1.8; now.current.onPoke?.(); } };
    const out = () => { mouse.near = mouse.over = false; };
    addEventListener("pointermove", move, { passive: true });
    addEventListener("pointerdown", down, { passive: true });
    addEventListener("pointerup", up, { passive: true });
    document.documentElement.addEventListener("pointerleave", out);
    document.addEventListener("visibilitychange", l.wake);
    const io = new IntersectionObserver(([e]) => { seen = !!e?.isIntersecting; if (seen) l.wake(); });
    io.observe(el);
    const mo = new MutationObserver(l.wake);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-animation"] });
    return () => { l.stop(); io.disconnect(); mo.disconnect(); removeEventListener("pointermove", move); removeEventListener("pointerdown", down); removeEventListener("pointerup", up); document.documentElement.removeEventListener("pointerleave", out); document.removeEventListener("visibilitychange", l.wake); };
  }, [props.size]);
  return <canvas ref={canvas} aria-hidden data-fluff={props.feeling} className={`pointer-events-none block shrink-0 ${props.className ?? ""}`} style={{ width: props.size, height: props.size }} />;
}

/** Without WebGL: the same body, smooth instead of furry. */
function plain(g: CanvasRenderingContext2D, R: number, c: Coat) {
  c.parts.forEach((p, i) => {
    const [x, y, a, b] = [p.at[0] * R, -p.at[1] * R, (p.size[0] + p.fur * 0.5) * R, (p.size[1] + p.fur * 0.5) * R];
    g.save(); g.translate(x, y); g.rotate(-(p.turn ?? 0));
    const s = g.createRadialGradient(-a * 0.3, -b * 0.4, 0, 0, 0, Math.max(a, b) * 1.1);
    s.addColorStop(0, "#ffd76a"); s.addColorStop(1, "#dc951f");
    g.fillStyle = s; g.beginPath(); g.ellipse(0, 0, a, b, 0, 0, 7); g.fill();
    if (!i) { g.fillStyle = "#fbe8c4"; g.beginPath(); g.ellipse(Math.sin(c.yaw) * R * 0.8, R * 0.22, R * 0.62, R * 0.55, 0, 0, 7); g.fill(); }
    g.restore();
  });
}
function heart(g: CanvasRenderingContext2D, x: number, y: number, r: number, a: number) {
  g.save(); g.globalAlpha = a; g.translate(x, y); g.fillStyle = "#ff7d6b";
  g.beginPath(); g.moveTo(0, r); g.bezierCurveTo(-r * 1.8, -r * 0.2, -r * 0.9, -r * 1.4, 0, -r * 0.5); g.bezierCurveTo(r * 0.9, -r * 1.4, r * 1.8, -r * 0.2, 0, r); g.fill();
  g.restore();
}
function zzz(g: CanvasRenderingContext2D, x: number, y: number, R: number, t: number) {
  g.save(); g.fillStyle = "#c9a24e"; g.textAlign = "center";
  for (let i = 0; i < 3; i++) { const u = (t * 0.32 + i / 3) % 1; g.globalAlpha = Math.sin(u * Math.PI) * 0.8; g.font = `700 ${R * (0.16 + u * 0.16)}px "Instrument Sans", sans-serif`; g.fillText("z", x + u * R * 0.35 + Math.sin(u * 7) * R * 0.05, y - u * R * 0.55); }
  g.restore();
}
