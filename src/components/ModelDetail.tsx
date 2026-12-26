// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { Columns2, Download, ExternalLink, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorText } from "../lib/api";
import { CATEGORY, LICENSE, RUNTIME, access, ago, bytes, count, params, plain, tokens } from "../lib/format";
import { attempt, openModel, toggleCompare, useSimple, useStore } from "../lib/store";
import type { Compat, ModelDetail as Detail, Reason } from "../lib/types";
import { Glyph } from "./brand";
import { Glide } from "./Glide";
import { FitBar } from "./FitBar";
import { Facts, SOURCE } from "./ModelCard";
import { Select } from "./Select";
import { Button, LevelBadge, Modal, Notice, Skeleton, Tag, cx } from "./ui";

const CONTEXTS = [2048, 4096, 8192, 16384, 32768, 65536, 131072];
const TONE: Record<Reason["tone"], string> = { good: "bg-great", warn: "bg-limited", bad: "bg-bad", info: "bg-faint" };

export function CompatPanel({ compat: c }: { compat: Compat }) {
  return (
    <div>
      <div className="mb-3 flex items-start justify-between gap-4">
        <p className="font-medium">{c.headline}</p>
        <LevelBadge level={c.level} />
      </div>
      <FitBar compat={c} detailed />
      <ul className="mt-3 space-y-1 text-sm text-muted">
        {c.reasons.map((r) => (
          <li key={r.text} className="flex gap-2">
            <span className={cx("mt-1.5 size-1.5 shrink-0 rounded-full", TONE[r.tone])} />
            {r.text}
          </li>
        ))}
        {!c.kvExact && c.total > 0 && (
          <li className="flex gap-2">
            <span className={cx("mt-1.5 size-1.5 shrink-0 rounded-full", TONE.info)} />
            Context memory is a typical value for this size.
          </li>
        )}
      </ul>
    </div>
  );
}

export function ModelDetail() {
  const key = useStore((s) => s.detailKey);
  const settings = useStore((s) => s.settings);
  const jobs = useStore((s) => s.downloads);
  const local = useStore((s) => s.local);
  const compare = useStore((s) => s.compare);
  const [ctx, setCtx] = useState(settings.defaultContext);
  const [d, setD] = useState<Detail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = async (force: boolean) => {
    if (!key) return;
    setBusy(true);
    setError(null);
    try {
      const r = await api.detail(key, ctx, force);
      if (useStore.getState().detailKey !== key) return;
      setD(r);
      setSel((s) => (s && r.variants.some((v) => v.id === s) ? s : (r.recommended ?? r.variants[0]?.id ?? null)));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    setD(null);
    setSel(null);
  }, [key]);
  useEffect(() => void load(false), [key, ctx]);

  const e = d?.entry;
  const v = d?.variants.find((x) => x.id === sel);
  const simple = useSimple();
  const maxCtx = e?.contextLength ?? 131072;
  const owned = (id: string) => (e?.source === "ollama" ? local?.models.some((m) => m.reference === `ollama:${e.id}:${id}`) : local?.models.some((m) => m.key === key && m.path?.replaceAll("\\", "/").endsWith(id)));
  const active = (id: string) => jobs.some((j) => j.key === key && j.variant === id && ["queued", "downloading", "verifying", "paused"].includes(j.state));
  const runnable = !!e?.runtimes.length;

  return (
    <Modal open={!!key} onClose={() => openModel(null)} side width="max-w-3xl" title={e ? <><span className="block break-words">{plain(e.name)}</span><span className="mt-2 flex items-center gap-2 text-sm font-normal tracking-normal text-faint" style={{ fontStretch: "100%" }}><Glyph seed={e.creator} size={20} />Packaged by {e.creator}, from {SOURCE[e.source]}</span></> : (key?.replace(/^\w+:/, "") ?? "")}
      footer={e && (
        <>
          <Button variant="ghost" onClick={() => attempt(api.openLink(e.url))}><ExternalLink size={14} />Model page</Button>
          <Button variant="ghost" onClick={() => toggleCompare(e.key)}><Columns2 size={14} />{compare.includes(e.key) ? "Remove from comparison" : "Compare"}</Button>
          <span className="flex-1" />
          {v && runnable && !e.cloud && !e.gated && (
            <Button variant="primary" disabled={owned(v.id) || active(v.id)} onClick={() => useStore.setState({ confirm: { key: e.key, variant: v.id, context: ctx } })}>
              <Download size={14} />
              {owned(v.id) ? "Installed" : active(v.id) ? "In downloads" : `Download ${v.label}`}
            </Button>
          )}
        </>
      )}>
      <div className="space-y-9 px-7 pt-2 pb-7">
        {error && <Notice tone="bad" action={<Button onClick={() => load(true)}>Try again</Button>}>{error}</Notice>}
        {!d && !error && <><Skeleton className="h-16" /><Skeleton className="h-40" /><Skeleton className="h-56" /></>}
        {e && d && (
          <>
            <div>
              <p className="selectable text-muted">{d.summary ?? e.description}</p>
              <div className="mt-3 flex flex-wrap gap-1.5">
                <Tag>{access(e)}</Tag>
                <Tag title={LICENSE[e.licenseClass].hint}>{e.license ? `${LICENSE[e.licenseClass].label}: ${e.license}` : "Unknown licence"}</Tag>
                {e.categories.map((c) => <Tag key={c}>{CATEGORY[c] ?? c}</Tag>)}
                {e.capabilities.filter((c) => !e.categories.includes(c)).map((c) => <Tag key={c}>{c}</Tag>)}
              </div>
            </div>
            {e.gated && <Notice tone="warn">The publisher asks you to accept their terms on Hugging Face first. Download the GGUF file from the model page, then import it under Installed.</Notice>}
            {e.cloud && <Notice tone="warn">This model runs on Ollama's servers, not on your computer. It has usage limits and your messages leave this device. Fluffin does not offer it for local use.</Notice>}
            {!runnable && !e.cloud && <Notice>Fluffin cannot run this kind of model ({e.task?.replaceAll("-", " ") ?? e.format}). It is listed for reference.</Notice>}
            {e.customCode && <Notice tone="warn">This repository contains custom Python code that other tools may ask you to trust. Fluffin never downloads or runs it; only GGUF model files are used.</Notice>}

            {runnable && v?.compat && (
              <section aria-label="Compatibility">
                <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
                  <h3 className="text-lg font-semibold tracking-tight">How {v.label} fits this computer</h3>
                  {!simple && !e.runtimes.includes("sdcpp") && <Select label="Context" value={String(ctx)} onChange={(x) => setCtx(+x)} options={[...new Set([...CONTEXTS, ctx])].sort((a, b) => a - b).filter((c) => c <= Math.max(maxCtx, ctx)).map((c) => ({ value: String(c), label: `${tokens(c)} context` }))} />}
                </div>
                <div className=""><CompatPanel compat={v.compat} /></div>
              </section>
            )}

            {d.variants.length > 0 && (
              <section>
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-lg font-semibold tracking-tight">Versions</h3>
                  <span className="flex items-center gap-1 text-sm text-faint">
                    Checked {ago(d.fetchedAt)}
                    <Button variant="ghost" busy={busy} onClick={() => load(true)} aria-label="Check again">{!busy && <RefreshCw size={14} />}</Button>
                  </span>
                </div>
                <p className="mb-3 text-sm text-muted">{e.source === "ollama" ? "Larger sizes answer better and need more memory." : simple ? "Bigger versions answer better, smaller ones are faster. The suggested one fits this computer best." : "The same model, stored with more or fewer bits per number. Fewer bits means smaller and faster, but less accurate."}</p>
                <div role="radiogroup" aria-label="Version" className="relative -mx-3"><Glide />
                  {d.variants.map((x) => (
                    <button key={x.id} type="button" role="radio" data-glide aria-checked={x.id === sel} onClick={() => setSel(x.id)} className={cx("relative flex h-10 w-full items-center gap-3 rounded-lg px-3 text-left text-sm transition-colors", x.id === sel && "bg-raised")}>
                      <span className={cx("size-3.5 shrink-0 rounded-full border transition-[border-width] duration-150", x.id === sel ? "border-4 border-text" : "border-faint")} />
                      <span className="min-w-0 flex-1 truncate font-medium">{x.label}{x.id === d.recommended && <span className="ml-2 font-normal text-muted">Suggested</span>}{owned(x.id) && <span className="ml-2 font-normal text-faint">Installed</span>}</span>
                      <span className="tnum text-muted">{x.size ? `${x.sizeExact ? "" : "~"}${bytes(x.size)}` : "Unknown size"}</span>
                      <span className="w-32 text-right">{x.compat && runnable && <LevelBadge level={x.compat.level} />}</span>
                    </button>
                  ))}
                </div>
                {d.projector && <p className="mt-2 text-sm text-faint">Includes a {bytes(d.projector.size)} file that lets the model see images.</p>}
              </section>
            )}
            {d.parts && d.parts.length > 0 && <p className="-mt-6 text-sm text-faint">Also downloads what it needs: {d.parts.map((p) => `${p.role.toLowerCase()} (${bytes(p.size)}, ${p.repo})`).join(" and ")}. Shared with other models that use the same files.</p>}
            {d.variants.length === 0 && !e.cloud && <Notice>This repository has no GGUF files that Fluffin can download.</Notice>}

            <section>
              <h3 className="mb-2 text-lg font-semibold tracking-tight">Details</h3>
              <Facts className="grid-cols-2 gap-x-8" rows={[
                ["Parameters", e.params ? `${params(e.params)}${e.paramsPublished ? "" : " (from name)"}` : "Unknown"],
                ...(simple ? [] : [
                  ["Architecture", e.architecture ?? "Unknown"],
                  ["Context window", e.contextLength ? `${e.contextLength.toLocaleString("en")} tokens` : "Unknown"],
                  ["Layers", d.header?.blockCount ? String(d.header.blockCount) : "Unknown"],
                  ["Runs with", e.runtimes.map((r) => RUNTIME[r]).join(", ") || "Nothing here yet"],
                ] as [string, string][]),
                ["Based on", e.baseModel ?? "Unknown"],
                [e.source === "ollama" ? "Downloads" : "Downloads (30 days)", count(e.downloads)],
                ["Updated", ago(e.updatedAt)],
              ]} />
              <p className="mt-3 text-sm text-faint">{LICENSE[e.licenseClass].hint}</p>
            </section>
          </>
        )}
      </div>
    </Modal>
  );
}
