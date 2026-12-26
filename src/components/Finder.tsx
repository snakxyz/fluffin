// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { ArrowLeft, BookOpen, Brain, Clapperboard, Code2, Image, Languages, MessageSquare, ScanEye, Zap, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorText } from "../lib/api";
import { bytes, plain } from "../lib/format";
import { go, openModel, refreshCatalog, scan, startChat, useStore } from "../lib/store";
import type { Recommendation } from "../lib/types";
import { ScanProgress } from "./Hardware";
import { Button, LevelBadge, Modal, Notice, cx } from "./ui";

export const PURPOSES: { id: string; name: string; about: string; icon: LucideIcon }[] = [
  { id: "chat", name: "Chatting", about: "Questions, ideas, everyday talk", icon: MessageSquare },
  { id: "coding", name: "Coding", about: "Writing and fixing programs", icon: Code2 },
  { id: "image", name: "Making pictures", about: "From a description", icon: Image },
  { id: "video", name: "Making videos", about: "Short clips from a description", icon: Clapperboard },
  { id: "vision", name: "Reading pictures", about: "Photos, screenshots, documents", icon: ScanEye },
  { id: "reasoning", name: "Hard questions", about: "Maths, logic, careful thinking", icon: Brain },
  { id: "fast", name: "Quick answers", about: "Small and fast", icon: Zap },
  { id: "writing", name: "Writing", about: "Texts and translation", icon: Languages },
];

type Step = "ask" | "scan" | "done";
export function Finder() {
  const want = useStore((s) => s.finder);
  const [purpose, setPurpose] = useState<string | null>(null);
  const [step, setStep] = useState<Step>("ask");
  const [found, setFound] = useState<Recommendation[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const local = useStore((s) => s.local), offline = useStore((s) => s.settings.localOnly);
  const close = () => useStore.setState({ finder: null });
  const p = PURPOSES.find((x) => x.id === purpose);

  const run = async (id: string) => {
    setPurpose(id);
    setStep("scan");
    setError(null);
    try {
      await scan();
      if (!useStore.getState().catalog?.models && !offline) await refreshCatalog(true);
      setFound(await api.bestFor(id));
    } catch (e) {
      setError(errorText(e));
      setFound([]);
    }
    setStep("done");
  };
  useEffect(() => {
    if (want == null) return;
    setStep("ask");
    setPurpose(null);
    if (want) void run(want);
  }, [want]);

  const get = async (r: Recommendation) => {
    setOpening(r.card.key);
    try {
      const d = await api.detail(r.card.key, undefined, false);
      const v = d.recommended ?? d.variants[0]?.id;
      if (!v) throw new Error("No version can be downloaded.");
      useStore.setState({ finder: null, confirm: { key: r.card.key, variant: v } });
    } catch {
      close();
      openModel(r.card.key);
    } finally {
      setOpening(null);
    }
  };
  const act = (r: Recommendation, main: boolean) => {
    const have = local?.models.find((m) => m.key === r.card.key && !m.missing);
    if (have) return <Button variant={main ? "primary" : "secondary"} onClick={() => { close(); if (have.chat) void startChat(have.reference); else go("create"); }}>{have.chat ? "Chat" : "Open Create"}</Button>;
    return <Button variant={main ? "primary" : "secondary"} busy={opening === r.card.key} onClick={() => get(r)}>Download</Button>;
  };
  const [best, ...rest] = found;
  return (
    <Modal open={want != null} onClose={close} width="max-w-2xl" title={step === "ask" ? "What do you need a model for?" : step === "scan" ? "Looking at this computer" : best ? `Best for ${p?.name.toLowerCase()} here` : "Nothing fits well"}
      footer={step === "done" ? <><Button variant="ghost" onClick={() => setStep("ask")}><ArrowLeft size={15} />Something else</Button><span className="flex-1" /><Button onClick={() => { close(); useStore.setState({ exploreText: "" }); go("explore"); }}>See all models</Button></> : undefined}>
      <div className="px-7 pt-1 pb-7">
        {step === "ask" && <div className="-mx-3 grid grid-cols-2 gap-1">{PURPOSES.map(({ id, name, about, icon: I }, i) => (
          <button key={id} type="button" onClick={() => run(id)} className="rise group flex items-center gap-4 rounded-xl px-3 py-3.5 text-left transition-colors hover:bg-raised" style={{ "--i": i } as React.CSSProperties}>
            <span className="flex size-11 shrink-0 items-center justify-center rounded-lg bg-raised text-muted transition-colors group-hover:bg-text group-hover:text-bg"><I size={19} /></span>
            <span><span className="block font-semibold">{name}</span><span className="block text-sm text-muted">{about}</span></span>
          </button>))}</div>}
        {step === "scan" && <div className="py-2"><ScanProgress /></div>}
        {step === "done" && error && <Notice tone="bad">{error}</Notice>}
        {step === "done" && !error && !best && <p className="max-w-prose text-muted">{offline && !useStore.getState().catalog?.models ? "Local-only mode is on and no model list is saved yet, so there is nothing to compare." : purpose === "video" ? "Making videos needs a graphics card with its own memory, and this computer has none that is large enough. Making pictures may still work." : "No model of this kind runs well enough on this computer to suggest it. The full list also shows the ones that would be slow."}</p>}
        {step === "done" && best && <>
          <div className="rise flex items-start justify-between gap-6">
            <div className="min-w-0">
              <p className="display text-3xl break-words">{plain(best.card.name)}</p>
              <p className="mt-2 flex items-center gap-4 text-muted">{best.card.creator}{best.card.pick && <LevelBadge level={best.card.pick.compat.level} />}</p>
            </div>
            <span className="shrink-0 pt-1">{act(best, true)}</span>
          </div>
          <ul className="rise mt-4 space-y-1 text-muted" style={{ "--i": 2 } as React.CSSProperties}>{best.why.map((w) => <li key={w}>{w}</li>)}</ul>
          {rest.length > 0 && <div className="rise mt-8" style={{ "--i": 4 } as React.CSSProperties}>
            <h3 className="text-sm text-faint">Also good</h3>
            <ul className="divide-y divide-line">{rest.map((r) => (
              <li key={r.card.key} className="flex items-center gap-5 py-3">
                <button type="button" onClick={() => { close(); openModel(r.card.key); }} className={cx("min-w-0 flex-1 text-left")}><span className="block truncate font-medium hover:underline">{plain(r.card.name)}</span><span className="block truncate text-sm text-muted">{r.card.creator}, {bytes(r.card.pick?.size)}</span></button>
                {r.card.pick && <LevelBadge level={r.card.pick.compat.level} />}{act(r, false)}
              </li>))}</ul>
          </div>}
          <p className="mt-6 flex items-center gap-2 text-sm text-faint"><BookOpen size={14} />Ranked by how it fits this computer, its size, how new it is and how many people use it.</p>
        </>}
      </div>
    </Modal>
  );
}
