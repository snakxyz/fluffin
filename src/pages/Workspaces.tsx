// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { FolderOpen, MessageSquare, Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Companion } from "../components/Companion";
import { Glide } from "../components/Glide";
import { Select } from "../components/Select";
import { Button, Confirm, Modal, Notice, cx } from "../components/ui";
import { api, errorText } from "../lib/api";
import { ago, plain } from "../lib/format";
import { attempt, go, refreshWorkspaces, startChat, usableModels, useStore } from "../lib/store";
import type { Conversation, Workspace } from "../lib/types";

const count = (n: number) => (n === 1 ? "1 chat" : `${n} chats`);
const last = (folder: string) => folder.split(/[\\/]/).filter(Boolean).at(-1) ?? "";

function Create({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const [bad, setBad] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { if (open) { setName(""); setFolder(""); setBad(null); } }, [open]);
  const pick = async () => { const f = await attempt(api.pickFolder()); if (f) { setFolder(f); setBad(null); if (!name.trim()) setName(last(f)); } };
  const save = async () => {
    setBusy(true);
    try {
      const w = await api.saveWorkspace({ id: "", name, folder, instructions: "", model: null });
      await refreshWorkspaces();
      useStore.setState({ workspaceId: w.id });
      onClose();
    } catch (e) { setBad(errorText(e)); }
    setBusy(false);
  };
  return (
    <Modal open={open} onClose={onClose} title="New workspace" footer={<><Button onClick={onClose}>Cancel</Button><Button variant="primary" busy={busy} disabled={!name.trim() || !folder} onClick={save}>Create workspace</Button></>}>
      <div className="space-y-5 px-7 py-2">
        <div><p className="text-sm">Folder</p><div className="mt-1 flex items-center gap-3"><Button data-autofocus onClick={pick}>{folder ? "Change folder" : "Choose a folder"}</Button><span className="selectable min-w-0 flex-1 text-sm break-all text-muted">{folder || "The model can only see this folder."}</span></div></div>
        <label className="block"><span className="text-sm">Name</span><input className="field mt-1 w-full" maxLength={60} placeholder="My game" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && name.trim() && folder) void save(); }} /></label>
        {bad && <Notice tone="bad">{bad}</Notice>}
      </div>
    </Modal>
  );
}

function Open({ w }: { w: Workspace }) {
  const local = useStore((s) => s.local);
  const models = usableModels(local);
  const [chats, setChats] = useState<Conversation[] | null>(null);
  const [name, setName] = useState(w.name);
  const [text, setText] = useState(w.instructions);
  const [gone, setGone] = useState(false);
  useEffect(() => { let on = true; api.conversations("").then((c) => on && setChats(c.filter((x) => x.workspace === w.id)), () => {}); return () => { on = false; }; }, [w.id]);
  const save = async (p: Partial<Workspace>) => { await attempt(api.saveWorkspace({ ...w, name: name.trim() || w.name, instructions: text, ...p })); await refreshWorkspaces(); };
  const move = async () => { const f = await attempt(api.pickFolder()); if (f) await save({ folder: f }); };
  const remove = async () => { setGone(false); if (await attempt(api.removeWorkspace(w.id).then(() => true), `${w.name} removed`)) { useStore.setState((s) => ({ workspaceId: null, chatSpace: s.chatSpace === w.id ? null : s.chatSpace })); await refreshWorkspaces(); } };
  const known = !w.model || models.some((m) => m.reference === w.model);
  return (
    <div className="appear mx-auto max-w-4xl px-8 pt-3 pb-16">
      <input aria-label="Workspace name" maxLength={60} className="display -ml-3 w-full rounded-lg bg-transparent px-3 pt-1 pb-2 text-4xl leading-tight! outline-offset-0 hover:bg-raised/50 focus:bg-raised/50" value={name} onChange={(e) => setName(e.target.value)} onBlur={() => { if (!name.trim()) setName(w.name); else if (name.trim() !== w.name) void save({}); }} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
      <p className="selectable mt-1 break-all text-muted">{w.folder}</p>
      {w.missing && <div className="mt-5"><Notice tone="warn" action={<Button onClick={move}>Choose the folder</Button>}>This folder is not there any more. Put it back, or choose where it is now.</Notice></div>}
      <div className="mt-6 flex flex-wrap gap-2">
        <Button variant="primary" disabled={w.missing || !models.length} onClick={() => startChat(known ? w.model : null, w.id)}><MessageSquare size={15} />New chat</Button>
        <Button disabled={w.missing} onClick={() => attempt(api.openWorkspace(w.id))}><FolderOpen size={15} />Open folder</Button>
        {!models.length && local && <Button onClick={() => useStore.setState({ finder: "coding" })}>Find a model</Button>}
      </div>
      <div className="mt-12 grid gap-x-14 gap-y-10 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
        <section aria-label="Chats"><h2 className="text-lg font-semibold">Chats</h2>
          <ul className="relative mt-2 -ml-3"><Glide />{chats?.map((c) => <li key={c.id} data-glide className="relative rounded-lg"><button type="button" onClick={() => go("chat", { conversationId: c.id, chatSpace: w.id })} className="block w-full px-3 py-2 text-left"><span className="block truncate">{c.title}</span><span className="block text-xs text-faint">{ago(c.updatedAt)}</span></button></li>)}</ul>
          {chats && !chats.length && <p className="mt-2 text-muted">Ask about the files in this folder, or ask for a change. You see each change before it is saved.</p>}
        </section>
        <section aria-label="Settings" className="space-y-6">
          <label className="block"><span className="text-lg font-semibold">Instructions</span><textarea className="field mt-2 h-36 w-full resize-y" placeholder="What this is, and how you want things done" value={text} onChange={(e) => setText(e.target.value)} onBlur={() => text !== w.instructions && void save({})} /><span className="mt-1 block text-sm text-faint">Every chat in this workspace follows them.</span></label>
          <div><p className="text-sm">Model for new chats</p><Select label="Model for new chats" className="mt-1 w-full" value={w.model ?? ""} options={[{ value: "", label: "Your usual model" }, ...(known ? [] : [{ value: w.model!, label: "Not available any more" }]), ...models.map((m) => ({ value: m.reference, label: plain(m.name) }))]} onChange={(m) => void save({ model: m || null })} /><p className="mt-1 text-sm text-faint">Bigger models are better at changing files.</p></div>
          <div className="flex flex-wrap gap-2">{!w.missing && <Button onClick={move}>Change folder</Button>}<Button variant="ghost" onClick={() => setGone(true)}><Trash2 size={15} />Remove workspace</Button></div>
        </section>
      </div>
      <Confirm open={gone} title={`Remove ${w.name}?`} action="Remove workspace" danger onConfirm={remove} onClose={() => setGone(false)}>The folder and its files are not touched. {w.chats > 0 ? "Its chats stay under Chat, but can no longer use the files." : ""}</Confirm>
    </div>
  );
}

export function Workspaces() {
  const list = useStore((s) => s.workspaces);
  const id = useStore((s) => s.workspaceId);
  const companion = useStore((s) => s.settings.companion);
  const [fresh, setFresh] = useState(false);
  useEffect(() => void refreshWorkspaces(), []);
  const w = list?.find((x) => x.id === id) ?? list?.[0];
  return (
    <div className="flex h-full">
      {!!list?.length && (
        <aside aria-label="Workspaces" className="flex w-64 shrink-0 flex-col px-4 pt-2">
          <Button className="mb-3 justify-start" onClick={() => setFresh(true)}><Plus size={16} />New workspace</Button>
          <ul className="relative min-h-0 flex-1 overflow-y-auto pb-4"><Glide />
            {list.map((x) => <li key={x.id} data-glide className={cx("relative rounded-lg transition-colors", x.id === w?.id && "bg-raised")}><button type="button" aria-current={x.id === w?.id || undefined} onClick={() => useStore.setState({ workspaceId: x.id })} className="block w-full px-3 py-2 text-left"><span className="block truncate">{x.name}</span><span className="block truncate text-xs text-faint">{x.missing ? "Folder is missing" : count(x.chats)}</span></button></li>)}
          </ul>
        </aside>
      )}
      <div className="min-w-0 flex-1 overflow-y-auto">
        {w ? <Open key={w.id} w={w} /> : list && (
          <div className="appear mx-auto flex h-full max-w-3xl flex-col justify-center px-6 pb-20">
            {companion && <Companion size={200} className="pop mb-4 -ml-8" />}
            <h1 className="display text-4xl text-balance">Work on a folder together</h1>
            <p className="mt-4 max-w-lg text-lg text-muted">Choose a folder, such as a project or your notes. The model can read its files and suggest changes. You see each change before it is saved, and nothing outside the folder can be reached.</p>
            <div className="mt-6"><Button variant="primary" onClick={() => setFresh(true)}><Plus size={16} />New workspace</Button></div>
          </div>
        )}
      </div>
      <Create open={fresh} onClose={() => setFresh(false)} />
    </div>
  );
}
