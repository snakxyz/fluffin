// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { Download, MessageSquare, Phone, Target } from "lucide-react";
import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { Companion } from "../components/Companion";
import { Glide } from "../components/Glide";
import { HardwareReport, ScanProgress } from "../components/Hardware";
import { MemoryField, regions } from "../components/MemoryField";
import { Button, Empty, LevelBadge, Modal, Notice, Num, Panel, Roll, Skeleton, cx } from "../components/ui";
import { api } from "../lib/api";
import { UNKNOWN, bytes, params, percent, plain, tokens } from "../lib/format";
import { go, openModel, refreshCatalog, scan, startChat, usableModels, useSimple, useStore } from "../lib/store";
import type { Recommendation, Sample } from "../lib/types";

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

function Stat({ name, children }: { name: string; children: string }) {
  return <div><dt className="text-sm text-faint">{name}</dt><dd className="mt-1 text-2xl font-semibold tracking-tight"><Roll>{children}</Roll></dd></div>;
}

function Picks({ recs, at, onAt }: { recs: Recommendation[]; at: number; onAt: (i: number) => void }) {
  const local = useStore((s) => s.local), simple = useSimple();
  const { card: c, title, why } = recs[at]!;
  const have = local?.models.find((m) => m.key === c.key);
  const move = (e: React.KeyboardEvent) => {
    const n = e.key === "ArrowRight" ? at + 1 : e.key === "ArrowLeft" ? at - 1 : -1;
    if (n < 0 || n >= recs.length) return;
    e.preventDefault();
    onAt(n);
    (e.currentTarget.children[n] as HTMLElement).focus();
  };
  return (
    <>
      <div role="tablist" aria-label="Suggested models" onKeyDown={move} className="flex flex-wrap gap-x-10 gap-y-2">
        {recs.map((r, i) => (
          <button key={r.slot} type="button" role="tab" aria-selected={i === at} tabIndex={i === at ? 0 : -1} onClick={() => onAt(i)} className={cx("text-left text-lg font-semibold transition-[color,transform] active:scale-[0.98]", i === at ? "text-text" : "text-faint hover:text-muted")}>
            {r.title}
            <span aria-hidden className={cx("mt-2.5 block h-[3px] origin-left bg-accent transition-transform duration-420 ease-(--ease)", i !== at && "scale-x-0")} />
          </button>
        ))}
      </div>
      <div role="tabpanel" aria-label={title} className="mt-7 grid gap-x-14 gap-y-8 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)]">
        <div key={c.key} className="rise">
          <p className="flex items-center gap-4 text-2xl font-semibold tracking-tight">{plain(c.name)}{c.pick && <LevelBadge level={c.pick.compat.level} />}</p>
          <ul className="mt-2 max-w-prose space-y-1 text-muted">{why.map((w) => <li key={w}>{w}</li>)}</ul>
          <div className="mt-6 flex flex-wrap gap-2">
            {have ? <Button variant="primary" onClick={() => (have.chat ? startChat(have.reference) : go("create"))}><MessageSquare size={15} />{have.chat ? "Chat" : "Open Create"}</Button> : <Button variant="primary" onClick={() => openModel(c.key)}><Download size={15} />Choose a version</Button>}
            {have && <Button onClick={() => openModel(c.key)}>Details</Button>}
          </div>
        </div>
        <dl className="grid grid-cols-2 content-start gap-x-8 gap-y-6">
          <Stat name="Memory while it runs">{bytes(c.pick?.compat.total)}</Stat>
          <Stat name={simple ? "Download" : `Download, ${c.pick?.label ?? "suggested"} version`}>{`${c.pick?.compat.sizeExact ? "" : "~"}${bytes(c.pick?.size)}`}</Stat>
          {!simple && <><Stat name="Parameters">{params(c.pick?.params ?? c.params)}</Stat>
          <Stat name="Longest conversation">{c.contextLength ? `${tokens(c.contextLength)} tokens` : UNKNOWN}</Stat></>}
        </dl>
      </div>
    </>
  );
}

export function Home() {
  const { hardware: h, scanning, recommendations: recs, local, runtimes, catalog, settings } = useStore();
  const [report, setReport] = useState(false);
  const [slot, setSlot] = useState<string | null>(null);
  const live = useLatest();
  const models = usableModels(local);
  const g = h?.gpus.length ? [...h.gpus].sort((a, b) => (b.vramTotal ?? 0) - (a.vramTotal ?? 0))[0]! : null;
  const lg = g && live?.gpus.find((x) => x.name === g.name);
  const drive = h && (h.drives.filter((d) => settings.modelsDir.toLowerCase().startsWith(d.mount.toLowerCase())).sort((a, b) => b.mount.length - a.mount.length)[0] ?? h.drives.find((d) => d.recommended));
  const memory = useMemo(() => (h ? regions(h, live) : []), [h, live]);
  const installed = runtimes?.filter((r) => r.installed || r.running) ?? [];
  const rescan = () => { setReport(true); void scan(); };
  const at = Math.max(0, recs?.findIndex((r) => r.slot === slot) ?? 0);
  const shown = recs?.[at]?.card;
  const need = shown?.pick?.compat;
  const busy = useStore((x) => Object.values(x.modelStates).some((m) => m.state === "generating"));
  const row = (name: string, value: string, more: ReactNode) => <li className="flex min-h-11 items-center justify-between gap-6 py-1"><span className="shrink-0 text-faint">{name}</span><span className="min-w-0 truncate text-right" title={value}>{value}<span className="tnum ml-2 text-faint">{more}</span></span></li>;
  return (
    <div className="h-full overflow-y-auto px-10 pt-8 pb-20">
      <section aria-label="This computer">
        <div className="mb-11 flex flex-wrap items-end justify-between gap-x-8 gap-y-5">
          <div>
            <h1 className="display text-4xl" aria-label="Welcome to Fluffin.">{["Welcome", "to", "Fluffin."].map((w, i) => <span key={w} className="rise inline-block whitespace-pre" style={{ "--i": i } as CSSProperties}>{w}{i < 2 && " "}</span>)}</h1>
            <p className="mt-3 text-lg text-muted">Your local AI workspace.</p>
          </div>
          <div className="flex flex-wrap items-end gap-2">
            {settings.companion && <Companion size={190} live={busy} asleep={!!runtimes && !installed.length} className="pop mr-3 -mb-3 -mt-10" />}
            {settings.companion && <Button onClick={() => useStore.setState({ calling: true })}><Phone size={15} />Call Pombo</Button>}
            <Button onClick={() => (models.length ? startChat(null) : go("chat"))}><MessageSquare size={15} />Open chat</Button>
            <Button variant="primary" onClick={() => useStore.setState({ finder: "" })}><Target size={15} />Find my best model</Button>
          </div>
        </div>
        {!h ? <Empty title="Hardware has not been scanned" action={<Button variant="primary" onClick={rescan}>Scan this computer</Button>}>Fluffin needs these numbers to say which models fit.</Empty>
          : memory.length > 0 && <MemoryField regions={memory} model={need} rows={4} busy={busy} />}
        {h && <p className="mt-1 text-sm text-muted" aria-live="polite">{shown && need ? <><span className="mr-2 inline-block h-3 w-1 bg-accent align-[-0.1em]" aria-hidden />{plain(shown.name)} would take about <span className="tnum font-medium text-text">{bytes(need.total)}</span>{need.level === "not_recommended" ? ", more than this computer can give it." : " of it."}</> : "Each bar is an equal share of this computer's memory."}</p>}
      </section>

      <section aria-label="Models" className="mt-14">
        {settings.localOnly && !catalog?.models ? <Notice action={<Button onClick={() => go("settings", { settingsTab: "privacy" })}>Privacy settings</Button>}>Local-only mode is on and no catalogue is saved yet, so there is nothing to recommend.</Notice>
          : !recs || (recs.length === 0 && catalog?.refreshing) ? <Skeleton className="h-64" />
          : recs.length === 0 ? <Empty title={h ? "The model list has not been loaded" : "Scan this computer first"} action={h && <Button onClick={() => refreshCatalog(true)}>Load them now</Button>}>{h ? (catalog?.sources.find((s) => s.error)?.error ?? "Connect to the internet once. The list is then kept on this computer.") : "Ratings depend on your hardware."}</Empty>
          : <Picks recs={recs} at={at} onAt={(i) => setSlot(recs[i]!.slot)} />}
      </section>

      <div className="mt-16 grid gap-x-14 gap-y-12 lg:grid-cols-2">
        <Panel title="This computer" action={h && <div className="flex"><Button variant="ghost" onClick={() => go("performance")}>Performance</Button><Button variant="ghost" onClick={() => setReport(true)}>Full report</Button></div>}>
          {h ? <ul className="divide-y divide-line">
            {row("Processor", h.cpu.model ?? UNKNOWN, live?.cpu != null ? <Num value={live.cpu} format={percent} /> : null)}
            {row("Graphics", g?.name ?? "None found", lg?.utilization != null ? <Num value={lg.utilization} format={percent} /> : null)}
            {row("Runs models with", installed.length ? installed.map((r) => r.name).join(", ") : runtimes ? "Not set up yet" : "Checking", null)}
            {row("Storage", drive ? `${bytes(drive.free)} free` : UNKNOWN, drive ? `of ${bytes(drive.total)}` : null)}
          </ul> : <Empty title="Not scanned yet" />}
        </Panel>
        <Panel title="Installed" action={<Button variant="ghost" onClick={() => go("models")}>Manage</Button>}>
          {local == null ? <Skeleton className="mt-3 h-20" /> : models.length === 0 ? <Empty title="Nothing here yet">Choose a version above to download your first model.</Empty> : (
            <ul className="relative -mx-3 divide-y divide-line"><Glide />{models.slice(0, 5).map((m) => (
              <li key={m.reference} data-glide className="relative flex min-h-11 items-center gap-3 px-3">
                <button type="button" onClick={() => startChat(m.reference)} className="min-w-0 flex-1 truncate text-left font-medium after:absolute after:inset-0" aria-label={`Chat with ${m.name}`}>{plain(m.name)}</button>
                <span className="tnum text-faint">{bytes(m.size)}</span>
              </li>))}
            </ul>)}
        </Panel>
      </div>
      <Modal open={report} onClose={() => setReport(false)} title="Hardware report" width="max-w-5xl"><div className="px-7 pb-7">{scanning ? <div className="mx-auto max-w-xl py-6"><ScanProgress /></div> : h ? <HardwareReport h={h} /> : <Empty title="No scan yet" />}</div></Modal>
    </div>
  );
}
