// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { Download, Shuffle, Square, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Pulse } from "../components/brand";
import { Progress } from "../components/Progress";
import { Select } from "../components/Select";
import { Button, Confirm, IconButton, LevelBadge, Modal, Notice, Segmented, cx } from "../components/ui";
import { api, errorText } from "../lib/api";
import { ago, bytes, duration, plain } from "../lib/format";
import { attempt, toast, useStore } from "../lib/store";
import type { Creation, MakeProgress, MediaModel } from "../lib/types";

const SHAPES = { square: [1, 1], wide: [1.5, 0.78], tall: [0.78, 1.5] } as const;
type Shape = keyof typeof SHAPES;
const STAGE: Record<string, string> = { starting: "Starting", loading: "Loading the model", drawing: "Drawing", finishing: "Finishing" };

const cache = new Map<string, string>();
function useFile(c: Creation | null, video: boolean) {
  const [url, setUrl] = useState<string | null>(c ? (cache.get(c.id) ?? null) : null);
  useEffect(() => {
    if (!c) return;
    const have = cache.get(c.id);
    if (have) return setUrl(have);
    let on = true;
    api.creationFile(c.id).then((b) => { const u = URL.createObjectURL(new Blob([b], { type: video ? "video/webm" : "image/png" })); cache.set(c.id, u); if (on) setUrl(u); }, () => {});
    return () => { on = false; };
  }, [c?.id]);
  return url;
}
function Media({ c, className, play }: { c: Creation; className?: string; play?: boolean }) {
  const video = c.kind === "video", url = useFile(c, video);
  if (!url) return <div className={cx("skeleton", className)} style={{ aspectRatio: `${c.width} / ${c.height}` }} />;
  return video ? <video src={url} muted loop playsInline autoPlay={play} controls={play} aria-label={c.prompt} onMouseEnter={(e) => void e.currentTarget.play().catch(() => {})} onMouseLeave={(e) => !play && e.currentTarget.pause()} className={className} /> : <img src={url} alt={c.prompt} className={className} />;
}

function Making({ p, onStop }: { p: MakeProgress; onStop: () => void }) {
  const [url, setUrl] = useState<string | null>(null);
  const install = useStore((s) => s.installProgress);
  const setup = p.stage === "starting" && install?.id === "sdcpp" ? install : null;
  useEffect(() => {
    if (!p.preview) return;
    let on = true, made = "";
    api.creationPreview().then((b) => { made = URL.createObjectURL(new Blob([b], { type: "image/png" })); if (on) setUrl(made); }, () => {});
    return () => { on = false; if (made) setTimeout(() => URL.revokeObjectURL(made), 400); };
  }, [p.preview]);
  const pct = setup ? (setup.total ? (setup.done / setup.total) * 100 : 0) : p.steps ? (p.stage === "finishing" ? 97 : (p.step / p.steps) * 94) : 0;
  return (
    <div className="rise">
      <div className="relative flex h-[46vh] items-center justify-center overflow-hidden rounded-xl bg-panel">
        {url ? <img src={url} alt="" className="h-full w-full object-contain transition-[filter] duration-420" style={{ filter: `blur(${Math.max(0, 10 - pct / 9)}px)` }} /> : <Pulse size={44} className="text-accent" />}
      </div>
      <div className="mt-4 flex items-center gap-5">
        <div className="flex-1"><Progress value={pct} active label="Progress" height={26} /></div>
        <Button onClick={onStop}><Square size={12} fill="currentColor" />Stop</Button>
      </div>
      <p className="tnum mt-2 text-sm text-muted" aria-live="polite">{setup ? `Getting the program that makes pictures${setup.total ? `, ${bytes(setup.done)} of ${bytes(setup.total)}` : ""}` : `${STAGE[p.stage]}${p.stage === "drawing" ? `, step ${p.step} of ${p.steps}` : ""}${p.etaSeconds ? `, about ${duration(p.etaSeconds)} left` : ""}`}</p>
    </div>
  );
}

export function Create() {
  const [models, setModels] = useState<MediaModel[] | null>(null);
  const [made, setMade] = useState<Creation[]>([]);
  const [model, setModel] = useState("");
  const [prompt, setPrompt] = useState("");
  const [avoid, setAvoid] = useState("");
  const [shape, setShape] = useState<Shape | null>(null);
  const [seconds, setSeconds] = useState("2");
  const [seed, setSeed] = useState("");
  const [steps, setSteps] = useState("");
  const [more, setMore] = useState(false);
  const [p, setP] = useState<MakeProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<Creation | null>(null);
  const [gone, setGone] = useState<Creation | null>(null);
  const local = useStore((s) => s.local);
  const alive = useRef(true);
  const m = models?.find((x) => x.id === model) ?? models?.[0];
  const reload = useCallback(() => void api.creations().then(setMade, () => {}), []);
  useEffect(() => {
    alive.current = true;
    reload();
    void api.mediaProgress().then((x) => x && setP(x), () => {});
    let offs: (() => void)[] = [], on = true;
    void Promise.all([listen<MakeProgress>("creations:progress", ({ payload }) => setP(payload)), listen("creations:changed", () => { reload(); void api.mediaProgress().then(setP, () => setP(null)); })]).then((f) => (on ? (offs = f) : f.forEach((x) => x())));
    return () => { on = alive.current = false; offs.forEach((f) => f()); };
  }, [reload]);
  useEffect(() => void api.mediaModels().then((x) => setModels(x.filter((y) => !y.missing)), () => setModels([])), [local]);
  const look: Shape = shape ?? (m?.kind === "video" ? "wide" : "square");
  const size = (k: Shape) => {
    if (!m) return [512, 512] as const;
    if (m.kind === "video") return k === "tall" ? [m.height, m.width] as const : k === "square" ? [m.height, m.height] as const : [m.width, m.height] as const;
    const f = (n: number, s: number) => Math.round((n * s) / m.multiple) * m.multiple;
    return [f(m.width, SHAPES[k][0]), f(m.height, SHAPES[k][1])] as const;
  };
  const start = async () => {
    if (!m || p) return;
    const [width, height] = size(look);
    setError(null);
    setP({ id: "", stage: "starting", step: 0, steps: 0, etaSeconds: null, preview: 0 });
    try {
      const c = await api.make({ model: m.id, prompt, avoid, width, height, steps: steps ? +steps : null, seconds: m.kind === "video" ? +seconds : null, seed: seed ? +seed : null });
      if (alive.current) setOpen(c);
      else toast(c.kind === "video" ? "Your video is ready in Create" : "Your picture is ready in Create", "good");
    } catch (e) {
      if ((e as { kind?: string }).kind !== "cancelled") { if (alive.current) setError(errorText(e)); else toast(errorText(e), "bad"); }
    } finally {
      setP(null);
      reload();
    }
  };
  const find = (finder: string) => useStore.setState({ finder });
  const noun = m?.kind === "video" ? "video" : "picture";
  return (
    <div className="h-full overflow-y-auto px-10 pt-8 pb-20">
      <h1 className="display text-4xl">Create</h1>
      <p className="mt-3 text-lg text-muted">Pictures and short videos, made on this computer.</p>
      {models && !models.length ? (
        <div className="rise mt-10 max-w-xl">
          <h2 className="text-2xl font-semibold tracking-tight">Pick a model to begin</h2>
          <p className="mt-2 text-muted">Pictures and videos each need their own kind of model. Fluffin looks at this computer and suggests one that runs well.</p>
          <div className="mt-6 flex gap-2"><Button variant="primary" onClick={() => find("image")}>Find a picture model</Button><Button onClick={() => find("video")}>Find a video model</Button></div>
        </div>
      ) : (
        <div className="mt-9 grid gap-x-12 gap-y-10 lg:grid-cols-[minmax(0,23rem)_minmax(0,1fr)]">
          <form className="space-y-5" onSubmit={(e) => { e.preventDefault(); void start(); }}>
            <label className="block"><span className="text-sm text-muted">What do you want to see?</span><textarea className="field mt-1.5 h-36 w-full resize-y text-base" value={prompt} placeholder="A small lighthouse at dusk, waves below, soft film photo" onChange={(e) => setPrompt(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && prompt.trim()) void start(); }} /></label>
            {m && <div><Select label="Model" className="w-full" value={m.id} options={(models ?? []).map((x) => ({ value: x.id, label: plain(x.name), hint: x.kind === "video" ? "Video" : "Picture" }))} onChange={setModel} /><p className="mt-2 flex items-center justify-between gap-3 text-sm text-muted"><span>{m.compat.headline}</span><LevelBadge level={m.compat.level} /></p></div>}
            <div className="flex flex-wrap items-center gap-3">
              <Segmented<Shape> label="Shape" value={look} onChange={setShape} options={[["square", "Square"], ["wide", "Wide"], ["tall", "Tall"]]} />
              {m?.kind === "video" && <Segmented label="Length" value={seconds} onChange={setSeconds} options={[["1", "1 s"], ["2", "2 s"], ["3", "3 s"], ["5", "5 s"]]} />}
            </div>
            <div>
              <button type="button" aria-expanded={more} onClick={() => setMore(!more)} className="text-sm text-muted hover:text-text">{more ? "Fewer options" : "More options"}</button>
              <div className="fold" data-open={more} inert={!more}><div><div className="space-y-4 pt-3">
                <label className="block"><span className="text-sm text-muted">Leave out</span><input className="field mt-1 w-full" value={avoid} placeholder="blurry, text" onChange={(e) => setAvoid(e.target.value)} /></label>
                <div className="flex gap-3">
                  <label className="block flex-1"><span className="text-sm text-muted">Steps</span><input type="number" min={1} max={60} className="field mt-1 w-full" value={steps} placeholder={String(m?.steps ?? "")} onChange={(e) => setSteps(e.target.value)} /></label>
                  <label className="block flex-1"><span className="text-sm text-muted">Seed</span><span className="mt-1 flex gap-1"><input type="number" min={0} className="field w-full" value={seed} placeholder="Random" onChange={(e) => setSeed(e.target.value)} /><IconButton label="Random seed" onClick={() => setSeed("")}><Shuffle size={15} /></IconButton></span></label>
                </div>
              </div></div></div>
            </div>
            <Button type="submit" variant="primary" className="h-11 w-full text-base" disabled={!m || !prompt.trim() || !!p} busy={!!p}>Make a {noun}</Button>
          </form>
          <div className="min-w-0 space-y-6">
            {error && <Notice tone="bad" action={<Button onClick={start}>Try again</Button>}>{error}</Notice>}
            {p && <Making p={p} onStop={() => attempt(api.cancelMedia())} />}
            {made.length > 0 ? <ul className="columns-2 gap-3 xl:columns-3">{made.map((c, i) => <li key={c.id} className="rise mb-3 break-inside-avoid" style={{ "--i": Math.min(i, 8) } as React.CSSProperties}><button type="button" onClick={() => setOpen(c)} className="group block w-full overflow-hidden rounded-lg text-left"><Media c={c} className="block w-full transition-transform duration-420 ease-(--ease) group-hover:scale-[1.03]" /></button></li>)}</ul>
              : !p && !error && <div className="flex h-[46vh] items-end rounded-xl bg-panel p-8"><p className="max-w-sm text-lg text-muted">What you make appears here. It stays on this computer until you delete it.</p></div>}
          </div>
        </div>
      )}
      <Modal open={!!open} onClose={() => setOpen(null)} width="max-w-4xl" title={open?.kind === "video" ? "Video" : "Picture"} footer={open && <><Button variant="ghost" onClick={() => { setPrompt(open.prompt); setSeed(String(open.seed)); setMore(true); setOpen(null); }}>Use these settings again</Button><span className="flex-1" /><Button onClick={() => setGone(open)}><Trash2 size={14} />Delete</Button><Button variant="primary" onClick={async () => { const f = await attempt(api.saveCreation(open.id)); if (f) toast(`Saved to ${f}`, "good"); }}><Download size={14} />Save a copy</Button></>}>
        {open && <div className="px-7 pb-2"><Media c={open} play className="mx-auto block max-h-[58vh] max-w-full rounded-lg" /><p className="selectable mt-4">{open.prompt}</p><p className="tnum mt-1 text-sm text-faint">{plain(open.model)}, {open.width} by {open.height}, made in {duration(open.seconds)}, {ago(open.createdAt)}</p></div>}
      </Modal>
      <Confirm open={!!gone} title="Delete this?" action="Delete" danger onClose={() => setGone(null)} onConfirm={async () => { const g = gone!; setGone(null); setOpen(null); await attempt(api.deleteCreation(g.id)); reload(); }}>It is removed from this computer. Copies you saved elsewhere stay.</Confirm>
    </div>
  );
}
