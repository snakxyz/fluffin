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

const PITCH = 10, SIZE = 7.5, GAP = 26;

/**
 * This computer's memory, drawn as cells to scale. Grey cells are in use right now, coloured
 * ones are what a model would take. It is the picture behind every compatibility rating.
 */
export function MemoryField({ regions, model, height = 118, className }: { regions: Region[]; model?: Compat | null; height?: number; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const state = useRef<{ cells: { x: number; y: number; c: RGB; to: RGB; wait: number }[]; key: string }>({ cells: [], key: "" });
  const names = useRef<HTMLDivElement>(null);
  const props = useRef({ regions, model });
  props.current = { regions, model };
  const run = useRef<{ wake: () => void; plan: (jump?: boolean) => void } | null>(null);

  useEffect(() => {
    const el = canvas.current!;
    const plan = (jump = false) => {
      const { regions: rs, model: m } = props.current;
      const w = el.clientWidth, rows = Math.floor((el.clientHeight + PITCH - SIZE) / PITCH);
      if (!w || rows < 1) return;
      const all = rs.reduce((a, r) => a + r.total, 0) || 1;
      const cols = Math.floor((w - GAP * (rs.length - 1) + PITCH - SIZE) / PITCH);
      const s = state.current;
      const key = `${w}|${rows}|${rs.map((r) => r.total)}`;
      const fresh = key !== s.key;
      const old = s.cells;
      const next: typeof s.cells = [];
      const [cell, used, accent, bad] = [color("cell"), color("used"), color("accent"), color("bad")];
      const panel = color("panel");
      // Weights, context and working memory fill the graphics part first, as the engine does.
      const parts = m ? [[m.weights, accent], [m.kvCache, mix(accent, panel, 0.38)], [m.overhead, mix(accent, panel, 0.62)]] as [number, RGB][] : [];
      let x0 = 0, n = 0, left = cols;
      rs.forEach((r, i) => {
        const rc = i === rs.length - 1 ? left : Math.max(2, Math.round((cols * r.total) / all));
        left -= rc;
        const per = r.total / (rc * rows);
        const last = i === rs.length - 1;
        let room = m ? (r.id === "gpu" ? m.onGpu : m.onRam) : 0;
        const busy = Math.round((r.used ?? 0) / per);
        let part = 0;
        for (let k = 0; k < rc * rows; k++) {
          let to = cell;
          if (k < busy) to = used;
          else if (room > per / 2) {
            while (part < parts.length && parts[part]![0] <= 0) part++;
            to = parts[part]?.[1] ?? accent;
            if (parts[part]) parts[part]![0] -= per;
            room -= per;
          }
          // What does not fit is shown at the very end of memory.
          if (last && k === rc * rows - 1 && m && room > per) for (let j = 0; j < Math.min(rows * 3, next.length); j++) next[next.length - 1 - j]!.to = bad;
          const col = (k / rows) | 0;
          const prev = old[n];
          const same = prev && prev.to[0] === to[0] && prev.to[1] === to[1] && prev.to[2] === to[2];
          next.push({ x: x0 + col * PITCH, y: el.clientHeight - SIZE - (k % rows) * PITCH, c: jump || still() ? to : fresh || !prev ? panel : prev.c, to, wait: same && !fresh ? prev.wait : fresh ? (x0 + col * PITCH) * 0.45 : Math.abs(k - busy) * (180 / (rc * rows)) });
          n++;
        }
        // Names sit under the part they belong to.
        const name = names.current?.children[i] as HTMLElement | undefined;
        if (name) name.style.width = `${rc * PITCH}px`;
        x0 += rc * PITCH + GAP;
      });
      s.cells = next;
      s.key = key;
      l.wake();
    };
    const l = loop((dt) => {
      const f = fit(el);
      if (!f) return false;
      const { g, w, h } = f;
      g.clearRect(0, 0, w, h);
      let moving = false;
      const k = 1 - Math.exp(-dt / 70);
      let fill = "";
      for (const c of state.current.cells) {
        if (c.wait > 0) {
          c.wait -= dt;
          moving = true;
        } else if (Math.abs(c.c[0] - c.to[0]) + Math.abs(c.c[1] - c.to[1]) + Math.abs(c.c[2] - c.to[2]) > 2) {
          c.c = mix(c.c, c.to, k);
          moving = true;
        } else c.c = c.to;
        const f2 = css(c.c);
        if (f2 !== fill) g.fillStyle = fill = f2;
        g.fillRect(c.x, c.y, SIZE, SIZE);
      }
      return moving;
    });
    run.current = { wake: l.wake, plan };
    const ro = new ResizeObserver(() => plan());
    ro.observe(el);
    const mo = new MutationObserver(() => plan(true));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => { l.stop(); ro.disconnect(); mo.disconnect(); };
  }, []);
  const sig = regions.map((r) => `${r.total}:${Math.round((r.used ?? 0) / 2 ** 27)}`).join();
  useEffect(() => run.current?.plan(), [sig, model]);

  const text = regions.map((r) => `${r.name}: ${bytes(r.total)}${r.used != null ? `, ${bytes(r.used)} in use` : ""}`).join(". ") + (model ? `. The model needs about ${bytes(model.total)}.` : "");
  return (
    <div className={className}>
      <canvas ref={canvas} role="img" aria-label={text} className="block w-full" style={{ height }} />
      <div ref={names} className="mt-2.5 flex text-sm" style={{ gap: GAP }}>
        {regions.map((r) => (
          <p key={r.id} className={"tnum min-w-fit shrink-0 whitespace-nowrap text-muted"}>
            <span className="text-text">{r.name}</span> {bytes(r.total)}
            {r.used != null && <span className="text-faint">, {bytes(r.used)} in use</span>}
          </p>
        ))}
      </div>
    </div>
  );
}
