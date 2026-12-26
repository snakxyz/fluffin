// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { ExternalLink, FolderOpen, Import, MessageSquare, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Glyph } from "../components/brand";
import { useSetup } from "../components/Hardware";
import { Progress } from "../components/Progress";
import { Button, Confirm, Empty, IconButton, Modal, Notice, Panel, Skeleton, Tag, Title, cx } from "../components/ui";
import { api, errorText } from "../lib/api";
import { RUNTIME, ago, bytes, plain, tokens } from "../lib/format";
import { attempt, go, openModel, refreshEngines, refreshLocal, setupEngine, startChat, toast, updateSettings, useSimple, useStore } from "../lib/store";
import type { LlamaPlan, LocalModel } from "../lib/types";

export const engineName = (id: string) => RUNTIME[id] ?? useStore.getState().settings.customServers.find((c) => c.id === id || `custom-${c.id}` === id)?.name ?? id;

export function LlamaInstall({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [plan, setPlan] = useState<LlamaPlan | null>(null);
  const [build, setBuild] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const p = useStore((s) => s.installProgress);
  useEffect(() => {
    if (!open || busy) return;
    setPlan(null);
    setError(null);
    api.planLlama().then((x) => { setPlan(x); setBuild((x.builds.find((b) => b.recommended) ?? x.builds[0])?.id ?? ""); }, (e) => setError(errorText(e)));
  }, [open]);
  const install = async () => {
    if (!plan) return;
    setBusy(true);
    setError(null);
    try {
      await api.installLlama(plan.version, build);
      toast("llama.cpp is installed", "good");
      onClose();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
      useStore.setState({ installProgress: null });
      void refreshEngines();
    }
  };
  return (
    <Modal open={open} onClose={() => !busy && onClose()} title="Install llama.cpp" footer={busy ? <Button onClick={() => attempt(api.cancelInstall())}>Cancel install</Button> : <><Button onClick={onClose}>Cancel</Button><Button variant="primary" disabled={!plan || !build} onClick={install}>Download and install</Button></>}>
      <div className="space-y-4 px-7 py-2">
        <p className="text-muted">llama.cpp is a free, open-source program that runs GGUF models. Fluffin downloads the official build from GitHub, checks it, and unpacks it into its own folder. No administrator rights are needed.</p>
        {error && <Notice tone="bad">{error}</Notice>}
        {!plan && !error && <Skeleton className="h-36" />}
        {plan && !busy && (
          <>
            <div role="radiogroup" aria-label="Build" className="-mx-3">
              {plan.builds.map((b) => (
                <button key={b.id} type="button" role="radio" aria-checked={b.id === build} onClick={() => setBuild(b.id)} className={cx("flex w-full gap-3 rounded-lg px-3 py-2.5 text-left transition-colors", b.id === build ? "bg-raised" : "hover:bg-raised/60")}>
                  <span className={cx("mt-1 size-3.5 shrink-0 rounded-full border", b.id === build ? "border-4 border-text" : "border-faint")} />
                  <span className="flex-1"><span className="font-medium">{b.label}</span>{b.recommended && <span className="ml-2 text-sm text-faint">Suggested</span>}<span className="block text-sm text-muted">{b.why}</span></span>
                  <span className="tnum text-sm text-muted">{bytes(b.size)}</span>
                </button>
              ))}
            </div>
            <p className="selectable text-sm text-faint">Version {plan.version}, saved in {plan.folder}. <button type="button" className="underline underline-offset-2 hover:text-text" onClick={() => attempt(api.openLink(plan.page))}>View the release</button></p>
          </>
        )}
        {busy && <div><Progress active value={p?.total ? (p.done / p.total) * 100 : 0} label="Install" /><p className="tnum mt-2 text-sm text-muted">{p ? `${p.step} ${p.total ? `${bytes(p.done)} of ${bytes(p.total)}` : ""}` : "Starting"}</p></div>}
      </div>
    </Modal>
  );
}

function OllamaGuide({ open, onClose }: { open: boolean; onClose: () => void }) {
  return (
    <Modal open={open} onClose={onClose} title="Set up Ollama" footer={<><Button onClick={() => { void refreshEngines(); onClose(); }}>I installed it</Button><Button variant="primary" onClick={() => attempt(api.openLink("https://ollama.com/download"))}><ExternalLink size={14} />Open the official download page</Button></>}>
      <div className="space-y-3 px-7 py-2 text-muted">
        <p>Ollama is a separate, free program that runs models on this computer. Fluffin never installs it for you.</p>
        <ol className="list-decimal space-y-1.5 pl-5"><li>Open the official page and download the installer for your system.</li><li>Run it. Ollama starts by itself afterwards.</li><li>Return here. Fluffin finds it within a few seconds.</li></ol>
      </div>
    </Modal>
  );
}

export function Engines() {
  const runtimes = useStore((s) => s.runtimes);
  const [dialog, setDialog] = useState<"llama" | "ollama" | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const setup = useSetup();
  const act = async (id: string, p: Promise<void>, ok: string) => { setBusy(id); await attempt(p, ok); setBusy(null); void refreshEngines(); };
  return (
    <Panel title="Programs that run models" action={<Button variant="ghost" onClick={() => void refreshEngines()}>Check again</Button>}>
      {setup.state === "running" && <div className="rise border-b border-line py-4"><div className="mb-3 flex items-center justify-between gap-4"><p className="tnum"><span className="font-medium">Installing llama.cpp</span> <span className="text-muted">{setup.text}</span></p><Button variant="ghost" onClick={() => attempt(api.cancelInstall())}>Cancel install</Button></div><Progress active value={setup.pct} label="Setup" /></div>}
      {setup.state === "error" && <div className="mt-4"><Notice tone="bad" action={<Button onClick={() => void setupEngine()}>Try again</Button>}>The engine could not be installed: {setup.error}</Notice></div>}
      {!runtimes ? <Skeleton className="mt-4 h-24" /> : (
        <ul className="divide-y divide-line">
          {runtimes.map((r) => (
            <li key={r.id} className="flex items-center gap-4 py-3.5">
              <span className={cx("size-2 shrink-0 rounded-full", !r.outdated && (r.running || (r.id === "llamacpp" && r.installed)) ? "bg-great" : r.installed ? "bg-limited" : "bg-faint")} />
              <div className="min-w-0 flex-1">
                <p className="font-medium">{r.name} <span className="font-normal text-faint">{r.version}</span></p>
                <p className="selectable truncate text-sm text-muted" title={r.path ?? r.detail}>{r.detail}</p>
              </div>
              {r.id === "ollama" && !r.installed && !r.running && <Button onClick={() => setDialog("ollama")}>Set up</Button>}
              {r.id === "ollama" && r.canStart && <Button busy={busy === r.id} onClick={() => act(r.id, api.startOllama(), "Ollama is running")}>Start</Button>}
              {r.id === "ollama" && r.running && r.managed && <Button busy={busy === r.id} onClick={() => act(r.id, api.stopOllama(), "Ollama stopped")}>Stop</Button>}
              {r.id === "llamacpp" && setup.state !== "running" && <Button variant={r.installed ? "ghost" : "secondary"} onClick={() => setDialog("llama")}>{r.outdated ? "Update" : r.installed ? "Update or change build" : "Install"}</Button>}
              {r.optional && !r.running && <Button variant="ghost" onClick={() => go("settings", { settingsTab: "performance" })}>Address</Button>}
            </li>
          ))}
        </ul>
      )}
      <LlamaInstall open={dialog === "llama"} onClose={() => setDialog(null)} />
      <OllamaGuide open={dialog === "ollama"} onClose={() => setDialog(null)} />
    </Panel>
  );
}

function ModelRow({ m, onRemove }: { m: LocalModel; onRemove: () => void }) {
  const simple = useSimple();
  const loaded = useStore((s) => s.local?.loaded.find((l) => l.reference === m.reference));
  const state = useStore((s) => s.modelStates[m.reference]);
  const isDefault = useStore((s) => s.settings.defaultModel === m.reference);
  const [busy, setBusy] = useState(false);
  const moving = state?.state === "loading" || state?.state === "unloading";
  const run = async (p: Promise<unknown>, ok?: string) => { setBusy(true); await attempt(p, ok); setBusy(false); void refreshLocal(); };
  const update = async () => { setBusy(true); const r = await attempt(api.checkModelUpdate(m.reference)); setBusy(false); if (r != null) toast(r ? `A newer build of ${m.name} is available. Open its page to download it.` : `${m.name} is up to date`, r ? "info" : "good"); };
  const canUnload = m.runtime === "ollama" || m.runtime === "llamacpp";
  return (
    <li className="flex items-center gap-4 py-4">
      <Glyph seed={m.architecture ?? m.name} size={40} />
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2"><button type="button" disabled={!m.key} onClick={() => openModel(m.key)} className="truncate font-medium text-lg tracking-tight enabled:hover:underline underline-offset-4" title={m.path ?? m.id}>{plain(m.name)}</button>{isDefault && <Tag>Default</Tag>}{m.vision && <Tag>Sees images</Tag>}{!m.chat && <Tag>Not a chat model</Tag>}</p>
        <p className="tnum truncate text-sm text-muted">{[bytes(m.size), !simple && m.quant, !simple && m.params && `${m.params} parameters`, !simple && m.contextLength && `${tokens(m.contextLength)} context`, m.license ?? "unknown licence", m.modifiedAt && `added ${ago(m.modifiedAt)}`].filter(Boolean).join(", ")}</p>
        {loaded && <p className="tnum flex items-center gap-1.5 text-sm text-great"><span className="size-2 rounded-full bg-great" />In memory{loaded.memory ? `, ${bytes(loaded.memory)}` : ""}{loaded.vram ? `, ${bytes(loaded.vram)} on the GPU` : ""}{loaded.detail ? `, ${loaded.detail}` : ""}</p>}
        {m.missing && <p className="text-sm text-bad">The file is no longer at {m.path}. Remove this entry or put the file back.</p>}
        {state?.state === "error" && <p className="selectable text-sm text-bad">{state.detail}</p>}
      </div>
      {m.chat && !m.missing && <>
        <Button onClick={() => startChat(m.reference)}><MessageSquare size={14} />Chat</Button>
        {loaded ? canUnload && <Button variant="ghost" busy={busy || moving} onClick={() => run(api.unload(m.reference))}>Unload</Button> : <Button variant="ghost" busy={busy || moving} onClick={() => run(api.load(m.reference))}>Load</Button>}
        {!isDefault && <Button variant="ghost" onClick={() => updateSettings({ defaultModel: m.reference })}>Make default</Button>}
      </>}
      {m.key && !m.missing && <Button variant="ghost" busy={busy} onClick={update}>Check for update</Button>}
      {m.removable && <IconButton label={`Remove ${m.name}`} onClick={onRemove}><Trash2 size={15} /></IconButton>}
    </li>
  );
}

export function Models() {
  const local = useStore((s) => s.local);
  const dir = useStore((s) => s.settings.modelsDir);
  const [gone, setGone] = useState<LocalModel | null>(null);
  const [busy, setBusy] = useState(false);
  const groups = Object.entries(Object.groupBy(local?.models ?? [], (m) => m.runtime)) as [string, LocalModel[]][];
  const importFile = async () => { const n = await attempt(api.importModel()); if (n) { toast(`Added ${n}`, "good"); void refreshLocal(); } };
  const remove = async () => {
    if (!gone) return;
    setBusy(true);
    const freed = await attempt(api.remove(gone.reference));
    setBusy(false);
    if (freed != null) { toast(freed ? `Removed ${gone.name} and freed ${bytes(freed)}` : `Removed ${gone.name} from the list`, "good"); setGone(null); void refreshLocal(); }
  };
  const keeps = gone && gone.runtime === "llamacpp" && !gone.managed;
  return (
    <div className="h-full overflow-y-auto px-10 pt-8 pb-24">
      <div className="space-y-12">
        <Title sub={<span className="selectable" title={dir}>Saved in {dir}</span>} action={<><Button variant="ghost" onClick={() => attempt(api.openFolder("models"))}><FolderOpen size={14} />Open folder</Button><Button onClick={importFile}><Import size={14} />Import a GGUF file</Button></>}>Installed</Title>
        {local?.errors.map((e) => <Notice key={e} tone="warn">{e}</Notice>)}
        {!local ? <Skeleton className="h-40" /> : groups.length === 0 ? <Panel><Empty title="No models on this computer" action={<Button variant="primary" onClick={() => go("explore")}>See the models</Button>}>Download one, or import a GGUF file you already have. Imported files stay where they are.</Empty></Panel>
          : groups.map(([rt, ms]) => <Panel key={rt} title={<>{engineName(rt)} <span className="tnum font-normal text-faint">{ms.length} {ms.length === 1 ? "model" : "models"}, {bytes(ms.reduce((a, m) => a + (m.size ?? 0), 0))}</span></>}><ul className="divide-y divide-line">{ms.map((m) => <ModelRow key={m.reference} m={m} onRemove={() => setGone(m)} />)}</ul></Panel>)}
        <Engines />
      </div>
      <Confirm open={!!gone} title={keeps ? "Remove from Fluffin?" : "Delete this model?"} action={keeps ? "Remove from list" : "Delete model"} danger busy={busy} onConfirm={remove} onClose={() => setGone(null)}>
        {gone && (keeps ? <>{gone.name} leaves the list. The file stays at <span className="selectable break-all text-text">{gone.path}</span>.</> : <>{gone.name} is deleted from this computer, freeing about {bytes(gone.size)}. Your conversations are kept. You can download it again later.</>)}
      </Confirm>
    </div>
  );
}
