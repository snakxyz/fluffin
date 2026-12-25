import { ChevronDown, ExternalLink, RefreshCw } from "lucide-react";
import { useEffect, useState, type CSSProperties } from "react";
import { FitBar } from "../components/FitBar";
import { Glide } from "../components/Glide";
import { BuildRow } from "../components/ModelCard";
import { Button, Empty, IconButton, LevelBadge, Notice, Skeleton, Title, cx } from "../components/ui";
import { api, errorText } from "../lib/api";
import { CATEGORY, ago, bytes, count, params, plain, tokens } from "../lib/format";
import { attempt, openModel, refreshCatalog, useStore } from "../lib/store";
import type { Card, Recommendation } from "../lib/types";

/** One Muse model: what it is, how it fits here, and everyone who packages it. */
function Family({ rec, builds, about, i }: { rec: Recommendation; builds: Card[]; about: string; i: number }) {
  const [open, setOpen] = useState(false);
  const c = rec.card, p = c.pick;
  const facts: [string, string][] = [["Parameters", params(p?.params ?? c.params)], ["Context", c.contextLength ? `${tokens(c.contextLength)} tokens` : "Unknown"], ["Suggested download", `${p?.compat.sizeExact ? "" : "~"}${bytes(p?.size)}`], ["Downloads", count(c.downloads)]];
  return (
    <li className="rise border-t border-line pt-7 pb-8" style={{ "--i": i } as CSSProperties}>
      <div className="grid gap-x-14 gap-y-6 lg:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)]">
        <div className="min-w-0">
          <h2 className="display text-3xl"><button type="button" className="text-left transition-opacity hover:opacity-75" onClick={() => openModel(c.key)}>{plain(c.name)}</button></h2>
          <p className="mt-3 max-w-prose text-muted">{about}</p>
          <p className="mt-2 text-sm text-faint">{[...c.categories.map((x) => CATEGORY[x] ?? x), ...(c.capabilities.includes("tools") ? ["Tools"] : []), `${c.license ?? "Unknown"} licence`].join(", ")}</p>
          <div className="mt-6 flex flex-wrap gap-2">
            <Button variant="primary" onClick={() => openModel(c.key)}>Choose a version</Button>
            <Button variant="ghost" aria-expanded={open} onClick={() => setOpen(!open)}>{builds.length} {builds.length === 1 ? "source" : "sources"}<ChevronDown size={14} className={cx("transition-transform duration-420 ease-(--spring)", open && "rotate-180")} /></Button>
          </div>
        </div>
        <div className="min-w-0">
          <div className="mb-3 flex items-baseline justify-between gap-4"><span className="font-medium">{rec.title}</span>{p && <LevelBadge level={p.compat.level} />}</div>
          {p && <FitBar compat={p.compat} tall />}
          <p className="tnum mt-2 text-sm text-muted">{rec.why[1]}</p>
          <dl className="mt-5 grid grid-cols-2 gap-x-8 gap-y-3">{facts.map(([k, v]) => <div key={k}><dt className="text-sm text-faint">{k}</dt><dd className="tnum font-medium">{v}</dd></div>)}</dl>
        </div>
      </div>
      <div className="fold" data-open={open} inert={!open}><div><ul className="relative -mx-3 mt-6"><Glide />{builds.map((b) => <BuildRow key={b.key} card={b} />)}</ul></div></div>
    </li>
  );
}

/** Why an official file cannot run here. Read from what Meta calls it. */
function why(c: Card): string {
  const n = c.name.toLowerCase();
  if (n.includes("assistant")) return "A small helper that makes the full model faster in server software. It cannot chat by itself.";
  if (n.includes("nvfp4")) return "Packed for NVIDIA Blackwell cards and server software.";
  if (n.includes("executorch")) return "For phones and small devices, through ExecuTorch.";
  if (n.includes("int4")) return "A packed form for developers. Choose a GGUF version above to run this model here.";
  return "The original files, for developers. A version for this app has to be in GGUF form.";
}
function Rest({ cards }: { cards: Card[] }) {
  if (!cards.length) return null;
  return (
    <section className="mt-6 border-t border-line pt-7">
      <h2 className="display text-2xl">Everything else Meta publishes</h2>
      <p className="mt-3 max-w-prose text-muted">Official Muse files that this app cannot run, and why. None of Meta's downloads makes videos or pictures. Muse can look at pictures and videos you attach in a chat.</p>
      <ul className="relative -mx-3 mt-5"><Glide />{cards.map((c) => (
        <li key={c.key} data-glide className="relative grid grid-cols-[minmax(0,1fr)_minmax(0,1.3fr)_auto] items-center gap-6 px-3 py-3">
          <div className="min-w-0"><p className="truncate font-medium">{c.name}</p><p className="tnum text-sm text-faint">{[c.params && `${params(c.params)} parameters`, c.gated && "Meta approves each request"].filter(Boolean).join(", ")}</p></div>
          <p className="text-sm text-muted">{why(c)}</p>
          <IconButton label={`Open ${c.name} on Hugging Face`} onClick={() => attempt(api.openLink(c.url))}><ExternalLink size={15} /></IconButton>
        </li>))}</ul>
    </section>
  );
}

export function Explore() {
  const { catalogRev: rev, catalog: cat, recommendations: recs, hardware } = useStore();
  const localOnly = useStore((s) => s.settings.localOnly);
  const [all, setAll] = useState<Card[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let on = true;
    api.query({ sort: "best", showDuplicates: true, page: 0, pageSize: 60 }).then((r) => { if (on) { setAll(r.items); setError(null); } }, (e) => on && setError(errorText(e)));
    return () => { on = false; };
  }, [rev, recs]);
  const failed = cat?.sources.filter((s) => s.ok === false) ?? [];
  return (
    <div className="h-full overflow-y-auto px-10 pt-8 pb-24">
      <Title sub="Meta's open models, from Meta and from packagers that leave them unchanged. Free to download, and they run on this computer." action={<>
        <span className="text-sm text-faint">{cat?.refreshing ? `Checking ${cat.done} of ${cat.steps}` : `Checked ${cat?.refreshedAt ? ago(cat.refreshedAt) : "never"}`}</span>
        <IconButton label="Check for new models" disabled={cat?.refreshing || localOnly} onClick={() => refreshCatalog(true)}><RefreshCw size={16} className={cx(cat?.refreshing && "animate-spin")} /></IconButton>
      </>}>Muse models</Title>
      <div className="mt-6 space-y-2 empty:hidden">
        {error && <Notice tone="bad">{error}</Notice>}
        {localOnly && <Notice>Local-only mode is on. You see the list saved on this computer.</Notice>}
        {!localOnly && failed.map((s) => <Notice key={s.id} tone="warn" action={<Button onClick={() => refreshCatalog(true)}>Try again</Button>}>{s.name} could not be reached: {s.error} {cat?.models ? "Showing saved results." : ""}</Notice>)}
        {recs?.length ? !recs.some((r) => ["excellent", "good", "limited"].includes(r.card.pick?.compat.level ?? "")) && <Notice tone="warn">No Muse model fits this computer well. They start at about 10 GB and want a graphics card with 16 GB or more, or 32 GB of system memory and patience.</Notice> : null}
      </div>
      {!recs || !all || (!recs.length && cat?.refreshing) ? <div className="mt-8 space-y-4">{[0, 1, 2].map((i) => <Skeleton key={i} className="h-52" />)}</div>
        : !recs.length ? <Empty title={hardware ? "The list is empty" : "Scan this computer first"} action={hardware ? <Button disabled={localOnly} onClick={() => refreshCatalog(true)}>Load the models</Button> : undefined}>{hardware ? "Connect to the internet once to load it. It is then kept on this computer." : "Muse AI rates each model against your hardware. Start the scan on Home."}</Empty>
        : <ul className="mt-9">{recs.map((r, i) => <Family key={r.slot} rec={r} i={i} builds={all.filter((c) => c.family === r.card.family && !c.cloud && c.runtimes.length > 0)}
            // Only the Ollama library describes what a model is for; the others describe the files.
            about={all.find((c) => c.family === r.card.family && c.source === "ollama")?.description ?? r.card.description} />)}</ul>}
      {!!recs?.length && all && <Rest cards={all.filter((c) => c.source === "huggingface" && c.creator === "meta-models" && !c.runtimes.length).sort((a, b) => a.name.localeCompare(b.name))} />}
    </div>
  );
}
