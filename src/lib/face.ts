/** The companion's face: how it looks for each feeling, and how it is drawn. */
export type Feeling = "calm" | "happy" | "excited" | "love" | "proud" | "curious" | "thinking" | "surprised" | "sad" | "worried" | "sleepy";

export interface Look {
  /** Eyelids: 1 is open, 0 shut. */
  open: number;
  /** Eyes squeezed into a smile. */
  beam: number;
  wide: number;
  /** Mouth corners: 1 up, -1 down. */
  smile: number;
  brow: number;
  /** Positive slants the brows into worry. */
  tilt: number;
  blush: number;
  /** Ears: 1 up, -1 hanging. */
  ears: number;
  /** Arms: 0 at the sides, 1 raised. */
  arms: number;
  /** Bounce and speed of small movements. */
  energy: number;
  roll: number;
}
const calm: Look = { open: 1, beam: 0, wide: 1, smile: 0.45, brow: 0, tilt: 0, blush: 0.35, ears: 0.4, arms: 0, energy: 0.5, roll: 0 };
export const LOOKS: Record<Feeling, Look> = {
  calm,
  happy: { ...calm, smile: 1, blush: 0.7, ears: 0.8, arms: 0.25, energy: 1, brow: 0.3 },
  excited: { ...calm, wide: 1.12, smile: 1, blush: 0.8, ears: 1, arms: 1, energy: 1.7, brow: 0.7 },
  love: { ...calm, beam: 1, smile: 1, blush: 1, ears: 0.7, arms: 0.45, energy: 0.8, roll: 0.09 },
  proud: { ...calm, beam: 1, smile: 0.8, blush: 0.6, ears: 0.9, arms: 0.1, energy: 0.6, brow: 0.4 },
  curious: { ...calm, wide: 1.08, smile: 0.25, ears: 0.9, brow: 0.7, energy: 0.6, roll: 0.16 },
  thinking: { ...calm, open: 0.82, smile: 0.05, ears: 0.5, arms: 0.3, energy: 0.5, brow: 0.35, tilt: -0.2, roll: -0.08, blush: 0.25 },
  surprised: { ...calm, wide: 1.22, smile: 0, ears: 1, brow: 1, arms: 0.5, energy: 0.8 },
  sad: { ...calm, open: 0.72, smile: -0.8, ears: -0.9, brow: 0.1, tilt: 1, blush: 0.2, energy: 0.2, roll: 0.06 },
  worried: { ...calm, open: 0.95, smile: -0.35, ears: -0.4, brow: 0.35, tilt: 0.8, energy: 0.5, arms: 0.3 },
  sleepy: { ...calm, open: 0, smile: 0.25, ears: -0.5, energy: 0.15, blush: 0.45, roll: 0.07 },
};

/** Mouth shape while speaking: each value from 0 to 1. */
export interface Mouth { open: number; wide: number; round: number; teeth: number }
export const SHUT: Mouth = { open: 0, wide: 0, round: 0, teeth: 0 };

const INK = "#2c1a10", HOT = "#7a2f2a", TONGUE = "#e8806f";

/** Where a point on the body, given as angles, ends up after the head has turned. */
export type Spot = { x: number; y: number; sx: number; sy: number; seen: number };

/** `r` is the body radius in pixels; `at` places features on the turned body. */
export function drawFace(g: CanvasRenderingContext2D, r: number, l: Look, m: Mouth, look: [number, number], at: (x: number, y: number) => Spot) {
  g.lineCap = g.lineJoin = "round";
  const put = (x: number, y: number, draw: () => void) => {
    const s = at(x, y);
    if (s.seen < 0.12) return;
    g.save();
    g.globalAlpha *= Math.min(1, (s.seen - 0.12) * 5);
    g.translate(s.x, s.y);
    g.scale(s.sx, s.sy);
    draw();
    g.restore();
  };
  for (const k of [-1, 1]) {
    put(k * 0.56, -0.2, () => {
      const b = g.createRadialGradient(0, 0, 0, 0, 0, r * 0.17);
      b.addColorStop(0, `rgb(255 120 90 / ${0.5 * l.blush})`);
      b.addColorStop(1, "rgb(255 120 90 / 0)");
      g.fillStyle = b;
      g.beginPath(); g.ellipse(0, 0, r * 0.17, r * 0.12, 0, 0, 7); g.fill();
    });
    put(k * 0.36, 0.03, () => {
      const w = r * 0.135 * l.wide, h = r * 0.18 * l.wide;
      if (l.beam > 0.55 || l.open < 0.16) {
        // Shut in joy the lids arch up; asleep they hang down.
        const up = l.beam > 0.55 ? 1 : -1;
        g.strokeStyle = INK; g.lineWidth = r * 0.05;
        g.beginPath(); g.moveTo(-w, up * h * 0.26); g.quadraticCurveTo(0, -up * h * 0.62, w, up * h * 0.26); g.stroke();
        return;
      }
      g.save();
      g.beginPath(); g.ellipse(0, 0, w, h, 0, 0, 7); g.clip();
      const e = g.createRadialGradient(look[0] * w * 0.3, h * 0.45 - look[1] * h * 0.2, 0, 0, 0, h * 1.25);
      e.addColorStop(0, "#7a4a28"); e.addColorStop(0.5, "#3a2114"); e.addColorStop(1, "#1d100a");
      g.fillStyle = e; g.fillRect(-w, -h, w * 2, h * 2);
      const [px, py] = [look[0] * w * 0.22, -look[1] * h * 0.16];
      g.fillStyle = "#fff";
      g.beginPath(); g.ellipse(-w * 0.3 + px, -h * 0.4 + py, w * 0.36, h * 0.27, -0.3, 0, 7); g.fill();
      g.globalAlpha *= 0.75;
      g.beginPath(); g.arc(w * 0.34 + px, h * 0.36 + py, w * 0.15, 0, 7); g.fill();
      g.globalAlpha /= 0.75;
      // Lids: fur coloured, with a soft dark edge.
      const cut = (1 - l.open) * h * 1.15 + l.beam * h * 0.5, low = l.beam * h * 0.9;
      const lid = (y: number, dir: number, slant: number) => { g.beginPath(); g.moveTo(-w * 1.2, dir * h * 1.3); g.lineTo(-w * 1.2, y + slant); g.quadraticCurveTo(0, y - dir * h * 0.16, w * 1.2, y - slant); g.lineTo(w * 1.2, dir * h * 1.3); g.closePath(); g.fillStyle = "#fbe6bd"; g.fill(); g.strokeStyle = INK; g.lineWidth = r * 0.022; g.stroke(); };
      if (cut > 0.5) lid(-h + cut, -1, -k * l.tilt * h * 0.16);
      if (low > 0.5) lid(h - low, 1, 0);
      g.restore();
    });
    put(k * 0.37, 0.33 + l.brow * 0.07, () => {
      const w = r * 0.075, s = -k * l.tilt * r * 0.045;
      g.strokeStyle = "rgb(150 88 24 / 0.9)"; g.lineWidth = r * 0.036;
      g.beginPath(); g.moveTo(-w, s); g.quadraticCurveTo(0, -r * 0.035, w, -s); g.stroke();
    });
  }
  put(0, -0.235, () => {
    const w = r * (0.085 + m.wide * 0.055 - m.round * 0.045 + Math.max(0, l.smile) * 0.03);
    if (m.open < 0.06) {
      // A small w-shaped smile, or a simple downward curve.
      g.strokeStyle = INK; g.lineWidth = r * 0.032;
      g.beginPath();
      if (l.smile > 0.1) { const d = r * 0.06 * l.smile; g.moveTo(-w, -d * 0.25); g.quadraticCurveTo(-w * 0.55, d, 0, 0); g.quadraticCurveTo(w * 0.55, d, w, -d * 0.25); }
      else { g.moveTo(-w * 0.8, -l.smile * r * 0.035); g.quadraticCurveTo(0, l.smile * r * 0.05, w * 0.8, -l.smile * r * 0.035); }
      g.stroke();
      return;
    }
    const h = r * (0.03 + m.open * 0.17), up = Math.max(0, l.smile) * (1 - m.round) * r * 0.035, dn = Math.max(0, -l.smile) * r * 0.03;
    const top = -h * (0.25 + m.round * 0.3);
    const path = new Path2D();
    path.moveTo(-w, -up + dn);
    path.bezierCurveTo(-w * 0.6, top - up * 0.2, w * 0.6, top - up * 0.2, w, -up + dn);
    path.bezierCurveTo(w * 1.02, h * 0.95, w * 0.5, h * 1.25, 0, h * 1.25);
    path.bezierCurveTo(-w * 0.5, h * 1.25, -w * 1.02, h * 0.95, -w, -up + dn);
    g.save();
    g.fillStyle = HOT; g.fill(path);
    g.clip(path);
    g.fillStyle = TONGUE; g.beginPath(); g.ellipse(0, h * 1.25, w * 0.78, h * 0.62, 0, 0, 7); g.fill();
    if (m.teeth > 0.3) { g.globalAlpha *= Math.min(1, m.teeth * 1.4); g.fillStyle = "#fffaf0"; g.beginPath(); g.ellipse(0, top * 0.75, w * 0.85, h * 0.36, 0, 0, 7); g.fill(); }
    g.restore();
    g.strokeStyle = INK; g.lineWidth = r * 0.026; g.stroke(path);
  });
}
