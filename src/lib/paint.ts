/** Helpers for the canvas parts: theme colours as numbers, sharp pixels, and one shared frame loop. */
export type RGB = [number, number, number];
let theme = "";
let cache: Record<string, RGB> = {};
export function color(name: string): RGB {
  const t = document.documentElement.dataset.theme ?? "";
  if (t !== theme) [theme, cache] = [t, {}];
  return (cache[name] ??= parse(getComputedStyle(document.documentElement).getPropertyValue(`--${name}`)));
}
function parse(v: string): RGB {
  // The build shortens #ffffff to #fff.
  const h = v.trim().replace("#", "").replace(/^(.)(.)(.)$/, "$1$1$2$2$3$3");
  return h.length >= 6 ? [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)] : [128, 128, 128];
}
export const mix = (a: RGB, b: RGB, t: number): RGB => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
export const css = (c: RGB, a = 1) => `rgb(${c[0] | 0} ${c[1] | 0} ${c[2] | 0} / ${a})`;

export const still = () => document.documentElement.dataset.animation !== "full";

/** Size the canvas for the screen's real pixels. Returns the drawing context in CSS pixels. */
export function fit(c: HTMLCanvasElement): { g: CanvasRenderingContext2D; w: number; h: number } | null {
  const w = c.clientWidth, h = c.clientHeight, d = devicePixelRatio || 1;
  const g = c.getContext("2d");
  if (!g || !w || !h) return null;
  const [pw, ph] = [Math.round(w * d), Math.round(h * d)];
  if (c.width !== pw || c.height !== ph) [c.width, c.height] = [pw, ph];
  g.setTransform(d, 0, 0, d, 0, 0);
  return { g, w, h };
}

/** Runs only while something moves: return false from `frame` to rest, call `wake` to go again. */
export function loop(frame: (dt: number, now: number) => boolean) {
  let id = 0, last = 0;
  const tick = (now: number) => {
    const dt = last ? Math.min(50, now - last) : 16;
    last = now;
    if (frame(dt, now)) id = requestAnimationFrame(tick);
    else id = last = 0;
  };
  return { wake: () => { if (!id) id = requestAnimationFrame(tick); }, stop: () => { cancelAnimationFrame(id); id = last = 0; } };
}
