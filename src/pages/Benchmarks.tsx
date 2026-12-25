import { Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Bar, Button, Confirm, Empty, IconButton, Notice, Panel, Segmented, cx } from "../components/ui";
import { api, errorText } from "../lib/api";
import { UNKNOWN, ago, bytes, ms, percent } from "../lib/format";
import { attempt, go, usableModels, useStore } from "../lib/store";
import type { BenchResult } from "../lib/types";
import { engineName } from "./Models";

type Metric = "tokensPerSecond" | "ttftMs" | "loadMs" | "memory";
const METRIC: Record<Metric, { label: string; fmt: (v: number) => string; hint: string }> = {
  tokensPerSecond: { label: "Speed", fmt: (v) => `${v.toFixed(1)} tokens/s`, hint: "Higher is better" },
  ttftMs: { label: "First token", fmt: ms, hint: "Lower is better" },
  loadMs: { label: "Load time", fmt: ms, hint: "Lower is better" },
  memory: { label: "Memory", fmt: bytes, hint: "Lower is better" },
};
const setup = (r: BenchResult) => `${r.protocol.id}|${r.protocol.offload}|${r.protocol.layers}|${r.protocol.threads}`;

export function Benchmarks() {
  const models = usableModels(useStore((s) => s.local));
  const { progress, running, error } = useStore((s) => s.bench);
  const [picked, setPicked] = useState<string[]>([]);
  const [protocol, setProtocol] = useState<"quick" | "standard">("quick");
  const [rows, setRows] = useState<BenchResult[] | null>(null);
  const [metric, setMetric] = useState<Metric>("tokensPerSecond");
  const [ask, setAsk] = useState(false);
  const [wipe, setWipe] = useState(false);
  const load = () => api.benchmarks().then(setRows, () => setRows([]));
  useEffect(() => void load(), [progress?.done, running]);
  const bench = (p: Partial<{ running: boolean; error: string | null }>) => useStore.setState((s) => ({ bench: { ...s.bench, ...p } }));
  const run = async () => {
    setAsk(false);
    bench({ running: true, error: null });
    try { await api.benchmark(picked, protocol); } catch (e) { bench({ error: errorText(e) }); }
    bench({ running: false });
  };
  // Only runs with the same settings as the newest one are charted together; the latest per model counts.
  const base = rows?.[0];
  const same = base ? rows!.filter((r) => setup(r) === setup(base)) : [];
  const latest = [...new Map([...same].reverse().map((r) => [r.model, r])).values()].filter((r) => r[metric] != null).sort((a, b) => (metric === "tokensPerSecond" ? b[metric]! - a[metric]! : a[metric]! - b[metric]!));
  const top = Math.max(1, ...latest.map((r) => r[metric]!));
  return (
    <div className="h-full overflow-y-auto px-8 pt-6 pb-16">
      <div className="mx-auto max-w-6xl space-y-5">
        <Panel title="Run a benchmark">
          <div className="space-y-4 p-4">
            {models.length === 0 ? <Empty title="No model to test" action={<Button onClick={() => go("explore")}>Explore models</Button>}>Install a chat model first.</Empty> : (
              <>
                <div className="flex flex-wrap gap-2" role="group" aria-label="Models to test">{models.map((m) => { const on = picked.includes(m.reference); return <button key={m.reference} type="button" aria-pressed={on} disabled={running} onClick={() => setPicked(on ? picked.filter((x) => x !== m.reference) : [...picked, m.reference])} className={cx("rounded-md border px-3 py-1.5 text-left text-sm transition-colors", on ? "border-accent bg-accent-soft" : "border-line hover:border-faint")}><span className="font-medium">{m.name}</span> <span className="text-faint">{m.quant ? `${m.quant}, ` : ""}{engineName(m.runtime)}</span></button>; })}</div>
                <div className="flex flex-wrap items-center gap-3">
                  <Segmented label="Test length" value={protocol} onChange={setProtocol} options={[["quick", "Quick"], ["standard", "Standard"]]} />
                  <p className="flex-1 text-sm text-muted">{protocol === "quick" ? "One run of up to 128 tokens." : "Three runs of up to 256 tokens, averaged."} Every model gets the same prompt and a 4,096-token context.</p>
                  {running ? <Button onClick={() => attempt(api.cancelBenchmark())}>Stop</Button> : <Button variant="primary" disabled={!picked.length} onClick={() => setAsk(true)}>Run benchmark</Button>}
                </div>
              </>
            )}
            {running && <div><Bar value={progress ? (progress.done / Math.max(1, progress.total)) * 100 : 2} label="Benchmark" /><p className="mt-1.5 text-sm text-muted">{progress ? `${progress.name}: ${progress.step}` : "Starting"}</p></div>}
            {error && <Notice tone="bad">{error}</Notice>}
          </div>
        </Panel>
        {latest.length > 0 && (
          <Panel title="Comparison" action={<Segmented label="Measure" value={metric} onChange={setMetric} options={(Object.keys(METRIC) as Metric[]).map((k) => [k, METRIC[k].label])} />}>
            <div className="p-4">
              <p className="mb-3 text-sm text-muted">Measured on this computer. {METRIC[metric].hint}. Latest {base!.protocol.id} test of each model with the same settings.</p>
              <ul className="space-y-2.5">{latest.map((r) => (
                <li key={r.id} title={`${r.name}: ${METRIC[metric].fmt(r[metric]!)}, ${engineName(r.runtime)}, ${ago(r.createdAt)}`} className="group grid grid-cols-[12rem_minmax(0,1fr)] items-center gap-4 text-sm">
                  <span className="truncate text-right">{r.name}</span>
                  <span className="flex items-center gap-2.5"><span className="h-4 min-w-0.5 rounded-r bg-accent transition-[width] duration-500 group-hover:brightness-110" style={{ width: `${(r[metric]! / top) * 78}%` }} /><span className="tnum whitespace-nowrap text-muted">{METRIC[metric].fmt(r[metric]!)}</span></span>
                </li>))}
              </ul>
            </div>
          </Panel>
        )}
        <Panel title="History" action={!!rows?.length && <Button variant="ghost" onClick={() => setWipe(true)}>Clear history</Button>}>
          {!rows?.length ? <Empty title="No results yet">Results are real measurements and stay on this computer.</Empty> : (
            <div className="overflow-x-auto"><table className="tnum w-full text-left text-sm whitespace-nowrap"><thead className="text-faint"><tr>{["Model", "Engine", "Test", "Speed", "Reading", "First token", "Load", "Memory", "CPU", "GPU", "When", ""].map((h, i) => <th key={i} className="px-3 py-2 font-normal first:pl-4">{h}</th>)}</tr></thead>
              <tbody>{rows.map((r) => <tr key={r.id} className="border-t border-line"><td className="max-w-56 truncate py-2 pl-4 font-medium" title={r.model}>{r.name} <span className="font-normal text-faint">{r.quant}</span></td><td className="max-w-40 truncate px-3 text-muted" title={[r.runtimeVersion, r.placement].filter(Boolean).join(", ")}>{engineName(r.runtime)} {r.runtimeVersion}</td><td className="px-3 text-muted">{r.protocol.id}</td><td className="px-3" title={r.engineTimed ? "Timed by the engine" : "Timed by Muse AI"}>{r.tokensPerSecond != null ? `${r.tokensPerSecond.toFixed(1)}/s` : UNKNOWN}</td><td className="px-3">{r.promptTokensPerSecond != null ? `${r.promptTokensPerSecond.toFixed(0)}/s` : UNKNOWN}</td><td className="px-3">{ms(r.ttftMs)}</td><td className="px-3">{ms(r.loadMs)}</td><td className="px-3">{bytes(r.memory)}</td><td className="px-3">{percent(r.cpuAverage)}</td><td className="px-3">{percent(r.gpuAverage)}</td><td className="px-3 text-muted">{ago(r.createdAt)}</td><td className="pr-2"><IconButton label="Delete result" onClick={() => attempt(api.deleteBenchmark(r.id)).then(load)}><Trash2 size={14} /></IconButton></td></tr>)}</tbody></table></div>)}
        </Panel>
      </div>
      <Confirm open={ask} title="Run this benchmark?" action="Run benchmark" onConfirm={run} onClose={() => setAsk(false)}>Your processor or graphics card will work at full load for a while, and the computer may feel slow. Each tested model is unloaded and loaded again so load times are fair. You can stop at any time.</Confirm>
      <Confirm open={wipe} title="Clear benchmark history?" action="Clear history" danger onConfirm={() => attempt(api.deleteBenchmark(null)).then(() => { setWipe(false); void load(); })} onClose={() => setWipe(false)}>All saved results are deleted from this computer.</Confirm>
    </div>
  );
}
