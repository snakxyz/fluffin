import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { LiveChart } from "../components/Chart";
import { Facts } from "../components/ModelCard";
import { Button, Empty, Panel } from "../components/ui";
import { api } from "../lib/api";
import { UNKNOWN, bytes, ms, percent } from "../lib/format";
import { attempt, go, modelName, refreshLocal, useStore } from "../lib/store";
import type { Sample } from "../lib/types";

export function Performance() {
  const [hist, setHist] = useState<Sample[]>([]);
  const [table, setTable] = useState(false);
  const last = useStore((s) => s.lastReply);
  const loaded = useStore((s) => s.local?.loaded) ?? [];
  const hw = useStore((s) => s.hardware);
  useEffect(() => {
    let on = true, off = () => {};
    void listen<Sample>("perf:sample", ({ payload }) => on && setHist((h) => [...h.slice(-119), payload])).then((f) => (on ? (off = f) : f()));
    api.watchPerformance(true).then((h) => on && setHist((n) => [...h, ...n].slice(-120)), () => {});
    return () => { on = false; off(); void api.watchPerformance(false).catch(() => {}); };
  }, []);
  const now = hist[hist.length - 1];
  const names = [...new Set(hist.flatMap((s) => s.gpus.map((g) => g.name)))];
  const of = (f: (s: Sample) => number | null | undefined) => hist.map((s) => ({ at: s.at, v: f(s) ?? null }));
  const gpu = (s: Sample, i: number) => s.gpus.find((g) => g.name === names[i]);
  const st = last?.stats;
  const used = (st?.promptTokens ?? 0) + (st?.outputTokens ?? 0);
  return (
    <div className="h-full overflow-y-auto px-8 pt-6 pb-16">
      <div className="mx-auto max-w-6xl space-y-5">
        <div className="flex items-center justify-between"><p className="text-sm text-muted">Measured once a second while this page is open.</p><Button variant="ghost" onClick={() => setTable(!table)}>{table ? "Show charts" : "Show as table"}</Button></div>
        {table ? (
          <Panel><div className="max-h-[28rem] overflow-y-auto"><table className="tnum w-full text-left text-sm"><thead className="sticky top-0 bg-panel text-faint"><tr>{["Time", "Processor", "Memory", ...names.flatMap((n) => [`${n} load`, "Graphics memory", "Temperature"]), "Speed"].map((h, i) => <th key={i} className="px-4 py-2 font-normal">{h}</th>)}</tr></thead>
            <tbody>{[...hist].reverse().map((s) => <tr key={s.at} className="border-t border-line"><td className="px-4 py-1.5">{new Date(s.at).toLocaleTimeString()}</td><td className="px-4">{percent(s.cpu)}</td><td className="px-4">{bytes(s.ramUsed)}</td>{names.flatMap((_, i) => { const g = gpu(s, i); return [<td key={`${i}u`} className="px-4">{percent(g?.utilization)}</td>, <td key={`${i}v`} className="px-4">{bytes(g?.vramUsed)}</td>, <td key={`${i}t`} className="px-4">{g?.temperature != null ? `${Math.round(g.temperature)} °C` : UNKNOWN}</td>]; })}<td className="px-4">{s.speed != null ? `${s.speed.toFixed(1)} tokens/s` : "Idle"}</td></tr>)}</tbody></table></div></Panel>
        ) : (
          <div className="grid gap-px overflow-hidden rounded-lg border border-line bg-line lg:grid-cols-2 *:bg-panel">
            <LiveChart title="Writing speed" wide points={of((s) => s.speed)} format={(v) => `${v.toFixed(1)} tokens/s`} unavailable="Idle" note="Live, while a reply is written" />
            <LiveChart title="Processor" points={of((s) => s.cpu)} max={100} format={percent} unavailable="Not reported" note={hw?.cpu.model ?? ""} />
            <LiveChart title="Memory" points={of((s) => s.ramUsed)} max={now?.ramTotal ?? undefined} format={bytes} unavailable="Not reported" note={now?.ramTotal ? `of ${bytes(now.ramTotal)}` : ""} />
            {names.map((n, i) => [
              <LiveChart key={`${n}u`} title="Graphics card" points={of((s) => gpu(s, i)?.utilization)} max={100} format={percent} unavailable="Not reported by driver" note={n} />,
              <LiveChart key={`${n}v`} title="Graphics memory" points={of((s) => gpu(s, i)?.vramUsed)} max={(now && gpu(now, i)?.vramTotal) ?? undefined} format={bytes} unavailable="Not reported by driver" note={now && gpu(now, i)?.vramTotal ? `of ${bytes(gpu(now, i)!.vramTotal)}` : n} />,
              <LiveChart key={`${n}t`} title="Graphics temperature" wide points={of((s) => gpu(s, i)?.temperature)} max={100} format={(v) => `${Math.round(v)} °C`} unavailable="Not reported by driver" note={n} />,
            ])}
          </div>
        )}
        {names.length === 0 && <p className="text-sm text-muted">No graphics card is reporting measurements, so its load, memory and temperature are not shown.</p>}
        <div className="grid gap-4 lg:grid-cols-2">
          <Panel title="Last reply">
            {st ? <div className="p-4"><Facts className="gap-y-1.5" rows={[["Model", modelName(last!.model) ?? UNKNOWN], ["Average speed", st.tokensPerSecond != null ? `${st.tokensPerSecond.toFixed(1)} tokens/s${st.engineTimed ? "" : " (timed by Muse AI)"}` : UNKNOWN], ["Time to first token", ms(st.ttftMs)], ["Model load time", st.loadMs != null ? ms(st.loadMs) : "Already loaded"], ["Tokens read", st.promptTokens?.toLocaleString("en") ?? UNKNOWN], ["Tokens written", st.outputTokens?.toLocaleString("en") ?? UNKNOWN], ["Context used", st.context && used ? `${percent((used / st.context) * 100)} of ${st.context.toLocaleString("en")} tokens` : UNKNOWN]]} /></div>
              : <Empty title="No reply yet" action={<Button onClick={() => go("chat")}>Open chat</Button>}>Send a message and its timings appear here.</Empty>}
          </Panel>
          <Panel title="Models in memory">
            {loaded.length ? <ul className="divide-y divide-line">{loaded.map((l) => <li key={l.reference} className="flex items-center gap-3 py-2.5 pr-2 pl-4"><div className="min-w-0 flex-1"><p className="truncate font-medium">{l.name}</p><p className="tnum text-sm text-muted">{l.memory ? `${bytes(l.memory)} in total` : "Memory not reported"}{l.vram != null ? `, ${bytes(l.vram)} on the GPU` : ""}{l.context ? `, ${l.context.toLocaleString("en")} context` : ""}{l.detail ? `, ${l.detail}` : ""}</p></div><Button variant="ghost" onClick={() => attempt(api.unload(l.reference)).then(refreshLocal)}>Unload</Button></li>)}</ul> : <Empty title="Nothing loaded">Models load when you chat and leave memory after a while.</Empty>}
          </Panel>
        </div>
      </div>
    </div>
  );
}
