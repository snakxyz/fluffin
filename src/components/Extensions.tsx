// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { Blocks, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../lib/api";
import { bytes, tokens } from "../lib/format";
import { attempt, go, refreshExtensions, toast, useStore } from "../lib/store";
import type { CustomExtension, Extension } from "../lib/types";
import { SkillsPanel } from "./Skills";
import { Bar, Button, Confirm, IconButton, Modal, Notice, Panel, Toggle } from "./ui";

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

async function add(id: string, name: string, work: () => Promise<void>) {
  useStore.setState({ extensionJob: { id, step: "Starting", done: 0, total: 0 } });
  try {
    await work();
    toast(`${name} added`, "good");
    return true;
  } catch (e) {
    if ((e as { kind?: string }).kind !== "cancelled") toast(errorText(e), "bad");
    return false;
  } finally {
    useStore.setState({ extensionJob: null });
    void refreshExtensions();
  }
}

function Job() {
  const j = useStore((s) => s.extensionJob);
  return j && <div className="flex items-center gap-3"><div className="w-44"><p className="mb-1 truncate text-xs text-muted">{j.step}{j.total > 0 && `, ${bytes(j.done)} of ${bytes(j.total)}`}</p><Bar label={j.step} value={j.total ? (j.done / j.total) * 100 : 100} /></div><Button onClick={() => attempt(api.cancelAddExtension())}>Cancel</Button></div>;
}

function Item({ e, onAdd, onRemove }: { e: Extension; onAdd: () => void; onRemove: () => void }) {
  const job = useStore((s) => s.extensionJob);
  const local = useStore((s) => s.settings.localOnly);
  const folder = async () => { const f = await attempt(api.pickFolder()); if (f) await attempt(api.setExtensionFolder(e.id, f), "Folder changed"); };
  return (
    <div className="flex min-h-14 items-start justify-between gap-8 py-4">
      <div className="min-w-0">
        <p className="font-medium">{e.name}{e.maker && <span className="font-normal text-muted">, by {e.maker}</span>}</p>
        {e.about && <p className="max-w-xl text-sm text-muted">{e.about}</p>}
        {e.command && <p className="selectable max-w-xl font-mono text-xs break-all text-muted">{e.command}</p>}
        {e.folder && <p className="selectable max-w-xl text-sm break-all text-muted">Folder: {e.folder}</p>}
        {e.added && <p className="tnum text-sm text-faint">{count(e.tools.length, "tool")}. While on, they take {tokens(e.tokens)} tokens of each conversation.</p>}
        {e.added && e.online && local && <p className="text-sm text-limited">Off while local-only mode is on.</p>}
        {e.error && <p className="selectable max-w-xl text-sm break-words text-bad">{e.error}</p>}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        {job?.id === e.id ? <Job /> : !e.added ? <Button disabled={!!job} onClick={onAdd}>Add</Button> : <>
          {e.needsFolder && <Button onClick={folder}>Change folder</Button>}
          <IconButton label={`Remove ${e.name}`} onClick={onRemove}><Trash2 size={15} /></IconButton>
          <Toggle label={e.name} checked={e.enabled} onChange={(on) => attempt(api.enableExtension(e.id, on))} /></>}
      </div>
    </div>
  );
}

function OwnDialog({ open, start, onClose }: { open: boolean; start: string; onClose: () => void }) {
  const [text, setText] = useState("");
  const [found, setFound] = useState<CustomExtension[] | null>(null);
  const [bad, setBad] = useState<string | null>(null);
  useEffect(() => { if (open) { setText(start); setFound(null); setBad(null); } }, [open]);
  const check = () => api.readCustomExtension(text).then((f) => { setFound(f); setBad(null); }, (e) => setBad(errorText(e)));
  const run = () => { onClose(); void add("custom", found!.map((f) => f.name).join(", "), () => api.addCustomExtension(text, found!.map((f) => f.command))); };
  const size = Math.max(0, ...(found ?? []).map((f) => f.download));
  return (
    <Modal open={open} onClose={onClose} title={found ? "Run this program?" : "Add your own extension"} width="max-w-xl" footer={found ? <><Button onClick={() => setFound(null)} data-autofocus>Back</Button><Button variant="primary" onClick={run}>Run and add</Button></> : <><Button onClick={onClose}>Cancel</Button><Button variant="primary" disabled={!text.trim()} onClick={check}>Continue</Button></>}>
      <div className="space-y-4 px-7 py-2">
        {!found ? <>
          <p className="text-muted">Extensions made for Claude or other apps that use MCP work here too, when they run on this computer. Paste the configuration from the extension's page. Put your own key in place of any text such as YOUR-KEY.</p>
          <textarea data-autofocus aria-label="Configuration" spellCheck={false} className="field h-44 w-full resize-y font-mono text-xs" placeholder={'{ "mcpServers": { "name": { "command": "npx", "args": ["…"] } } }'} value={text} onChange={(e) => setText(e.target.value)} />
          {bad && <Notice tone="bad">{bad}</Notice>}
        </> : <>
          {found.map((f) => <div key={f.name}><p className="font-medium">{f.name}</p><p className="selectable mt-1 rounded-lg bg-(--code) px-4 py-3 font-mono text-xs break-all">{f.command}</p>{f.secrets.length > 0 && <p className="mt-1 text-sm text-muted">Gets these values: {f.secrets.join(", ")}. They are stored encrypted for your Windows account.</p>}</div>)}
          <Notice tone="warn">Fluffin has not checked this program. It runs with your rights, so it could read, change or send any of your files, even without the model asking. Only continue if you trust who made it.</Notice>
          {size > 0 && <p className="text-sm text-muted">It needs Node.js, which is downloaded from nodejs.org first ({bytes(size)}).</p>}
        </>}
      </div>
    </Modal>
  );
}

export function ExtensionsTab() {
  const list = useStore((s) => s.extensions);
  const job = useStore((s) => s.extensionJob);
  const [want, setWant] = useState<{ e: Extension; folder: string | null } | null>(null);
  const [gone, setGone] = useState<Extension | null>(null);
  const [own, setOwn] = useState(false);
  const [config, setConfig] = useState("");
  useEffect(() => void refreshExtensions(), []);
  const ask = async (e: Extension) => { const folder = e.needsFolder ? ((await attempt(api.pickFolder())) ?? null) : null; if (!e.needsFolder || folder) setWant({ e, folder }); };
  const e = want?.e;
  const mine = list?.filter((x) => !x.maker) ?? [];
  return (
    <>
      <p className="max-w-xl text-lg text-muted">Extensions let a model do things, such as reading a file or opening a web page. You are asked first, and see exactly what it wants to do.</p>
      <Panel title="Ready to add"><div className="divide-y divide-line">{list?.filter((x) => x.maker).map((x) => <Item key={x.id} e={x} onAdd={() => ask(x)} onRemove={() => setGone(x)} />)}</div></Panel>
      <SkillsPanel onProgram={(c) => { setConfig(c); setOwn(true); }} />
      <Panel title="Your own" action={job?.id === "custom" ? <Job /> : <Button disabled={!!job} onClick={() => { setConfig(""); setOwn(true); }}>Add your own</Button>}>
        <div className="divide-y divide-line">{mine.map((x) => <Item key={x.id} e={x} onAdd={() => {}} onRemove={() => setGone(x)} />)}{!mine.length && <p className="py-4 text-muted">Many extensions made for Claude work here.</p>}</div>
      </Panel>
      <Confirm open={!!want} title={`Add ${e?.name ?? ""}?`} action={`Add ${e?.name ?? ""}`} onClose={() => setWant(null)} onConfirm={() => { const w = want!; setWant(null); void add(w.e.id, w.e.name, () => api.addExtension(w.e.id, w.folder)); }}>
        {e && <div className="space-y-3">
          <p>{e.about} It is a program by {e.maker} and runs with your rights.</p>
          {want?.folder && <p className="selectable break-all">Folder: <span className="text-text">{want.folder}</span></p>}
          {e.online && <p>It uses the internet: what the model enters there leaves this computer. Web pages can also contain text that tries to trick a model, so read what it asks before you allow it.</p>}
          <p>Downloads about {bytes(e.download)}{e.download > 40e6 && ", Node.js included"}, from fixed versions with known checksums. Licence: {e.license}. <button type="button" className="text-text underline underline-offset-2" onClick={() => attempt(api.openLink(e.url!))}>Source</button></p>
        </div>}
      </Confirm>
      <Confirm open={!!gone} title={`Remove ${gone?.name ?? ""}?`} action="Remove extension" danger onClose={() => setGone(null)} onConfirm={async () => { const g = gone!; setGone(null); await attempt(api.removeExtension(g.id), `${g.name} removed`); }}>{gone?.id === "memory" ? "Its program is deleted. The file with what it remembers stays, and is used again if you add it later." : gone?.needsFolder ? "Its program is deleted. Your folder and files are not touched." : "It can be added again later."}</Confirm>
      <OwnDialog open={own} start={config} onClose={() => setOwn(false)} />
    </>
  );
}

export function ExtensionsButton() {
  const list = useStore((s) => s.extensions);
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const out = (e: PointerEvent) => !ref.current?.contains(e.target as Node) && setOpen(false);
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") { setOpen(false); ref.current?.querySelector("button")?.focus(); } };
    addEventListener("pointerdown", out);
    addEventListener("keydown", key);
    return () => { removeEventListener("pointerdown", out); removeEventListener("keydown", key); };
  }, [open]);
  const added = list?.filter((e) => e.added) ?? [];
  const on = added.filter((e) => e.enabled).length;
  const manage = () => { useStore.setState({ settingsTab: "extensions" }); go("settings"); };
  return (
    <div ref={ref} className="relative">
      <IconButton label={on ? `Extensions, ${on} on` : "Extensions"} aria-expanded={added.length ? open : undefined} onClick={() => (added.length ? setOpen(!open) : manage())} className={on ? "text-text" : undefined}><Blocks size={16} />{on > 0 && <span aria-hidden className="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-accent" />}</IconButton>
      {open && <div role="group" aria-label="Extensions" className="pop lift absolute bottom-11 left-0 z-30 w-72 rounded-xl bg-panel p-2">
        {added.map((e) => <div key={e.id} className="flex items-center justify-between gap-3 px-3 py-2"><span className="truncate">{e.name}</span><Toggle label={e.name} checked={e.enabled} onChange={(v) => attempt(api.enableExtension(e.id, v))} /></div>)}
        <button type="button" onClick={manage} className="mt-1 w-full rounded-lg px-3 py-2 text-left text-sm text-muted hover:bg-raised hover:text-text">Manage extensions</button>
      </div>}
    </div>
  );
}
