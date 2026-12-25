import { listen } from "@tauri-apps/api/event";
import { ArrowDownToLine, Download, MessageSquare } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Glyph } from "../components/brand";
import { HardwareReport, ScanProgress } from "../components/Hardware";
import { MemoryField, regions } from "../components/MemoryField";
import { Button, Empty, LevelBadge, Modal, Notice, Num, Panel, Skeleton, cx } from "../components/ui";
import { api } from "../lib/api";
import { UNKNOWN, ago, bytes, params, percent } from "../lib/format";
import { go, openModel, refreshCatalog, scan, startChat, toggleCompare, usableModels, useStore } from "../lib/store";
import type { Card, Recommendation, Sample } from "../lib/types";

/** One live reading while the page is open. */
function useLatest(): Sample | null {
  const [s, set] = useState<Sample | null>(null);
  useEffect(() => {
    let off = () => {};
    let on = true;
    void listen<Sample>("perf:sample", ({ payload }) => on && set(payload)).then((f) => (on ? (off = f) : f()));
    void api.watchPerformance(true).then((h) => on && h.length && set(h[h.length - 1]!), () => {});
    return () => { on = false; off(); void api.watchPerformance(false).catch(() => {}); };
  }, []);
  return s;
}

function Part({ name, title, children }: { name: string; title: string; children: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-sm text-faint">{name}</dt>
      <dd className="truncate" title={title}>{title}</dd>
      <dd className="tnum truncate text-sm text-muted">{children}</dd>
    </div>
  );
}

const facts = (c: Card) => [`${params(c.pick?.params ?? c.params)} parameters`, c.pick?.label, c.pick?.size && `${bytes(c.pick.size)} download`].filter(Boolean).join(", ");

function Picks({ recs, at, onAt }: { recs: Recommendation[]; at: number; onAt: (i: number) => void }) {
  const compare = useStore((s) => s.compare);
  const local = useStore((s) => s.local);
  const { card: c, title, why } = recs[at]!;
  const have = local?.models.find((m) => m.key === c.key && m.chat);
  const move = (e: React.KeyboardEvent) => {
    const n = e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : -1;
    if (n < 0 || n >= recs.length) return;
    e.preventDefault();
    onAt(n);
    (e.currentTarget.children[n + 1] as HTMLElement).focus();
  };
  return (
    <div className="grid overflow-hidden rounded-lg border border-line bg-panel shadow-[inset_0_1px_0_var(--edge)] lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
      <div role="tablist" aria-label="Recommended models" aria-orientation="vertical" onKeyDown={move} className="relative border-line p-1.5 max-lg:border-b lg:border-r">
        <span aria-hidden className="absolute inset-x-1.5 top-1.5 h-13 rounded-md bg-raised transition-transform duration-260 ease-(--ease)" style={{ transform: `translate3d(0, ${at * 52}px, 0)` }} />
        {recs.map((r, i) => (
          <button key={r.slot} type="button" role="tab" aria-selected={i === at} tabIndex={i === at ? 0 : -1} onClick={() => onAt(i)} onDoubleClick={() => openModel(r.card.key)} className="group relative flex h-13 w-full items-center gap-3 rounded-md px-2.5 text-left">
            <Glyph seed={r.card.creator} size={32} />
            <span className="min-w-0 flex-1">
              <span className="block truncate font-medium">{r.card.name}</span>
              <span className={cx("block truncate text-sm transition-colors", i === at ? "text-muted" : "text-faint group-hover:text-muted")}>{r.title}</span>
            </span>
            <span className="tnum text-sm text-faint">{bytes(r.card.pick?.size)}</span>
          </button>
        ))}
      </div>
      <div key={c.key + title} role="tabpanel" aria-label={title} className="appear flex min-w-0 flex-col p-6">
        <p className="text-sm text-muted">{title}</p>
        <h3 className="mt-1 text-xl leading-tight font-semibold tracking-tight break-words">{c.name}</h3>
        <p className="tnum mt-1 text-sm text-faint">{c.creator}, {facts(c)}</p>
        {c.pick && <div className="mt-4 flex"><LevelBadge level={c.pick.compat.level} /></div>}
        <ul className="mt-2 max-w-prose space-y-1.5 text-muted">{why.map((w) => <li key={w}>{w}</li>)}</ul>
        <div className="mt-auto flex flex-wrap gap-2 pt-6">
          {have ? <Button variant="primary" onClick={() => startChat(have.reference)}><MessageSquare size={15} />Chat</Button> : <Button variant="primary" onClick={() => openModel(c.key)}><Download size={15} />Choose a version</Button>}
          {have && <Button onClick={() => openModel(c.key)}>Details</Button>}
          <Button variant="ghost" onClick={() => toggleCompare(c.key)}>{compare.includes(c.key) ? "Remove from comparison" : "Compare"}</Button>
        </div>
      </div>
    </div>
  );
}

function Status({ ok, children, action }: { ok: boolean | null; children: ReactNode; action?: ReactNode }) {
  return (
    <li className="flex min-h-10 items-center gap-2.5 px-4 py-1 text-sm">
      <span className={cx("size-2 shrink-0 rounded-full", ok == null ? "bg-faint" : ok ? "bg-great" : "bg-limited")} />
      <span className="flex-1">{children}</span>{action}
    </li>
  );
}

export function Home() {
  const { hardware: h, scanning, recommendations: recs, local, runtimes, downloads, catalog, settings } = useStore();
  const [report, setReport] = useState(false);
  const [slot, setSlot] = useState<string | null>(null);
  const live = useLatest();
  const models = usableModels(local);
  const g = h?.gpus.length ? [...h.gpus].sort((a, b) => (b.vramTotal ?? 0) - (a.vramTotal ?? 0))[0]! : null;
  const lg = g && live?.gpus.find((x) => x.name === g.name);
  const drive = h && (h.drives.filter((d) => settings.modelsDir.toLowerCase().startsWith(d.mount.toLowerCase())).sort((a, b) => b.mount.length - a.mount.length)[0] ?? h.drives.find((d) => d.recommended));
  const memory = useMemo(() => (h ? regions(h, live) : []), [h, live]);
  const installed = runtimes?.filter((r) => r.installed || r.running) ?? [];
  const running = runtimes?.filter((r) => r.running) ?? [];
  const active = downloads.filter((d) => ["downloading", "queued", "verifying"].includes(d.state)).length;
  const rescan = () => { setReport(true); void scan(); };
  const at = Math.max(0, recs?.findIndex((r) => r.slot === slot) ?? 0);
  const shown = recs?.[at]?.card;
  const need = shown?.pick?.compat;
  return (
    <div className="h-full overflow-y-auto px-8 pt-7 pb-16">
      <div className="mx-auto max-w-6xl space-y-9">
        <section aria-label="This computer">
          <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
            <div>
              <h2 className="text-2xl leading-tight font-semibold tracking-tight">Welcome to Muse AI.</h2>
              <p className="mt-0.5 text-muted">Your local AI workspace.</p>
            </div>
            <div className="flex flex-wrap gap-2">
              <Button onClick={() => go("explore")}>Explore models</Button>
              <Button onClick={rescan} disabled={scanning}>Run hardware scan</Button>
              <Button onClick={() => go("performance")}>View performance</Button>
              <Button variant="primary" onClick={() => (models.length ? startChat(null) : go("chat"))}><MessageSquare size={15} />Open chat</Button>
            </div>
          </div>
          {h ? (
            <>
              {memory.length > 0 && <MemoryField regions={memory} model={need} />}
              <p className="mt-1 text-sm text-muted" aria-live="polite">
                {shown && need ? <><span className="mr-2 inline-block size-2 bg-accent align-[0.05em]" aria-hidden />{shown.name} would take about <span className="tnum text-text">{bytes(need.total)}</span> of it.</> : "Each cell is an equal share of this computer's memory."}
              </p>
              <dl className="mt-5 grid grid-cols-3 gap-8 border-t border-line pt-4">
                <Part name="Processor" title={h.cpu.model ?? UNKNOWN}>{live?.cpu != null ? <><Num value={live.cpu} format={percent} /> in use</> : `${h.cpu.physicalCores ?? "?"} cores`}</Part>
                <Part name="Graphics" title={g?.name ?? "None found"}>{!g ? "Models run on the processor" : lg?.utilization != null ? <><Num value={lg.utilization} format={percent} /> in use</> : g.vramTotal ? `${bytes(g.vramTotal)} of its own memory` : "Usage not reported"}</Part>
                <div className="flex min-w-0 items-start gap-4">
                  <div className="min-w-0 flex-1"><Part name="Storage for models" title={drive ? `${bytes(drive.free)} free` : UNKNOWN}>{drive ? `${drive.mount} ${drive.kind ?? ""}, ${bytes(drive.total)}` : "No drive found"}</Part></div>
                  <Button variant="ghost" onClick={() => setReport(true)}>Full report</Button>
                </div>
              </dl>
            </>
          ) : <Panel><Empty title="Hardware has not been scanned" action={<Button variant="primary" onClick={rescan}>Scan this computer</Button>}>Muse AI needs these numbers to say which models fit.</Empty></Panel>}
        </section>

        <section>
          <div className="mb-3 flex items-end justify-between gap-4">
            <div>
              <h2 className="text-lg font-semibold tracking-tight">Recommended for your PC</h2>
              <p className="text-sm text-muted">Picked from the live catalogue by what fits this hardware. Select one to see it in memory above.</p>
            </div>
            {recs && recs.length > 1 && <Button variant="ghost" onClick={() => useStore.setState({ compare: [...new Set(recs.map((r) => r.card.key))].slice(0, 4), comparing: true })}>Compare the top picks</Button>}
          </div>
          {settings.localOnly && !catalog?.models ? <Notice action={<Button onClick={() => go("settings", { settingsTab: "privacy" })}>Privacy settings</Button>}>Local-only mode is on and no catalogue is saved yet, so there is nothing to recommend.</Notice>
            : !recs || (recs.length === 0 && catalog?.refreshing) ? <Skeleton className="h-107" />
            : recs.length === 0 ? <Panel><Empty title={h ? "No recommendations yet" : "Scan this computer first"} action={h && <Button onClick={() => refreshCatalog(true)}>Refresh catalogue</Button>}>{h ? (catalog?.sources.find((s) => s.error)?.error ?? "The catalogue has not been loaded.") : "Recommendations depend on your hardware."}</Empty></Panel>
            : <Picks recs={recs} at={at} onAt={(i) => setSlot(recs[i]!.slot)} />}
        </section>

        <div className="grid gap-6 lg:grid-cols-2">
          <Panel title="Installed models" action={<Button variant="ghost" onClick={() => go("models")}>Manage</Button>}>
            {local == null ? <Skeleton className="m-4 h-20" /> : models.length === 0 ? <Empty title="No models yet">Download one from the recommendations, or import a GGUF file under My models.</Empty> : (
              <ul className="divide-y divide-line">{models.slice(0, 6).map((m) => (
                <li key={m.reference} className="flex items-center gap-3 py-2 pr-2 pl-3">
                  <Glyph seed={m.architecture ?? m.name} size={32} />
                  <div className="min-w-0 flex-1"><p className="truncate font-medium">{m.name}</p><p className="tnum text-sm text-faint">{bytes(m.size)}{m.quant ? `, ${m.quant}` : ""}</p></div>
                  <Button variant="ghost" onClick={() => startChat(m.reference)}>Chat</Button>
                </li>))}
              </ul>)}
          </Panel>
          <Panel title="System status">
            <ul className="divide-y divide-line">
              <Status ok={!!h}>{h ? `Hardware detected ${ago(h.scannedAt)}` : "Hardware not scanned"}</Status>
              <Status ok={runtimes ? installed.length > 0 : null} action={runtimes && !installed.length && <Button variant="ghost" onClick={() => go("models")}>Set up</Button>}>{!runtimes ? "Checking engines" : installed.length ? `Installed: ${installed.map((r) => r.name).join(", ")}` : "No engine installed"}</Status>
              <Status ok={runtimes ? running.length > 0 || installed.some((r) => r.id === "llamacpp") : null}>{running.length ? `Running: ${running.map((r) => r.name).join(", ")}` : installed.some((r) => r.id === "llamacpp") ? "llama.cpp starts when a model loads" : "No engine running"}</Status>
              <Status ok={local ? models.length > 0 : null}>{local ? `${models.length} ${models.length === 1 ? "model" : "models"} ready to chat` : "Reading models"}</Status>
              <Status ok={active ? true : null} action={active > 0 && <Button variant="ghost" onClick={() => useStore.setState({ downloadsOpen: true })}><ArrowDownToLine size={14} />Show</Button>}>{active ? `${active} active ${active === 1 ? "download" : "downloads"}` : "No active downloads"}</Status>
            </ul>
          </Panel>
        </div>
      </div>
      <Modal open={report} onClose={() => setReport(false)} title="Hardware report" width="max-w-5xl"><div className="p-5">{scanning ? <div className="mx-auto max-w-xl py-6"><ScanProgress /></div> : h ? <HardwareReport h={h} /> : <Empty title="No scan yet" />}</div></Modal>
    </div>
  );
}
