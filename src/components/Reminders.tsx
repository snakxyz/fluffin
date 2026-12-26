// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { Bell, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorText } from "../lib/api";
import { chime } from "../lib/chime";
import { promise, readWish, when } from "../lib/remind";
import { speakText } from "../lib/speaker";
import { toast, updateSettings, useStore } from "../lib/store";
import type { Reminder } from "../lib/types";
import { Companion } from "./Companion";
import { Button, IconButton, Modal, Notice, Toggle } from "./ui";

const EVERY = { never: "", daily: "every day", weekly: "every week", monthly: "every month" } as const;

export async function remember(said: string): Promise<Reminder | null> {
  const w = readWish(said);
  if (!w) return null;
  const r = await api.addReminder(w.text, w.at.toISOString(), w.repeat);
  toast(`${promise(r.at, r.repeat, w.lang)}: ${r.text}`, "good");
  if (!useStore.getState().settings.stay) toast("Reminders ring while Fluffin is open. To close the window and still hear them, turn on \"Stay by the clock\" in Reminders.");
  return r;
}

export function RemindersButton() {
  const n = useStore((s) => s.reminders.length);
  return <IconButton label={n ? `Reminders, ${n}` : "Reminders"} onClick={() => useStore.setState({ remindersOpen: true })}><Bell size={16} /></IconButton>;
}

export function RemindersDialog() {
  const open = useStore((s) => s.remindersOpen), list = useStore((s) => s.reminders), stay = useStore((s) => s.settings.stay), say = useStore((s) => s.settings.sayReminders), voice = useStore((s) => !!s.voice?.installed);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const close = () => useStore.setState({ remindersOpen: false });
  const wish = readWish(text, new Date(), true);
  const add = async () => {
    if (!wish) return setError("Say when, for example \"at 6 call mom\" or \"in 20 minutes check the oven\".");
    try { await api.addReminder(wish.text, wish.at.toISOString(), wish.repeat); setText(""); setError(null); } catch (e) { setError(errorText(e)); }
  };
  return (
    <Modal open={open} title="Reminders" onClose={close}>
      <div className="px-7 pt-1 pb-7">
      <form onSubmit={(e) => { e.preventDefault(); void add(); }} className="flex gap-2">
        <input autoFocus aria-label="Remind me" className="field min-w-0 flex-1" placeholder="At 6 to call mom" value={text} onChange={(e) => { setText(e.target.value); setError(null); }} />
        <Button type="submit" variant="primary">Add</Button>
      </form>
      <p className="mt-2 min-h-5 text-sm text-muted" aria-live="polite">{error ?? (text.trim() && wish ? `${wish.text}, ${when(wish.at)}${wish.repeat === "never" ? "" : `, ${EVERY[wish.repeat]}`}` : "You can also write \"remind me at 6 to call mom\" in any chat. English, Greek, Spanish, French, German, Italian and Portuguese work.")}</p>
      {list.length > 0 && <ul className="mt-4 max-h-72 divide-y divide-line overflow-y-auto">
        {list.map((r) => <li key={r.id} className="flex items-center gap-3 py-2.5"><div className="min-w-0 flex-1"><p className="truncate">{r.text}</p><p className="tnum text-sm text-muted">{r.ringing ? "Now" : when(r.at)}{r.repeat === "never" ? "" : `, ${EVERY[r.repeat]}`}</p></div><IconButton label={`Remove ${r.text}`} onClick={() => void api.removeReminder(r.id).catch((e) => setError(errorText(e)))}><X size={15} /></IconButton></li>)}
      </ul>}
      <div className="mt-5 space-y-4 border-t border-line pt-4">
        <label className="flex items-center gap-4"><span className="flex-1"><span className="block text-sm font-medium">Stay by the clock</span><span className="text-sm text-muted">Reminders ring only while Fluffin runs. With this on, closing the window keeps it running.</span></span><Toggle label="Stay by the clock" checked={stay} onChange={(stay) => void updateSettings({ stay })} /></label>
        {voice && <label className="flex items-center gap-4"><span className="flex-1 text-sm font-medium">Pombo says them aloud</span><Toggle label="Pombo says them aloud" checked={say} onChange={(sayReminders) => void updateSettings({ sayReminders })} /></label>}
      </div>
      </div>
    </Modal>
  );
}

export function Ringing() {
  const due = useStore((s) => s.reminders).filter((r) => r.ringing);
  const calling = useStore((s) => s.calling);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const off = listen<Reminder[]>("reminders:ring", ({ payload }) => {
      const s = useStore.getState();
      chime(s.settings.voiceVolume);
      if (s.settings.sayReminders && s.voice?.installed && !s.calling && payload[0]) setTimeout(() => speakText("reminder", `Hey! ${payload.map((r) => r.text).join(". ")}.`), 1100);
    });
    return () => void off.then((f) => f());
  }, []);
  if (!due.length || calling) return null;
  const act = (p: Promise<unknown>) => p.then(() => setError(null), (e) => setError(errorText(e)));
  return (
    <aside role="alertdialog" aria-label="Reminder" className="rise fixed right-6 bottom-6 z-50 w-96 rounded-2xl border border-line bg-panel p-5 shadow-2xl">
      <div className="flex items-center gap-4">
        <Companion size={92} reply="Hey, it is time!" className="-my-2 -mr-4 -ml-3" />
        <div className="min-w-0"><p className="text-sm text-muted">Pombo reminds you</p>{due.length > 1 && <p className="text-sm text-faint">{due.length} reminders</p>}</div>
      </div>
      <ul className="mt-2 max-h-72 space-y-4 overflow-y-auto">
        {due.map((r) => (
          <li key={r.id}>
            <p className="text-lg leading-snug font-semibold tracking-tight break-words">{r.text}</p>
            <p className="tnum text-sm text-muted">{when(r.at)}</p>
            <div className="mt-3 flex gap-2"><Button variant="primary" onClick={() => void act(api.finishReminder(r.id))}>Done</Button><Button onClick={() => void act(api.delayReminder(r.id, 10))}>In 10 minutes</Button><Button variant="ghost" onClick={() => void act(api.delayReminder(r.id, 60))}>In an hour</Button></div>
          </li>
        ))}
      </ul>
      {error && <div className="mt-3"><Notice tone="bad">{error}</Notice></div>}
    </aside>
  );
}
