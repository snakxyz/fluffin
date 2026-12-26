// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { ChevronLeft, ChevronRight, RefreshCw, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { ModelRow } from "../components/ModelCard";
import { Select } from "../components/Select";
import { Button, Empty, IconButton, Notice, Skeleton, Toggle, cx } from "../components/ui";
import { api, errorText } from "../lib/api";
import { CATEGORY, LEVEL, LICENSE, ago } from "../lib/format";
import { attempt, refreshCatalog, toast, useSimple, useStore } from "../lib/store";
import type { Level, LicenseClass, Query, QueryResult } from "../lib/types";

const START: Query = { sort: "best", runnableOnly: true, freeOnly: true, page: 0, pageSize: 24 };
const SORTS = { best: "Best fit first", popular: "Most popular", trending: "Trending", updated: "Recently updated", smallest: "Smallest", largest: "Largest" };

function Pick<V extends string>({ label, any, value, options, onChange }: { label: string; any: string; value: V | null | undefined; options: [V, string, number?][]; onChange: (v: V | null) => void }) {
  return <Select label={label} className="max-w-44" active={!!value} value={value ?? ""} options={[{ value: "", label: any }, ...options.map(([v, l, n]) => ({ value: v as string, label: l, hint: n }))]} onChange={(v) => onChange((v || null) as V | null)} />;
}

export function Explore() {
  const simple = useSimple();
  const text = useStore((s) => s.exploreText);
  const rev = useStore((s) => s.catalogRev);
  const cat = useStore((s) => s.catalog);
  const localOnly = useStore((s) => s.settings.localOnly);
  const [q, setQ] = useState<Query>(START);
  const [res, setRes] = useState<QueryResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [online, setOnline] = useState(false);
  const [more, setMore] = useState(false);
  const [wide, setWide] = useState(false);
  const [local, bump] = useState(0);
  const top = useRef<HTMLDivElement>(null);
  const change = (p: Partial<Query>) => setQ((s) => ({ ...s, page: 0, ...p }));
  const type = (t: string) => { useStore.setState({ exploreText: t }); setQ((s) => ({ ...s, page: 0 })); };
  useEffect(() => {
    let on = true;
    const t = setTimeout(() => api.query({ ...q, text }).then((r) => { if (on) { setRes(r); setError(null); } }, (e) => on && setError(errorText(e))), 60);
    return () => { on = false; clearTimeout(t); };
  }, [q, text, rev, local]);
  useEffect(() => { void top.current?.scrollTo({ top: 0 }); }, [q]);
  const searchOnline = async () => {
    setOnline(true);
    const n = await attempt(api.searchOnline(text));
    setOnline(false);
    if (n != null) { bump((x) => x + 1); toast(n ? `Found ${n} more ${n === 1 ? "model" : "models"} online` : "No new models found online"); }
  };
  const loadMore = async () => {
    setMore(true);
    const r = await attempt(api.catalogMore());
    setMore(false);
    if (r) { useStore.setState({ catalog: r }); bump((x) => x + 1); }
  };
  const failed = cat?.sources.filter((s) => s.ok === false) ?? [];
  const filtered = JSON.stringify({ ...q, page: 0 }) !== JSON.stringify(START);
  return (
    <div className="flex h-full flex-col">
      <div className="space-y-3 border-b border-line px-8 pt-5 pb-3.5">
        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search size={15} className="absolute top-2.5 left-3 text-faint" />
            <input aria-label="Search the catalogue" placeholder="Name, maker or purpose" className="field h-9 w-full pl-9" value={text} onChange={(e) => type(e.target.value)} onKeyDown={(e) => e.key === "Enter" && text.trim() && !localOnly && void searchOnline()} />
          </div>
          <Button className="h-9" busy={online} disabled={!text.trim() || localOnly} onClick={searchOnline}>Search online</Button>
          <Select label="Sort" className="h-9 w-40" value={q.sort ?? "best"} options={Object.entries(SORTS).map(([value, label]) => ({ value, label }))} onChange={(sort) => change({ sort })} />
          <span className="pl-1 text-sm whitespace-nowrap text-faint">{cat?.refreshing ? `Refreshing ${cat.done} of ${cat.steps}` : `Updated ${cat?.refreshedAt ? ago(cat.refreshedAt) : "never"}`}</span>
          <IconButton label="Refresh catalogue" disabled={cat?.refreshing} onClick={() => refreshCatalog(true)}><RefreshCw size={15} className={cx(cat?.refreshing && "animate-spin")} /></IconButton>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Pick label="Purpose" any="Any purpose" value={q.category} options={Object.entries(CATEGORY)} onChange={(category) => change({ category, ...(category && ["audio", "embedding"].includes(category) ? { runnableOnly: false } : {}) })} />
          <Pick<Level> label="Compatibility" any="Any fit" value={q.level} options={[["excellent", LEVEL.excellent.label], ["good", "Good or better"], ["limited", "Limited or better"]]} onChange={(level) => change({ level })} />
          <Button variant="ghost" aria-expanded={wide} onClick={() => setWide(!wide)}>{wide ? "Fewer filters" : "More filters"}</Button>
          <span className="flex-1" />
          <label className="mr-3 flex h-8 items-center gap-2 text-sm text-muted"><Toggle label="Only models Fluffin can run" checked={!!q.runnableOnly} onChange={(runnableOnly) => change({ runnableOnly })} />Runs in Fluffin</label>
          {filtered && <Button variant="ghost" onClick={() => setQ(START)}>Reset filters</Button>}
        </div>
        <div className="fold" data-open={wide} inert={!wide}><div><div className="flex flex-wrap items-center gap-2 pt-1">
          <Pick<"gpu" | "cpu"> label="Runs on" any="GPU or CPU" value={q.fits} options={[["gpu", "Fits the GPU"], ["cpu", "Runs on the CPU"]]} onChange={(fits) => change({ fits })} />
          <Pick label="Source" any="Any source" value={q.source} options={[["huggingface", "Hugging Face"], ["ollama", "Ollama library"]]} onChange={(source) => change({ source })} />
          {!simple && <><Pick label="Format" any="Any format" value={q.format} options={[["gguf", "GGUF"], ["safetensors", "Safetensors"]]} onChange={(format) => change({ format, ...(format === "safetensors" ? { runnableOnly: false } : {}) })} />
          <Pick label="Quantisation" any="Any precision" value={q.quant} options={(res?.quants ?? []).map(([v, n]) => [v, v, n])} onChange={(quant) => change({ quant })} /></>}
          <Pick<LicenseClass> label="Licence type" any="Any licence type" value={q.licenseClass} options={(Object.keys(LICENSE) as LicenseClass[]).map((k) => [k, LICENSE[k].label])} onChange={(licenseClass) => change({ licenseClass })} />
          <Pick label="Licence" any="Any licence" value={q.license} options={(res?.licenses ?? []).map(([v, n]) => [v, v, n])} onChange={(license) => change({ license })} />
          <label className="mr-3 flex h-8 items-center gap-2 text-sm text-muted"><Toggle label="Hide cloud and gated models" checked={!!q.freeOnly} onChange={(freeOnly) => change({ freeOnly })} />Free to download</label>
          <label className="mr-3 flex h-8 items-center gap-2 text-sm text-muted"><Toggle label="Show copies of the same model" checked={!!q.showDuplicates} onChange={(showDuplicates) => change({ showDuplicates })} />Show copies</label>
        </div></div></div>
      </div>
      <div ref={top} className="min-h-0 flex-1 overflow-y-auto px-8 pb-20">
        <div className="mt-4 space-y-2 empty:hidden">
          {error && <Notice tone="bad">{error}</Notice>}
          {localOnly && <Notice>Local-only mode is on. You are browsing the catalogue saved on this computer.</Notice>}
          {!localOnly && failed.map((s) => <Notice key={s.id} tone="warn" action={<Button onClick={() => refreshCatalog(true)}>Try again</Button>}>{s.name} could not be reached: {s.error} {cat?.models ? "Showing saved results." : ""}</Notice>)}
        </div>
        {!res || (res.total === 0 && cat?.refreshing) ? <div className="mt-4 space-y-2">{Array.from({ length: 7 }, (_, i) => <Skeleton key={i} className="h-19" />)}</div>
          : res.total === 0 ? <Empty title={cat?.models ? "No model matches" : "The catalogue is empty"} action={<>{cat?.models ? <Button onClick={() => { setQ(START); type(""); }}>Clear search and filters</Button> : <Button onClick={() => refreshCatalog(true)} disabled={localOnly}>Refresh catalogue</Button>}{text.trim() && !localOnly && <Button variant="primary" busy={online} onClick={searchOnline}>Search online</Button>}</>}>{cat?.models ? "Try fewer filters, or search the registries directly." : "Connect to the internet once to load it. It is then kept on this computer."}</Empty>
          : <>
              <div className={cx("model-row sticky top-0 z-10 -mx-3 h-9 border-b border-line bg-bg px-3 text-sm text-faint")}><span>{res.total.toLocaleString("en")} {res.total === 1 ? "model" : "models"}</span><span>Size</span><span className="expert">Context</span><span>Popularity</span><span>Memory it takes here</span><span /></div>
              <ul key={JSON.stringify(q)} className="appear -mx-3">{res.items.map((c) => <ModelRow key={c.key} card={c} />)}</ul>
              <div className="mt-6 flex items-center justify-center gap-3">
                <Button disabled={res.page === 0} onClick={() => setQ((s) => ({ ...s, page: res.page - 1 }))}><ChevronLeft size={15} />Previous</Button>
                <span className="tnum text-sm text-muted">Page {res.page + 1} of {res.pages}</span>
                <Button disabled={res.page + 1 >= res.pages} onClick={() => setQ((s) => ({ ...s, page: res.page + 1 }))}>Next<ChevronRight size={15} /></Button>
                {res.page + 1 >= res.pages && cat?.canLoadMore && !localOnly && <Button variant="primary" busy={more} onClick={loadMore}>Load more from Hugging Face</Button>}
              </div>
            </>}
      </div>
    </div>
  );
}
