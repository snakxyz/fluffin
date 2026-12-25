import { Columns2 } from "lucide-react";
import { memo } from "react";
import { ago, bytes, count } from "../lib/format";
import { openModel, toggleCompare, useStore } from "../lib/store";
import type { Card } from "../lib/types";
import { Glyph } from "./brand";
import { IconButton, LevelBadge, Tag, cx } from "./ui";

export const SOURCE: Record<string, string> = { huggingface: "Hugging Face", ollama: "Ollama library" };

export function Facts({ rows, className }: { rows: [string, React.ReactNode][]; className?: string }) {
  return (
    <dl className={cx("grid gap-x-4 gap-y-1 text-sm", className)}>
      {rows.map(([k, v]) => (
        <div key={k} className="flex min-w-0 justify-between gap-2">
          <dt className="shrink-0 text-faint">{k}</dt>
          <dd className="tnum truncate text-right" title={typeof v === "string" ? v : undefined}>{v}</dd>
        </div>
      ))}
    </dl>
  );
}

/** One packager's files for a model. */
export const BuildRow = memo(function BuildRow({ card: c }: { card: Card }) {
  const picked = useStore((s) => s.compare.includes(c.key));
  const installed = useStore((s) => s.local?.models.some((m) => m.key === c.key) ?? false);
  const p = c.pick;
  return (
    <li data-glide className="group relative grid min-h-14 grid-cols-[minmax(0,1fr)_8rem_7rem_8.5rem_2.5rem] items-center gap-5 rounded-lg px-3">
      <div className="flex min-w-0 items-center gap-3">
        <Glyph seed={c.creator} size={30} />
        <span className="min-w-0"><button type="button" title={c.id} onClick={() => openModel(c.key)} className="block max-w-full truncate text-left font-medium after:absolute after:inset-0">{c.creator}</button><span className="block text-sm text-faint">{SOURCE[c.source]}, updated {ago(c.updatedAt)}</span></span>
        {c.creator === "meta-models" && <Tag>Official</Tag>}{installed && <Tag>Installed</Tag>}
      </div>
      <span className="tnum text-sm">{p?.size ? `${p.compat.sizeExact ? "" : "~"}${bytes(p.size)}` : "Unknown"}<span className="block text-faint">{p?.label}</span></span>
      <span className="tnum text-sm">{count(c.downloads)}<span className="block text-faint">downloads</span></span>
      <LevelBadge level={p?.compat.level ?? "unknown"} />
      <span className={cx("relative z-10 transition-opacity", !picked && "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100")}><IconButton label={picked ? "Remove from comparison" : "Add to comparison"} active={picked} onClick={() => toggleCompare(c.key)}><Columns2 size={15} /></IconButton></span>
    </li>
  );
});
