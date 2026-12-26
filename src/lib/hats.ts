export const HATS = { none: "No hat", beanie: "Beanie", party: "Party hat", top: "Top hat", crown: "Crown", flower: "Flower" } as const;
type G = CanvasRenderingContext2D;

function shade(g: G, w: number, light: string, mid: string, dark: string) {
  const s = g.createLinearGradient(-w, 0, w, 0);
  s.addColorStop(0, mid); s.addColorStop(0.32, light); s.addColorStop(0.62, mid); s.addColorStop(1, dark);
  return s;
}
function band(g: G, w: number, tall: number, y: number, curve: number) {
  g.beginPath();
  g.moveTo(-w, y - tall);
  g.lineTo(-w, y);
  g.bezierCurveTo(-w * 0.6, y + curve, w * 0.6, y + curve, w, y);
  g.lineTo(w, y - tall);
  g.bezierCurveTo(w * 0.6, y - tall + curve, -w * 0.6, y - tall + curve, -w, y - tall);
  g.closePath();
}
function pompom(g: G, x: number, y: number, r: number, light: string, dark: string) {
  const s = g.createRadialGradient(x - r * 0.35, y - r * 0.4, r * 0.1, x, y, r * 1.15);
  s.addColorStop(0, light); s.addColorStop(1, dark);
  g.fillStyle = s;
  g.beginPath();
  for (let i = 0; i <= 44; i++) { const a = (i / 44) * Math.PI * 2, d = r * (i % 2 ? 1.06 : 0.92); g.lineTo(x + Math.cos(a) * d, y + Math.sin(a) * d); }
  g.fill();
}

export function drawHat(g: G, hat: string, R: number, x: number, y: number, lean: number, yaw: number, pitch: number) {
  g.save();
  g.translate(x, y);
  g.rotate(lean);
  const u = R, bend = u * (0.1 + Math.max(-0.05, pitch * 0.25)), turn = yaw * u * 0.3;
  if (hat === "beanie") {
    g.scale(0.84, 0.94);
    g.fillStyle = shade(g, u * 0.62, "#5f7fb8", "#44639c", "#2c4270");
    g.beginPath();
    g.moveTo(-u * 0.6, u * 0.16);
    g.bezierCurveTo(-u * 0.6, -u * 0.52, -u * 0.24, -u * 0.6, 0, -u * 0.6);
    g.bezierCurveTo(u * 0.24, -u * 0.6, u * 0.6, -u * 0.52, u * 0.6, u * 0.16);
    g.closePath(); g.fill();
    g.save(); g.clip(); g.strokeStyle = "rgb(16 28 56 / .28)"; g.lineWidth = u * 0.02;
    for (let i = -4; i <= 4; i++) { g.beginPath(); g.moveTo(i * u * 0.145 + turn * 0.4, u * 0.2); g.quadraticCurveTo(i * u * 0.15 + turn * 0.4, -u * 0.3, i * u * 0.03, -u * 0.62); g.stroke(); }
    g.restore();
    g.fillStyle = shade(g, u * 0.66, "#f6efe1", "#dccfb6", "#a99a7d");
    band(g, u * 0.65, u * 0.2, u * 0.2, bend); g.fill();
    pompom(g, turn * 0.1, -u * 0.68, u * 0.15, "#fffaf0", "#cdbf9f");
  } else if (hat === "party") {
    const tip = -u * 0.86;
    g.beginPath(); g.moveTo(0, tip); g.lineTo(-u * 0.36, u * 0.08); g.bezierCurveTo(-u * 0.2, u * 0.08 + bend, u * 0.2, u * 0.08 + bend, u * 0.36, u * 0.08); g.closePath();
    g.fillStyle = shade(g, u * 0.36, "#ff8f7a", "#ea6450", "#a83a2c"); g.fill();
    g.save(); g.clip(); g.strokeStyle = "#ffe9b8"; g.lineWidth = u * 0.07;
    for (let i = 0; i < 4; i++) { const b = tip + u * (0.3 + i * 0.25); g.beginPath(); g.moveTo(-u * 0.5, b + u * 0.12); g.lineTo(u * 0.5, b - u * 0.1); g.stroke(); }
    g.restore();
    pompom(g, 0, tip, u * 0.1, "#fff6da", "#e8b94e");
  } else if (hat === "top") {
    g.fillStyle = shade(g, u * 0.72, "#4a4a52", "#26262b", "#121215");
    g.beginPath(); g.ellipse(0, u * 0.05, u * 0.7, u * 0.15 + bend * 0.4, 0, 0, 7); g.fill();
    g.fillStyle = shade(g, u * 0.46, "#55555e", "#2c2c32", "#151518");
    g.beginPath(); g.moveTo(-u * 0.4, u * 0.02); g.bezierCurveTo(-u * 0.38, -u * 0.3, -u * 0.43, -u * 0.55, -u * 0.46, -u * 0.7); g.lineTo(u * 0.46, -u * 0.7); g.bezierCurveTo(u * 0.43, -u * 0.55, u * 0.38, -u * 0.3, u * 0.4, u * 0.02); g.bezierCurveTo(u * 0.2, u * 0.02 + bend, -u * 0.2, u * 0.02 + bend, -u * 0.4, u * 0.02); g.fill();
    g.fillStyle = "#34343b"; g.beginPath(); g.ellipse(0, -u * 0.7, u * 0.46, u * 0.08, 0, 0, 7); g.fill();
    g.fillStyle = shade(g, u * 0.42, "#ffd86f", "#e5ad33", "#a87614");
    band(g, u * 0.4, u * 0.13, 0, bend); g.fill();
  } else if (hat === "crown") {
    const w = u * 0.46, low = u * 0.08, mid = -u * 0.16, high = -u * 0.46;
    g.fillStyle = shade(g, w, "#ffe9a0", "#edb93c", "#a9761a");
    g.beginPath(); g.moveTo(-w, low); g.lineTo(-w * 1.08, high * 0.86);
    for (let i = 0; i < 4; i++) { const a = -w * 1.08 + ((i + 0.5) / 4) * w * 2.16, b = -w * 1.08 + ((i + 1) / 4) * w * 2.16; g.lineTo(a, mid); g.lineTo(b, i === 3 ? high * 0.86 : i === 1 ? high * 1.12 : high); }
    g.lineTo(w, low); g.bezierCurveTo(w * 0.5, low + bend, -w * 0.5, low + bend, -w, low); g.closePath(); g.fill();
    ["#e4574b", "#4c86c6", "#e4574b"].forEach((c, i) => { g.fillStyle = c; g.beginPath(); g.ellipse((i - 1) * w * 0.55 + turn * 0.3, u * 0.01 + (i === 1 ? bend * 0.6 : bend * 0.35), u * 0.052, u * 0.062, 0, 0, 7); g.fill(); g.fillStyle = "rgb(255 255 255 / .6)"; g.beginPath(); g.arc((i - 1) * w * 0.55 + turn * 0.3 - u * 0.015, (i === 1 ? bend * 0.6 : bend * 0.35) - u * 0.01, u * 0.014, 0, 7); g.fill(); });
  } else if (hat === "flower") {
    const fx = u * 0.4 + turn * 0.5, fy = u * 0.06;
    g.fillStyle = "#6fae63";
    for (const k of [-1, 1]) { g.save(); g.translate(fx, fy); g.rotate(k * 1.15 + 0.2); g.beginPath(); g.ellipse(0, -u * 0.26, u * 0.07, u * 0.15, 0, 0, 7); g.fill(); g.restore(); }
    for (let i = 0; i < 5; i++) {
      g.save(); g.translate(fx, fy); g.rotate((i / 5) * Math.PI * 2 + 0.2);
      const s = g.createLinearGradient(0, 0, 0, -u * 0.27); s.addColorStop(0, "#f0a3b6"); s.addColorStop(1, "#fff1f3");
      g.fillStyle = s; g.beginPath(); g.ellipse(0, -u * 0.14, u * 0.105, u * 0.135, 0, 0, 7); g.fill(); g.restore();
    }
    pompom(g, fx, fy, u * 0.075, "#ffe58c", "#e2a52c");
  }
  g.restore();
}
