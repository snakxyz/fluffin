import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState, type ReactNode } from "react";
import { api, errorText } from "../lib/api";
import { CATEGORY, LICENSE, RUNTIME, access, ago, bytes, count, params, tokens } from "../lib/format";
import { openModel, toggleCompare, useStore } from "../lib/store";
import type { BenchResult, ModelDetail } from "../lib/types";
import { Glyph } from "./brand";
import { FitBar } from "./FitBar";
import { SOURCE } from "./ModelCard";
import { Button, LevelBadge, Modal, Spinner } from "./ui";

export function CompareBar() {
  const n = useStore((s) => s.compare.length);
  return (
    <AnimatePresence>
      {n > 0 && (
        <motion.div initial={{ transform: "translateY(24px) scale(0.98)", opacity: 0 }} animate={{ transform: "translateY(0px) scale(1)", opacity: 1 }} exit={{ transform: "translateY(16px) scale(0.99)", opacity: 0, transition: { duration: 0.12 } }} transition={{ duration: 0.24, ease: [0.22, 0.8, 0.24, 1] }} className="absolute inset-x-0 bottom-4 z-20 mx-auto flex w-fit items-center gap-3 rounded-lg border lift border-line bg-panel py-2 pr-2 pl-4">
          <span className="text-sm">{n} {n === 1 ? "model" : "models"} to compare</span>
          <Button variant="ghost" onClick={() => useStore.setState({ compare: [] })}>Clear</Button>
          <Button variant="primary" disabled={n < 2} onClick={() => useStore.setState({ comparing: true })}>{n < 2 ? "Pick one more" : "Compare"}</Button>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

export function Compare() {
  const open = useStore((s) => s.comparing);
  const keys = useStore((s) => s.compare);
  const [data, setData] = useState<Record<string, ModelDetail | string>>({});
  const [bench, setBench] = useState<BenchResult[]>([]);
  const close = () => useStore.setState({ comparing: false });
  useEffect(() => {
    if (!open) return;
    setData({});
    let on = true;
    api.benchmarks().then((b) => on && setBench(b), () => {});
    for (const k of keys) api.detail(k, undefined, false).then((d) => on && setData((s) => ({ ...s, [k]: d })), (e) => on && setData((s) => ({ ...s, [k]: errorText(e) })));
    return () => { on = false; };
  }, [open, keys]);
  const local = useStore((s) => s.local);
  const measured = (k: string) => {
    const refs = local?.models.filter((m) => m.key === k).map((m) => m.reference) ?? [];
    return bench.find((b) => refs.includes(b.model) && b.tokensPerSecond != null);
  };
  const best = (d: ModelDetail) => d.variants.find((v) => v.id === d.recommended) ?? d.variants[0];
  const rows: [string, (d: ModelDetail, k: string) => ReactNode][] = [
    ["Fit on this computer", (d) => (best(d)?.compat && d.entry.runtimes.length ? <><LevelBadge level={best(d)!.compat!.level} /><div className="mt-1.5"><FitBar compat={best(d)!.compat!} /></div></> : "No engine for it")],
    ["Suggested version", (d) => best(d)?.label ?? "None"],
    ["Download size", (d) => bytes(best(d)?.size)],
    ["Estimated memory", (d) => (best(d)?.compat?.total ? bytes(best(d)!.compat!.total) : "Unknown")],
    ["Speed here", (_, k) => { const b = measured(k); return b ? `${b.tokensPerSecond!.toFixed(1)} tokens/s, measured` : <span className="text-faint">Not measured. Run a benchmark after installing.</span>; }],
    ["Parameters", (d) => params(d.entry.params)],
    ["Context window", (d) => tokens(d.entry.contextLength)],
    ["Architecture", (d) => d.entry.architecture ?? "Unknown"],
    ["Good for", (d) => d.entry.categories.map((c) => CATEGORY[c] ?? c).join(", ") || "Unknown"],
    ["Abilities", (d) => d.entry.capabilities.join(", ") || "None listed"],
    ["Access", (d) => access(d.entry)],
    ["Licence", (d) => <>{d.entry.license ?? "Unknown"}<span className="block text-faint">{LICENSE[d.entry.licenseClass].label}</span></>],
    ["Runs with", (d) => d.entry.runtimes.map((r) => RUNTIME[r]).join(", ") || "No engine"],
    ["Downloads", (d) => count(d.entry.downloads)],
    ["Updated", (d) => ago(d.entry.updatedAt)],
  ];
  return (
    <Modal open={open} onClose={close} title="Compare models" width="max-w-5xl">
      <div className="overflow-x-auto p-5">
        <table className="w-full table-fixed text-left text-sm">
          <thead>
            <tr>
              <th className="w-40" />
              {keys.map((k) => {
                const d = data[k];
                return (
                  <th key={k} className="px-3 pb-3 align-top font-normal">
                    <Glyph seed={typeof d === "object" ? d.entry.creator : (k.split(/[:/]/)[1] ?? k)} size={36} />
                    <button type="button" className="mt-2 block text-left text-base font-semibold break-words hover:text-accent" onClick={() => { close(); openModel(k); }}>{typeof d === "object" ? d.entry.name : k.split("/").pop()}</button>
                    <span className="block text-faint">{typeof d === "object" && `${d.entry.creator}, ${SOURCE[d.entry.source]}`}</span>
                    <button type="button" className="mt-1 text-xs text-muted underline underline-offset-2 hover:text-text" onClick={() => { toggleCompare(k); if (keys.length <= 2) close(); }}>Remove</button>
                    {typeof d === "string" && <span className="mt-1 block text-bad">{d}</span>}
                    {!d && <Spinner className="mt-2 text-muted" />}
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            {rows.map(([name, cell]) => (
              <tr key={name} className="border-t border-line align-top">
                <th scope="row" className="py-2.5 pr-3 font-normal text-faint">{name}</th>
                {keys.map((k) => { const d = data[k]; return <td key={k} className="tnum px-3 py-2.5 break-words">{typeof d === "object" ? cell(d, k) : ""}</td>; })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Modal>
  );
}
