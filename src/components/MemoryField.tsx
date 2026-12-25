import { useEffect, useRef } from "react";
import { bytes } from "../lib/format";
import { color, css, fit, loop, mix, still, type RGB } from "../lib/paint";
import type { Compat, Hardware, Sample } from "../lib/types";

export interface Region { id: "gpu" | "ram"; name: string; total: number; used: number | null }

/** Memory a model could use: graphics cards worth using, then system memory. */
export function regions(h: Hardware, live: Sample | null = null): Region[] {
  const out: Region[] = [];
  const cards = h.gpus.filter((g) => g.kind !== "integrated" && (g.vramTotal ?? 0) >= 2 * 1024 ** 3);
  if (cards.length) {
    const used = cards.map((c) => live?.gpus.find((x) => x.name === c.name)?.vramUsed ?? c.vramUsed);
    out.push({ id: "gpu", name: "Graphics memory", total: cards.reduce((a, c) => a + (c.vramTotal ?? 0), 0), used: used.every((u) => u != null) ? used.reduce<number>((a, u) => a + (u ?? 0), 0) : null });
  }
  if (h.memory.total) out.push({ id: "ram", name: "System memory", total: h.memory.total, used: live?.ramUsed ?? h.memory.used });
  return out;
}

const PITCH = 7, WIDTH = 4, ROW = 34, SPACE = 7, GAP = 28;
interface Cell { x: number; y: number; c: RGB; to: RGB; len: number; goal: number; v: number; wait: number; what: string }

/**
 * This computer's memory, drawn as bars to scale. Short bars are free, grey ones are in use
 * right now, and the coloured ones are what a model would take. It is the picture behind
 * every compatibility rating. Point at it to see what a part is.
 */
export function MemoryField({ regions, model, rows = 4, className, inset = 0, busy }: { regions: Region[]; model?: Compat | null; rows?: number; className?: string; inset?: number; busy?: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const names = useRef<HTMLDivElement>(null);
  const label = useRef<HTMLDivElement>(null);
  const props = useRef({ regions, model, busy });
  props.current = { regions, model, busy };
  const run = useRef<{ wake: () => void; plan: (jump?: boolean) => void } | null>(null);

  useEffect(() => {
    const el = canvas.current!;
    let cells: Cell[] = [], key = "";
    const mouse = { x: -1e4, y: 0, on: 0 };
    const plan = (jump = false) => {
      const { regions: rs, model: m } = props.current;
      const w = el.clientWidth;
      if (!w) return;
      const all = rs.reduce((a, r) => a + r.total, 0) || 1;
      const cols = Math.floor((w - GAP * (rs.length - 1) + PITCH - WIDTH) / PITCH);
      const k0 = `${w}|${rs.map((r) => r.total)}`;
      const fresh = key !== k0, first = !cells.length;
      const old = cells, next: Cell[] = [];
      const [cell, used, accent, bad, bg] = [color("cell"), color("used"), color("accent"), color("bad"), color("bg")];
      // Weights, context and working memory fill the graphics part first, as the engine does.
      const parts = m ? [[m.weights, accent, "Model"], [m.kvCache, mix(accent, bg, 0.32), "Conversation"], [m.overhead, mix(accent, bg, 0.55), "Working memory"]] as [number, RGB, string][] : [];
      let x0 = 0, n = 0, left = cols, part = 0;
      rs.forEach((r, i) => {
        const last = i === rs.length - 1;
        const rc = last ? left : Math.max(2, Math.round((cols * r.total) / all));
        left -= rc;
        const count = rc * rows, per = r.total / count;
        let room = m ? (r.id === "gpu" ? m.onGpu : m.onRam) : 0;
        const taken = Math.round((r.used ?? 0) / per);
        const over = last && m ? Math.max(0, room - (count - taken) * per) : 0;
        for (let k = 0; k < count; k++) {
          let to = cell, goal = 0.24, what = "Free";
          if (k < taken) [to, goal, what] = [used, 1, "In use now"];
          else if (room > per / 2) {
            while (part < parts.length && parts[part]![0] <= per / 2) part++;
            const p = parts[Math.min(part, parts.length - 1)];
            [to, goal, what] = [p?.[1] ?? accent, 1, p?.[2] ?? "Model"];
            if (p) p[0] -= per;
            room -= per;
          }
          // What does not fit is shown at the very end of memory.
          if (over > per && k >= count - Math.min(rows * 6, count)) [to, goal, what] = [bad, 1, "Does not fit"];
          const col = (k / rows) | 0, x = x0 + col * PITCH;
          const prev = old[n++];
          const still0 = jump || still();
          const same = prev && prev.goal === goal && prev.to[0] === to[0] && prev.to[1] === to[1];
          next.push({ x, y: (rows - 1 - (k % rows)) * ROW, c: still0 ? to : prev?.c ?? cell, to, len: still0 ? goal : prev?.len ?? 0, goal, v: prev?.v ?? 0, what: `${what}, ${r.name.toLowerCase()}`,
            wait: still0 ? 0 : first ? x * 0.55 : same && !fresh ? prev.wait : Math.max(0, k - taken) * (260 / count) });
        }
        // Names sit under the part they belong to.
        const name = names.current?.children[i] as HTMLElement | undefined;
        if (name) name.style.width = `${rc * PITCH}px`;
        x0 += rc * PITCH + GAP;
      });
      cells = next;
      key = k0;
      l.wake();
    };
    const l = loop((dt, now) => {
      const f = fit(el);
      if (!f) return false;
      const { g, w, h } = f;
      g.clearRect(0, 0, w, h);
      const calm = still(), s = Math.min(dt, 32) / 1000, k = 1 - Math.exp(-dt / 80), tall = ROW - SPACE;
      const near = mouse.x > -1e3 ? 1 : 0;
      mouse.on += (near - mouse.on) * (1 - Math.exp(-dt / 90));
      const talk = !!props.current.busy && !calm;
      let moving = talk || Math.abs(near - mouse.on) > 0.01, fill = "";
      for (const c of cells) {
        let goal = c.goal;
        if (goal < 1 && mouse.on > 0.01) {
          const dx = (c.x - mouse.x) / 58, dy = (c.y + tall / 2 - mouse.y) / 48, d = dx * dx + dy * dy;
          if (d < 6) goal += (1 - goal) * 0.8 * Math.exp(-d) * mouse.on;
        } else if (talk && goal === 1 && c.what.startsWith("Model")) goal = 0.72 + 0.28 * Math.sin(now / 210 + c.x * 0.035 + c.y);
        if (c.wait > 0) { c.wait -= dt; moving = true; }
        else if (calm) [c.len, c.c] = [c.goal, c.to];
        else {
          c.v += ((goal - c.len) * 260 - c.v * 21) * s;
          c.len += c.v * s;
          if (Math.abs(goal - c.len) + Math.abs(c.v) * 0.1 > 0.004) moving = true;
          else c.len = goal;
          if (Math.abs(c.c[0] - c.to[0]) + Math.abs(c.c[1] - c.to[1]) + Math.abs(c.c[2] - c.to[2]) > 2) { c.c = mix(c.c, c.to, k); moving = true; } else c.c = c.to;
        }
        const f2 = css(c.c);
        if (f2 !== fill) g.fillStyle = fill = f2;
        const t = Math.max(0, c.len) * tall;
        g.fillRect(c.x, c.y + tall - t, WIDTH, t);
      }
      return moving;
    });
    const move = (e: PointerEvent) => {
      const r = el.getBoundingClientRect(), z = r.width / el.clientWidth || 1;
      [mouse.x, mouse.y] = [(e.clientX - r.left) / z, (e.clientY - r.top) / z];
      l.wake();
      const hit = cells.find((c) => mouse.x >= c.x - 2 && mouse.x < c.x + PITCH && mouse.y >= c.y && mouse.y < c.y + ROW);
      const b = label.current!;
      b.style.opacity = hit ? "1" : "0";
      if (!hit) return;
      b.textContent = hit.what;
      b.style.transform = `translate3d(${Math.min(el.clientWidth - b.offsetWidth, Math.max(0, mouse.x - b.offsetWidth / 2))}px, -30px, 0)`;
    };
    const leave = () => { mouse.x = -1e4; label.current!.style.opacity = "0"; l.wake(); };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    run.current = { wake: l.wake, plan };
    const ro = new ResizeObserver(() => plan());
    ro.observe(el);
    const mo = new MutationObserver(() => plan(true));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => { l.stop(); ro.disconnect(); mo.disconnect(); el.removeEventListener("pointermove", move); el.removeEventListener("pointerleave", leave); };
  }, [rows]);
  const sig = regions.map((r) => `${r.total}:${Math.round((r.used ?? 0) / 2 ** 27)}`).join();
  useEffect(() => run.current?.plan(), [sig, model]);
  useEffect(() => run.current?.wake(), [busy]);

  const text = regions.map((r) => `${r.name}: ${bytes(r.total)}${r.used != null ? `, ${bytes(r.used)} in use` : ""}`).join(". ") + (model ? `. The model needs about ${bytes(model.total)}.` : "");
  return (
    <div className={`relative ${className ?? ""}`}>
      <div ref={label} aria-hidden className="pointer-events-none absolute top-0 left-0 z-10 rounded-md bg-text px-2 py-0.5 text-xs font-medium whitespace-nowrap text-bg opacity-0 transition-opacity duration-150" />
      <canvas ref={canvas} role="img" aria-label={text} className="block w-full" style={{ height: rows * ROW - SPACE }} />
      <div ref={names} className="mt-3 flex text-sm" style={{ gap: GAP, paddingInline: inset }}>
        {regions.map((r) => (
          <p key={r.id} className="tnum min-w-fit shrink-0 whitespace-nowrap text-muted">
            <span className="font-medium text-text">{r.name}</span> {bytes(r.total)}
            {r.used != null && <span className="text-faint">, {bytes(r.used)} in use</span>}
          </p>
        ))}
      </div>
    </div>
  );
}
