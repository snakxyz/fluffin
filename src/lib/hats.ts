// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
export const HATS = { none: "No hat", beanie: "Beanie", party: "Party hat", top: "Top hat", crown: "Crown", flower: "Flower", bow: "Bow", headphones: "Headphones", chef: "Chef's hat", cowboy: "Cowboy hat", wizard: "Wizard hat", santa: "Winter hat" } as const;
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
  } else if (hat === "bow") {
    const fx = u * 0.34 + turn * 0.5, fy = u * 0.02;
    g.translate(fx, fy); g.rotate(0.3);
    for (const k of [-1, 1]) {
      const s = g.createLinearGradient(0, -u * 0.2, 0, u * 0.2); s.addColorStop(0, "#f58ba0"); s.addColorStop(1, "#c14a66");
      g.fillStyle = s; g.beginPath(); g.moveTo(0, 0); g.bezierCurveTo(k * u * 0.12, -u * 0.26, k * u * 0.4, -u * 0.26, k * u * 0.38, 0); g.bezierCurveTo(k * u * 0.4, u * 0.24, k * u * 0.12, u * 0.2, 0, 0); g.fill();
      g.strokeStyle = "rgb(110 26 50 / .4)"; g.lineWidth = u * 0.018; g.beginPath(); g.moveTo(k * u * 0.07, 0); g.quadraticCurveTo(k * u * 0.17, -u * 0.05, k * u * 0.25, -u * 0.06); g.stroke();
    }
    g.fillStyle = "#e7708a"; g.beginPath(); g.ellipse(0, 0, u * 0.075, u * 0.095, 0, 0, 7); g.fill();
  } else if (hat === "headphones") {
    g.strokeStyle = shade(g, u * 0.9, "#5a5a63", "#33333a", "#1b1b1f"); g.lineWidth = u * 0.11; g.lineCap = "round";
    g.beginPath(); g.moveTo(-u * 0.97, u * 0.84); g.bezierCurveTo(-u * 1.04, -u * 0.36, u * 1.04, -u * 0.36, u * 0.97, u * 0.84); g.stroke();
    for (const k of [-1, 1]) {
      const cx = k * u * 0.99 + turn * 0.15;
      g.fillStyle = "#d9d3c7"; g.beginPath(); g.ellipse(cx - k * u * 0.08, u * 0.87, u * 0.12, u * 0.25, 0, 0, 7); g.fill();
      const s = g.createLinearGradient(cx - u * 0.12, 0, cx + u * 0.12, 0); s.addColorStop(0, "#4b4b54"); s.addColorStop(1, "#24242a");
      g.fillStyle = s; g.beginPath(); g.ellipse(cx + k * u * 0.03, u * 0.87, u * 0.12, u * 0.22, 0, 0, 7); g.fill();
      g.fillStyle = "#ea7a50"; g.beginPath(); g.ellipse(cx + k * u * 0.06, u * 0.87, u * 0.04, u * 0.08, 0, 0, 7); g.fill();
    }
  } else if (hat === "chef") {
    for (const [x0, y0, r] of [[-0.3, -0.42, 0.24], [0.3, -0.42, 0.24], [0, -0.52, 0.29]] as const) {
      const s = g.createRadialGradient(u * (x0 - 0.08), u * (y0 - 0.1), 0, u * x0, u * y0, u * r * 1.2); s.addColorStop(0, "#ffffff"); s.addColorStop(1, "#d8d4cb");
      g.fillStyle = s; g.beginPath(); g.arc(u * x0, u * y0, u * r, 0, 7); g.fill();
    }
    g.fillStyle = shade(g, u * 0.42, "#ffffff", "#efece5", "#c6c1b5"); band(g, u * 0.4, u * 0.44, u * 0.06, bend); g.fill();
    g.strokeStyle = "rgb(120 112 96 / .25)"; g.lineWidth = u * 0.016;
    for (let i = -2; i <= 2; i++) { g.beginPath(); g.moveTo(i * u * 0.14 + turn * 0.3, -u * 0.3); g.lineTo(i * u * 0.14 + turn * 0.3, u * 0.06 + bend * 0.6); g.stroke(); }
  } else if (hat === "cowboy") {
    g.fillStyle = shade(g, u * 0.9, "#b98452", "#8f5f36", "#5c3a1f");
    g.beginPath(); g.moveTo(-u * 0.92, -u * 0.16); g.bezierCurveTo(-u * 0.6, u * 0.16, -u * 0.4, u * 0.1 + bend, 0, u * 0.1 + bend); g.bezierCurveTo(u * 0.4, u * 0.1 + bend, u * 0.6, u * 0.16, u * 0.92, -u * 0.16); g.bezierCurveTo(u * 0.6, u * 0.02, u * 0.4, -u * 0.08, 0, -u * 0.08); g.bezierCurveTo(-u * 0.4, -u * 0.08, -u * 0.6, u * 0.02, -u * 0.92, -u * 0.16); g.fill();
    g.fillStyle = shade(g, u * 0.48, "#c69260", "#9c6a3e", "#694325");
    g.beginPath(); g.moveTo(-u * 0.44, u * 0.02); g.bezierCurveTo(-u * 0.44, -u * 0.35, -u * 0.34, -u * 0.58, -u * 0.2, -u * 0.56); g.quadraticCurveTo(0, -u * 0.44, u * 0.2, -u * 0.56); g.bezierCurveTo(u * 0.34, -u * 0.58, u * 0.44, -u * 0.35, u * 0.44, u * 0.02); g.bezierCurveTo(u * 0.2, u * 0.02 + bend, -u * 0.2, u * 0.02 + bend, -u * 0.44, u * 0.02); g.fill();
    g.fillStyle = "#4a2d17"; band(g, u * 0.44, u * 0.09, u * 0.02, bend); g.fill();
  } else if (hat === "wizard" || hat === "santa") {
    const cold = hat === "santa", tip: [number, number] = cold ? [u * 0.62, -u * 0.34] : [u * 0.1, -u * 0.98];
    if (!cold) { g.fillStyle = shade(g, u * 0.8, "#5b549c", "#3d3777", "#262150"); g.beginPath(); g.ellipse(0, u * 0.07, u * 0.8, u * 0.15 + bend * 0.4, 0, 0, 7); g.fill(); }
    g.fillStyle = cold ? shade(g, u * 0.6, "#e8604f", "#c93f33", "#8d251d") : shade(g, u * 0.46, "#6f67b6", "#49428a", "#2d2860");
    g.beginPath();
    if (cold) { g.moveTo(-u * 0.56, u * 0.1); g.bezierCurveTo(-u * 0.5, -u * 0.55, u * 0.2, -u * 0.85, tip[0], tip[1]); g.bezierCurveTo(u * 0.44, -u * 0.36, u * 0.54, -u * 0.1, u * 0.56, u * 0.1); }
    else { g.moveTo(-u * 0.44, u * 0.06); g.bezierCurveTo(-u * 0.3, -u * 0.3, -u * 0.14, -u * 0.7, tip[0], tip[1]); g.bezierCurveTo(u * 0.12, -u * 0.66, u * 0.32, -u * 0.3, u * 0.44, u * 0.06); }
    g.bezierCurveTo(u * 0.2, u * 0.08 + bend, -u * 0.2, u * 0.08 + bend, cold ? -u * 0.56 : -u * 0.44, cold ? u * 0.1 : u * 0.06); g.fill();
    if (cold) { g.fillStyle = shade(g, u * 0.64, "#ffffff", "#ece8df", "#bdb7aa"); band(g, u * 0.61, u * 0.19, u * 0.2, bend); g.fill(); pompom(g, tip[0], tip[1] + u * 0.04, u * 0.13, "#ffffff", "#cfcabd"); }
    else {
      g.fillStyle = "#e9b949"; band(g, u * 0.43, u * 0.1, u * 0.05, bend); g.fill();
      for (const [x0, y0, r] of [[-0.1, -0.24, 0.075], [0.15, -0.42, 0.055], [0.02, -0.64, 0.04]] as const) { g.beginPath(); for (let i = 0; i < 10; i++) { const a = (i / 10) * Math.PI * 2 - Math.PI / 2, d = u * r * (i % 2 ? 0.45 : 1); g.lineTo(u * x0 + turn * 0.2 + Math.cos(a) * d, u * y0 + Math.sin(a) * d); } g.fill(); }
    }
  }
  g.restore();
}
