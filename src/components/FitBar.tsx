import { bytes } from "../lib/format";
import type { Compat } from "../lib/types";
import { cx } from "./ui";

/**
 * This computer's memory drawn to scale: graphics memory first, then system memory, with
 * the model laid over it. The one picture that explains every compatibility rating.
 */
export function FitBar({ compat: c, detailed, tall }: { compat: Compat; detailed?: boolean; tall?: boolean }) {
  const machine = c.vramUsable + c.ramUsable;
  if (!c.total || !machine) return <div className={cx("ticks bg-cell", tall ? "h-14" : detailed ? "h-10" : "h-3")} />;
  // Processor-only models skip graphics memory, so they start in the system part.
  const start = c.mode === "cpu" ? c.vramUsable : 0;
  const over = start + c.total > machine;
  const scale = Math.max(machine, start + c.total);
  const pct = (n: number) => `${(n / scale) * 100}%`;
  const parts = [
    { n: c.weights, cls: "bg-accent", name: "Model" },
    { n: c.kvCache, cls: "bg-accent/60", name: `Context (${c.context.toLocaleString("en")} tokens)` },
    { n: c.overhead, cls: "bg-accent/35", name: "Working memory" },
  ];
  const text = `Needs about ${bytes(c.total)}. This computer has ${c.vramUsable ? `${bytes(c.vramUsable)} of graphics memory and ` : ""}${bytes(c.ramUsable)} of system memory usable for models.`;
  return (
    <div>
      <div role="img" aria-label={text} title={text} className={cx("ticks relative flex w-full items-end gap-[6px]", tall ? "h-14" : detailed ? "h-10" : "h-3")}>
        {c.vramUsable > 0 && <div className="h-1/4 bg-cell" style={{ width: pct(c.vramUsable) }} />}
        <div className="h-1/4 bg-cell" style={{ width: pct(c.ramUsable) }} />
        <div key={c.total} style={{ left: pct(start), width: pct(c.total) }} className="grow-x absolute inset-y-0 flex overflow-hidden">
          {parts.map((p) => (
            <div key={p.name} className={p.cls} style={{ width: `${(p.n / c.total) * 100}%` }} />
          ))}
        </div>
        {/* The seam between graphics and system memory stays visible through the model. */}
        {c.vramUsable > 0 && c.total > c.vramUsable && c.mode !== "cpu" && <div className="absolute inset-y-0 w-[6px] bg-bg" style={{ left: pct(c.vramUsable) }} />}
        {over && <div className="absolute inset-y-0 right-0 bg-bad" style={{ left: pct(machine) }} />}
      </div>
      {detailed && (
        <>
          <div className="tnum mt-1 flex text-xs text-muted">
            {c.vramUsable > 0 && <span className="min-w-fit pr-3" style={{ width: pct(c.vramUsable) }}>Graphics memory {bytes(c.vramUsable)}</span>}
            <span>System memory {bytes(c.ramUsable)}</span>
          </div>
          <ul className="mt-3 flex flex-wrap gap-x-5 gap-y-1 text-sm">
            {parts.map((p) => (
              <li key={p.name} className="flex items-center gap-1.5">
                <span className={cx("h-3 w-1", p.cls)} aria-hidden />
                <span className="text-muted">{p.name}</span>
                <span className="tnum">{bytes(p.n)}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
