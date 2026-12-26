// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { bytes } from "../lib/format";
import { api } from "../lib/api";
import { attempt, installUpdate, useStore } from "../lib/store";
import { Markdown } from "./Markdown";
import { Bar, Button, Modal, Notice } from "./ui";

export function UpdateButton() {
  const u = useStore((s) => s.update), busy = useStore((s) => s.updating);
  if (!u?.newer) return null;
  return <Button variant="ghost" className="rise mr-1 text-text" onClick={() => useStore.setState({ updateOpen: true })}>{busy?.total ? `Updating, ${Math.round((busy.done / busy.total) * 100)}%` : `Version ${u.latest} is ready`}</Button>;
}

export function UpdateDialog() {
  const open = useStore((s) => s.updateOpen), u = useStore((s) => s.update), busy = useStore((s) => s.updating), offline = useStore((s) => s.settings.localOnly);
  const close = () => useStore.setState({ updateOpen: false });
  if (!u?.newer) return null;
  return (
    <Modal open={open} title={`Fluffin ${u.latest}`} width="max-w-lg" onClose={close} footer={busy ? <Button onClick={() => void attempt(api.cancelUpdate())}>Cancel</Button> : <>
      {u.url && <Button variant="ghost" onClick={() => attempt(api.openLink(u.url!))}>See it on GitHub</Button>}
      <Button onClick={close}>Later</Button>
      <Button variant="primary" disabled={offline} onClick={() => void installUpdate()}>Update{u.size ? `, ${bytes(u.size)}` : ""}</Button>
    </>}>
      <div className="space-y-4 px-7 py-2">
        {u.notes.trim() && <div className="max-h-72 overflow-y-auto"><Markdown text={u.notes} /></div>}
        {busy ? <><Bar label="Update download" value={busy.total ? (busy.done / busy.total) * 100 : 0} /><p className="tnum text-sm text-muted">{busy.total && busy.done >= busy.total ? "Checking the file, then Fluffin closes and opens again" : `${bytes(busy.done)} of ${bytes(busy.total)}`}</p></>
          : <p className="text-muted">You have version {u.current}. Fluffin downloads the new one from its GitHub page, checks it, closes, and opens again. Your chats, models and settings stay.</p>}
        {offline && <Notice tone="warn">Local-only mode is on. Turn it off under Settings, Privacy to update.</Notice>}
      </div>
    </Modal>
  );
}
