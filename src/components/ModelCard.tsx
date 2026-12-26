// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { Columns2, Download } from "lucide-react";
import { memo } from "react";
import { CATEGORY, LICENSE, RUNTIME, access, ago, bytes, count, params, tokens } from "../lib/format";
import { openModel, toggleCompare, useSimple, useStore } from "../lib/store";
import type { Card } from "../lib/types";
import { Glyph } from "./brand";
import { FitBar } from "./FitBar";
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

export const ModelRow = memo(function ModelRow({ card: c }: { card: Card }) {
  const picked = useStore((s) => s.compare.includes(c.key));
  const simple = useSimple();
  const installed = useStore((s) => s.local?.models.some((m) => m.key === c.key) ?? false);
  const p = c.pick;
  const runnable = c.runtimes.length > 0;
  const Pair = ({ a, b, hint }: { a: React.ReactNode; b: React.ReactNode; hint?: string }) => <span className="tnum min-w-0 text-sm" data-tip={hint}><span className="block truncate">{a}</span><span className="block truncate text-faint">{b}</span></span>;
  return (
    <li className="group model-row relative min-h-19 rounded-lg px-3 py-3 transition-colors hover:bg-panel">
      <div className="flex min-w-0 gap-3.5">
        <Glyph seed={c.creator} size={40} />
        <div className="min-w-0">
          <h3 className="flex min-w-0 items-center gap-2">
            <button type="button" onClick={() => openModel(c.key)} className="truncate text-left font-semibold after:absolute after:inset-0 after:rounded-lg" title={c.id}>{c.name}</button>
            {installed && <Tag>Installed</Tag>}
            {(c.cloud || c.gated) && <Tag>{access(c)}</Tag>}
          </h3>
          <p className="truncate text-sm text-muted">{c.description}</p>
          <p className="truncate text-sm text-faint">
            {simple ? c.creator : `${c.creator} on ${SOURCE[c.source]}`}, <span data-tip={LICENSE[c.licenseClass].hint} className="relative z-10">{c.license ?? "unknown"} licence</span>, {[!simple && c.architecture ? `${c.architecture} architecture` : null, ...c.categories.slice(0, 2).map((x) => (CATEGORY[x] ?? x).toLowerCase()), c.capabilities.includes("tools") && "tools"].filter(Boolean).join(", ")}
          </p>
        </div>
      </div>
      <Pair a={p?.size ? `${p.compat.sizeExact ? "" : "~"}${bytes(p.size)}` : "Unknown"} b={simple ? "to download" : [(p?.params ?? c.params) ? params(p?.params ?? c.params) : null, p?.label ?? c.quants[0] ?? c.format].filter(Boolean).join(", ")} hint="Download size, parameters and version" />
      {!simple && <Pair a={tokens(c.contextLength)} b={c.runtimes.map((r) => RUNTIME[r] ?? r).join(", ") || "Nothing here yet"} />}
      <Pair a={count(c.downloads)} b={ago(c.updatedAt)} hint="Downloads, and when it was last updated" />
      <div className="min-w-0">{runnable ? <><div className="mb-1.5">{p && <FitBar compat={p.compat} />}</div><LevelBadge level={p?.compat.level ?? "unknown"} /></> : <span className="text-sm text-faint">{c.cloud ? "Runs in the cloud" : "Not runnable here"}</span>}</div>
      <div className={cx("relative z-10 flex justify-end transition-opacity", !picked && "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100")}>
        <IconButton label={picked ? "Remove from comparison" : "Add to comparison"} active={picked} onClick={() => toggleCompare(c.key)}><Columns2 size={15} /></IconButton>
        {runnable && !c.gated && <IconButton label={`Choose a version of ${c.name} to download`} onClick={() => openModel(c.key)}><Download size={15} /></IconButton>}
      </div>
    </li>
  );
});
