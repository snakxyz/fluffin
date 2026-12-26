import { listen } from "@tauri-apps/api/event";
import { ArrowUp, ChevronRight, Download, FileText, FolderOpen, Globe, MousePointer2, Paperclip, Pencil, Phone, Plus, RefreshCw, Search, SlidersHorizontal, Square, Trash2, Volume2, X } from "lucide-react";
import { Fragment, memo, useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { PcConfirm } from "../components/PcConfirm";
import { Pulse } from "../components/brand";
import { ClearChats } from "../components/Cleanup";
import { measure } from "../components/Snack";
import { Companion } from "../components/Companion";
import { ExtensionsButton } from "../components/Extensions";
import { Glide } from "../components/Glide";
import { Voice } from "../components/Voice";
import { CopyButton, LiveMarkdown, Markdown } from "../components/Markdown";
import { remember } from "../components/Reminders";
import { StepRow } from "../components/Steps";
import { Select } from "../components/Select";
import { Button, Confirm, IconButton, Notice, cx } from "../components/ui";
import { api, errorText } from "../lib/api";
import { ago, ms, plain, time, tokens } from "../lib/format";
import { clipNote, readVideo, type Clip } from "../lib/video";
import { beginSpeaking, hear, speakText, stopSpeaking, useSpeech } from "../lib/speaker";
import { attempt, go, modelName, startChat, toast, updateSettings, usableModels, useSimple, useStore } from "../lib/store";
import type { ChatParams, Conversation, Document, DocumentInfo, Message, ModelStateName, Step, Thinking } from "../lib/types";
import { engineName } from "./Models";

export const THINK: Record<Thinking, string> = { quick: "Hardly any, fastest", short: "Some", full: "As much as it wants" };

const STATE: Record<ModelStateName, [string, string]> = { loading: ["Loading", "bg-accent"], ready: ["Ready", "bg-great"], generating: ["Generating", "bg-accent"], unloading: ["Unloading", "bg-limited"], offline: ["Offline", "bg-faint"], error: ["Error", "bg-bad"] };

const about = (d: DocumentInfo) => `${size(d)}${d.scanned ? ", text read from a picture" : ""}`;
const size = (d: DocumentInfo) => (d.pages ? `${d.pages.toLocaleString("en")} ${d.pages === 1 ? "page" : "pages"}` : `${d.words.toLocaleString("en")} ${d.words === 1 ? "word" : "words"}`);
const info = (d: Document): DocumentInfo => ({ name: d.name, words: d.words, scanned: d.scanned, pages: d.numbered ? d.pages.length : null });
function Paper({ d, onRemove }: { d: DocumentInfo; onRemove?: () => void }) {
  return (
    <span className="flex max-w-72 items-center gap-2.5 rounded-lg bg-raised py-2 pr-3 pl-2.5 text-sm">
      <FileText size={18} className="shrink-0 text-accent" />
      <span className="min-w-0"><span className="block truncate font-medium" title={d.name}>{d.name}</span><span className="tnum block text-xs text-muted">{about(d)}</span></span>
      {onRemove && <IconButton label={`Remove ${d.name}`} onClick={onRemove}><X size={14} /></IconButton>}
    </span>
  );
}

function Sources({ steps }: { steps: Step[] }) {
  const all = steps.flatMap((s) => s.sources ?? []);
  if (!all.length) return null;
  return (
    <nav aria-label="Sources" className="appear mt-4 flex flex-wrap gap-2">
      {all.map((s, i) => { const host = URL.canParse(s.url) ? new URL(s.url).hostname.replace(/^www\./, "") : s.url; return <button key={i} type="button" title={s.url} onClick={() => void attempt(api.openLink(s.url))} className="max-w-60 rounded-lg bg-raised px-3 py-2 text-left text-sm transition-colors hover:bg-line"><span className="block truncate font-medium">{s.title}</span><span className="block truncate text-xs text-muted">{host}</span></button>; })}
    </nav>
  );
}

function StateDot({ model }: { model: string | null }) {
  const s = useStore((x) => (model ? x.modelStates[model] : undefined));
  const loaded = useStore((x) => x.local?.loaded.some((l) => l.reference === model) ?? false);
  const name: ModelStateName = s && s.state !== "ready" && s.state !== "offline" ? s.state : loaded ? "ready" : "offline";
  const [label, dot] = STATE[name];
  return <span data-tip={s?.detail ?? (name === "offline" ? "Not in memory. It loads with your next message." : undefined)} className="flex items-center gap-1.5 text-sm whitespace-nowrap text-muted">{name === "generating" || name === "loading" ? <Pulse size={12} className="text-accent" /> : <span className={cx("size-2 rounded-full transition-colors", dot)} />}<span className="tnum">{(name === "generating" && s?.detail) || label}</span></span>;
}

function List({ current, rev, onChanged }: { current: string | null; rev: number; onChanged: () => void }) {
  const [q, setQ] = useState("");
  const at = useStore((s) => s.chatSpace), spaces = useStore((s) => s.workspaces);
  const space = spaces?.find((w) => w.id === at);
  const [rows, setRows] = useState<Conversation[]>([]);
  const [edit, setEdit] = useState<{ id: string; title: string } | null>(null);
  const [gone, setGone] = useState<Conversation | null>(null);
  const [all, setAll] = useState(false);
  useEffect(() => {
    let on = true;
    const t = setTimeout(() => api.conversations(q).then((r) => on && setRows(space ? r.filter((c) => c.workspace === space.id) : r), () => {}), q ? 120 : 0);
    return () => { on = false; clearTimeout(t); };
  }, [q, rev, current, space?.id]);
  const rename = async () => {
    if (!edit) return;
    const e = edit;
    setEdit(null);
    if (e.title.trim()) { await attempt(api.updateConversation(e.id, { title: e.title.trim() })); onChanged(); }
  };
  const remove = async () => {
    if (!gone) return;
    const row = measure(gone.id);
    if (await attempt(api.deleteConversation(gone.id).then(() => true))) {
      if (current === gone.id) useStore.setState({ conversationId: null });
      if (row) useStore.setState({ snack: { ...row, title: gone.title } });
    }
    setGone(null);
    onChanged();
  };
  return (
    <aside className="flex w-64 shrink-0 flex-col">
      <div className="flex gap-1.5 px-4 pt-2 pb-3">
        <div className="relative min-w-0 flex-1"><Search size={14} className="absolute top-2.75 left-3 text-faint" /><input aria-label="Search conversations" placeholder="Search" className="field w-full pl-9" value={q} onChange={(e) => setQ(e.target.value)} /></div>
        <IconButton label="New conversation (Ctrl+N)" className="bg-raised/60" onClick={() => startChat(space?.model ?? null, space?.id ?? null)}><Plus size={16} /></IconButton>
      </div>
      {space && <div className="appear flex items-center gap-1 pr-4 pb-2 pl-7"><button type="button" onClick={() => go("workspaces", { workspaceId: space.id })} className="min-w-0 flex-1 truncate text-left font-semibold hover:underline hover:underline-offset-4">{space.name}</button><IconButton label="Show all conversations" className="size-7" onClick={() => useStore.setState({ chatSpace: null })}><X size={14} /></IconButton></div>}
      <div className="min-h-0 flex-1 overflow-y-auto px-4 pb-4"><ul className="relative"><Glide />
        {rows.map((c) => (
          <li key={c.id} data-glide data-chat={c.id} className={cx("group relative rounded-lg transition-colors", c.id === current && "bg-raised")}>
            {edit?.id === c.id ? <input autoFocus aria-label="Conversation name" className="field w-full" value={edit.title} onChange={(e) => setEdit({ ...edit, title: e.target.value })} onBlur={rename} onKeyDown={(e) => { if (e.key === "Enter") void rename(); if (e.key === "Escape") setEdit(null); }} /> : (
              <>
                <button type="button" aria-current={c.id === current || undefined} onClick={() => useStore.setState({ conversationId: c.id })} onDoubleClick={() => setEdit({ id: c.id, title: c.title })} className="block w-full px-3 py-2 text-left"><span className="block truncate">{c.title}</span><span className="block truncate text-xs text-faint">{c.snippet ?? [!space && spaces?.find((w) => w.id === c.workspace)?.name, ago(c.updatedAt)].filter(Boolean).join(", ")}</span></button>
                <span className="absolute top-1.5 right-1 flex rounded-md bg-raised opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100"><IconButton label="Rename" className="size-7" onClick={() => setEdit({ id: c.id, title: c.title })}><Pencil size={13} /></IconButton><IconButton label="Delete" className="size-7" onClick={() => setGone(c)}><Trash2 size={13} /></IconButton></span>
              </>
            )}
          </li>
        ))}
        {!rows.length && <li className="px-3 py-4 text-sm text-faint">{q ? "Nothing matches." : "Conversations appear here."}</li>}
      </ul></div>
      {!space && !q && rows.length > 0 && <div className="px-4 py-3"><Button variant="ghost" className="w-full" onClick={() => setAll(true)}><Trash2 size={14} />Delete all chats</Button></div>}
      <ClearChats open={all} onClose={() => setAll(false)} onDone={onChanged} />
      <Confirm open={!!gone} title="Delete this conversation?" action="Delete conversation" danger onConfirm={remove} onClose={() => setGone(null)}>“{gone?.title}” is deleted from this computer. This cannot be undone.</Confirm>
    </aside>
  );
}

function Num({ label, hint, value, placeholder, step, min, max, onChange }: { label: string; hint: string; value: number | null; placeholder: string; step: number; min: number; max: number; onChange: (v: number | null) => void }) {
  const [t, setT] = useState(value?.toString() ?? "");
  useEffect(() => setT(value?.toString() ?? ""), [value]);
  const save = () => {
    const n = t.trim() === "" ? null : Number(t);
    if (n != null && !Number.isFinite(n)) return setT(value?.toString() ?? "");
    const v = n == null ? null : Math.min(max, Math.max(min, n));
    setT(v?.toString() ?? "");
    if (v !== value) onChange(v);
  };
  return <label className="block"><span className="text-sm">{label}</span><input type="number" inputMode="decimal" className="field mt-1 w-full" placeholder={placeholder} step={step} min={min} max={max} value={t} onChange={(e) => setT(e.target.value)} onBlur={save} onKeyDown={(e) => e.key === "Enter" && save()} /><span className="mt-1 block text-xs text-faint">{hint}</span></label>;
}

function Params({ c, onSave, onClose }: { c: Conversation; onSave: (p: ChatParams) => void; onClose: () => void }) {
  const s = useStore((x) => x.settings);
  const simple = useSimple();
  const [sys, setSys] = useState(c.params.systemPrompt);
  useEffect(() => setSys(c.params.systemPrompt), [c.id]);
  const set = (p: Partial<ChatParams>) => onSave({ ...c.params, systemPrompt: sys, ...p });
  return (
    <aside aria-label="Conversation settings" className="page w-76 shrink-0 space-y-5 overflow-y-auto px-6 py-3" style={{ "--dir": 1 } as CSSProperties}>
      <div className="flex items-center justify-between"><h2 className="text-lg font-semibold">Conversation settings</h2><IconButton label="Close settings" onClick={onClose}><X size={15} /></IconButton></div>
      <label className="block"><span className="text-sm">{simple ? "How it should behave" : "System prompt"}</span><textarea className="field mt-1 h-32 w-full resize-y" placeholder={simple ? "Short answers, like a friend" : "How the model should behave"} value={sys} onChange={(e) => setSys(e.target.value)} onBlur={() => sys !== c.params.systemPrompt && set({ systemPrompt: sys })} /></label>
      <div><span className="text-sm">Thinking before it answers</span><Select label="Thinking" className="mt-1 w-full" value={c.params.thinking ?? ""} options={[{ value: "", label: `Default (${THINK[s.thinking].toLowerCase()})` }, ...Object.entries(THINK).map(([value, label]) => ({ value, label }))]} onChange={(v) => set({ thinking: (v || null) as Thinking | null })} /><span className="mt-1 block text-xs text-faint">Less thinking answers sooner. More helps with hard questions.</span></div>
      {!simple && <>
      <Num label="Temperature" hint="Lower is more predictable, higher more varied." placeholder="Model default" min={0} max={2} step={0.1} value={c.params.temperature} onChange={(temperature) => set({ temperature })} />
      <Num label="Top-p" hint="Limits choices to the most likely words." placeholder="Model default" min={0} max={1} step={0.05} value={c.params.topP} onChange={(topP) => set({ topP })} />
      <Num label="Maximum reply length" hint="In tokens. Empty means no limit." placeholder="No limit" min={1} max={131072} step={128} value={c.params.maxTokens} onChange={(maxTokens) => set({ maxTokens })} />
      <Num label="Context length" hint={`How much the model remembers. More uses more memory. Changing it reloads the model. Limit ${tokens(s.maxContext)}.`} placeholder={`Default (${s.defaultContext})`} min={512} max={s.maxContext} step={1024} value={c.params.context} onChange={(context) => set({ context })} />
      </>}
    </aside>
  );
}

function ReadAloud({ m }: { m: Message }) {
  const on = useSpeech((s) => s.id === m.id);
  const read = () => {
    const v = useStore.getState().voice;
    if (on) stopSpeaking();
    else if (v?.installed) speakText(m.id, m.content);
    else useStore.setState({ voiceAsk: true });
  };
  const can = useStore((s) => !!s.voice && (s.voice.supported || s.voice.installed) && !s.voiceJob);
  return can ? <button type="button" onClick={read} className="inline-flex items-center gap-1 rounded px-1.5 py-1 text-muted hover:bg-raised hover:text-text">{on ? <Square size={11} fill="currentColor" /> : <Volume2 size={13} />}{on ? "Stop reading" : "Read aloud"}</button> : null;
}

const Bubble = memo(function Bubble({ m, live, last, onEdit, onRetry }: { m: Message; live: boolean; last: boolean; onEdit: (id: string, text: string) => void; onRetry: () => void }) {
  const simple = useSimple();
  const [edit, setEdit] = useState<string | null>(null);
  const [think, setThink] = useState(false);
  const [wrote, setWrote] = useState(live);
  useEffect(() => { if (live) return setWrote(true); const t = setTimeout(() => setWrote(false), 700); return () => clearTimeout(t); }, [live]);
  const err = m.status.startsWith("error: ") ? m.status.slice(7) : null;
  const st = m.stats;
  let from = 0;
  const steps = m.steps ?? [];
  const parts = steps.map((step) => { const text = m.content.slice(from, Math.max(from, step.at)); from = Math.max(from, step.at); return { text, step }; });
  const rest = m.content.slice(from);
  const waits = steps.at(-1)?.state === "asking" || steps.at(-1)?.state === "running";
  if (m.role === "user")
    return (
      <article aria-label="You" className="sent group flex flex-col items-end">
        {!!m.documents?.length && <div className="mb-1.5 flex flex-wrap justify-end gap-2">{m.documents.map((d, n) => <Paper key={n} d={d} />)}</div>}
        {m.images.length > 0 && <div className="mb-1.5 flex flex-wrap justify-end gap-2">{m.images.map((i, n) => <img key={n} alt={`Attached image ${n + 1}`} src={`data:image/${i.startsWith("iVBOR") ? "png" : i.startsWith("UklG") ? "webp" : "jpeg"};base64,${i}`} style={{ "--i": n } as CSSProperties} className={cx("frame rounded-lg", m.images.length > 4 ? "h-20" : "max-h-48")} />)}</div>}
        {edit != null ? (
          <div className="w-full max-w-[85%]"><textarea autoFocus aria-label="Edit message" className="field w-full resize-y text-base" rows={Math.min(12, edit.split("\n").length + 1)} value={edit} onChange={(e) => setEdit(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setEdit(null)} /><div className="mt-2 flex items-center justify-end gap-2"><span className="flex-1 text-sm text-faint">Later messages are replaced.</span><Button onClick={() => setEdit(null)}>Cancel</Button><Button variant="primary" disabled={!edit.trim()} onClick={() => { onEdit(m.id, edit); setEdit(null); }}>Save and resend</Button></div></div>
        ) : m.content && <div className="selectable max-w-[85%] rounded-xl rounded-br-sm bg-raised px-4.5 py-3 text-[0.9375rem] leading-relaxed break-words whitespace-pre-wrap">{m.content}</div>}
        {edit == null && <div className="mt-0.5 flex items-center opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100"><span className="mr-1 text-xs text-faint">{time(m.createdAt)}</span><CopyButton text={() => m.content} /><button type="button" onClick={() => setEdit(m.content)} className="inline-flex items-center gap-1 rounded px-1.5 py-1 text-xs text-muted hover:bg-raised hover:text-text"><Pencil size={13} />Edit</button></div>}
      </article>
    );
  return (
    <article aria-label="Reply" className="rise group">
      {m.reasoning && <div className="mb-2"><button type="button" aria-expanded={think} onClick={() => setThink(!think)} className="flex items-center gap-1 text-sm text-muted hover:text-text"><ChevronRight size={14} className={cx("transition-transform", think && "rotate-90")} />{live && !m.content ? "Thinking" : "Thoughts"}</button><div className="fold" data-open={think} inert={!think}><div><div className="mt-2 pl-5 text-sm text-muted">{think && <Markdown text={m.reasoning} />}</div></div></div></div>}
      {parts.map((p, i) => <Fragment key={i}>{p.text.trim() && <Markdown text={p.text} />}<StepRow s={p.step} live={live} message={m.id} /></Fragment>)}
      {rest.trim() ? (wrote ? <LiveMarkdown text={rest} live={live} /> : <Markdown text={rest} />) : live && !waits && !m.reasoning && <Pulse size={18} className="text-accent" />}
      {!live && <Sources steps={steps} />}
      {err && <div className="mt-2"><Notice tone="bad" action={last ? <Button onClick={onRetry}>Try again</Button> : undefined}>{err}</Notice></div>}
      {!live && (
        <footer className="appear tnum mt-2 flex flex-wrap items-center gap-x-1 text-xs text-faint">
          <span className="mr-1">{[time(m.createdAt), plain(modelName(m.model) ?? ""), !simple && st?.tokensPerSecond != null && `${st.tokensPerSecond.toFixed(1)} tokens/s`, !simple && st?.ttftMs != null && `first token ${ms(st.ttftMs)}`, m.status === "stopped" && "stopped", m.status === "interrupted" && "interrupted when the app closed", st?.finish === "length" && "cut at the length limit", !!st?.parts && `read the ${st.parts[0]} of ${st.parts[1]} parts of the documents that fit the question`, st?.trimmed && `${st.trimmed} oldest messages left out, because the conversation got too long`].filter(Boolean).join(", ")}</span>
          <span className={cx("flex transition-opacity", !last && "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100")}>{m.content && <CopyButton text={() => m.content} />}{m.content && <ReadAloud m={m} />}{last && !err && <button type="button" onClick={onRetry} className="inline-flex items-center gap-1 rounded px-1.5 py-1 text-muted hover:bg-raised hover:text-text"><RefreshCw size={13} />Regenerate</button>}</span>
        </footer>
      )}
    </article>
  );
});

const toBase64 = (f: Blob) => new Promise<string>((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(",")[1] ?? ""); r.onerror = () => no(r.error); r.readAsDataURL(f); });

const accepted = new Set<string>();

export function Chat() {
  const simple = useSimple();
  const id = useStore((s) => s.conversationId);
  const local = useStore((s) => s.local);
  const saveHistory = useStore((s) => s.settings.saveHistory);
  const models = usableModels(local);
  const [conv, setConv] = useState<Conversation | null>(null);
  const [msgs, setMsgs] = useState<Message[]>([]);
  const [live, setLive] = useState(false);
  const [text, setText] = useState("");
  const [imgs, setImgs] = useState<string[]>([]);
  const [docs, setDocs] = useState<Document[]>([]);
  const [opening, setOpening] = useState<string | null>(null);
  const [clip, setClip] = useState<Clip | "reading" | null>(null);
  const [open, setOpen] = useState(false);
  const [rev, setRev] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const cur = useRef(id);
  cur.current = id;
  const spoke = useRef<string | null>(null);
  useEffect(() => stopSpeaking, [id]);
  const beat = useRef(0);
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const hand = useRef(-Infinity);
  const touched = () => { hand.current = performance.now(); };
  const file = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const early = useRef(new Map<string, Message | { content: string; reasoning: string | null; steps?: Step[] }>());
  const caught = (m: Message): Message => ({ ...m, ...early.current.get(m.id) });
  const changed = useCallback(() => setRev((r) => r + 1), []);

  useEffect(() => { if (!id) void api.conversations("").then((r) => r[0] && !useStore.getState().conversationId && useStore.setState({ conversationId: r[0].id }), () => {}); }, [id, rev]);
  useEffect(() => {
    setMsgs([]); setConv(null); setLive(false); setError(null); setImgs([]); setDocs([]); setClip(null);
    stick.current = true;
    if (!id) return;
    let on = true;
    Promise.all([api.conversations(""), api.messages(id), api.activeChats()]).then(([cs, ms, act]) => { if (on) { setConv(cs.find((c) => c.id === id) ?? null); setMsgs(ms); setLive(act.includes(id)); box.current?.focus(); } }, (e) => on && setError(errorText(e)));
    return () => { on = false; };
  }, [id]);
  useEffect(() => { if (id) void api.conversations("").then((cs) => setConv(cs.find((c) => c.id === id) ?? null), () => {}); }, [rev]);
  useEffect(() => {
    const offs = [
      listen<{ conversationId: string; messageId: string; text: string; reasoning: string }>("chat:delta", ({ payload: p }) => {
        const add = <M extends { content: string; reasoning: string | null }>(m: M): M => ({ ...m, content: m.content + p.text, reasoning: p.reasoning ? (m.reasoning ?? "") + p.reasoning : m.reasoning });
        const so = add(early.current.get(p.messageId) ?? { content: "", reasoning: null });
        early.current.set(p.messageId, so);
        if (p.conversationId !== cur.current) return;
        const { settings: s, voice } = useStore.getState();
        if (s.readAloud && voice?.installed && so.content && spoke.current !== p.messageId) { spoke.current = p.messageId; beginSpeaking(p.messageId); }
        if (so.content) hear(p.messageId, so.content, false);
        beat.current = Math.min(1.2, beat.current + 0.25 + (p.text.length + p.reasoning.length) / 40);
        setMsgs((ms) => ms.map((m) => (m.id === p.messageId ? add(m) : m)));
      }),
      listen<{ conversationId: string; messageId: string; steps: Step[] }>("chat:steps", ({ payload: p }) => {
        early.current.set(p.messageId, { ...(early.current.get(p.messageId) ?? { content: "", reasoning: null }), steps: p.steps });
        if (p.conversationId === cur.current) setMsgs((ms) => ms.map((m) => (m.id === p.messageId ? { ...m, steps: p.steps } : m)));
      }),
      listen<Message>("chat:done", ({ payload: p }) => { hear(p.id, p.content, true); early.current.clear(); early.current.set(p.id, p); if (p.conversationId === cur.current) { setMsgs((ms) => ms.map((m) => (m.id === p.id ? p : m))); setLive(false); } changed(); }),
    ];
    return () => offs.forEach((o) => void o.then((f) => f()));
  }, []);
  const has = msgs.length > 0;
  useEffect(() => {
    const e = scroller.current, inner = e?.firstElementChild;
    if (!e || !inner) return;
    const ro = new ResizeObserver(() => { if (stick.current) e.scrollTop = e.scrollHeight; });
    ro.observe(inner);
    return () => ro.disconnect();
  }, [has, id]);

  const resync = async () => { if (id) { const m = await api.messages(id).catch(() => null); if (m && cur.current === id) setMsgs(m); setLive((await api.activeChats().catch((): string[] => [])).includes(id)); } };
  const place = (...add: Message[]) => setMsgs((ms) => { const o = [...ms]; for (const m of add) { const i = o.findIndex((x) => x.id === m.id); if (i < 0) o.push(caught(m)); } return o; });
  const model = local?.models.find((m) => m.reference === conv?.model);
  const [heavy, setHeavy] = useState(false);
  const searchOn = useStore((s) => s.settings.webSearch), offline = useStore((s) => s.settings.localOnly);
  const [web, setWeb] = useState(false);
  const [askWeb, setAskWeb] = useState(false);
  const look = web && searchOn && !offline;
  const pcOn = useStore((s) => s.settings.usePc);
  const [askPc, setAskPc] = useState(false);
  const [nextPc, setNextPc] = useState(false);
  const pc = pcOn && (conv ? !!conv.params.pc : nextPc);
  const setPc = (on: boolean) => { if (conv) void patch({ params: { ...conv.params, pc: on } }); else setNextPc(on); };
  const send = async (sure = false) => {
    if ((!text.trim() && !imgs.length && !clip && !docs.length) || live || clip === "reading" || opening) return;
    if (!imgs.length && !clip && !docs.length) {
      try { if (await remember(text)) return setText(""); } catch (e) { return void toast(errorText(e), "bad"); }
    }
    if (model?.tooBig && !sure && !accepted.has(model.reference)) return setHeavy(true);
    let to = id;
    if (!to) { const c = await attempt(api.createConversation(models[0]?.reference ?? null, { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null, pc: nextPc })); if (!c) return; to = c.id; }
    const [t, i, v, d] = [text, imgs, clip, docs];
    setText(""); setImgs([]); setDocs([]); setClip(null); setLive(true); setError(null);
    stopSpeaking();
    stick.current = true;
    try {
      const [u, a] = await api.send(to, v ? `${clipNote(v)}\n${t}`.trim() : t, v ? [...v.frames, ...i] : i, d, look && t.trim() ? { web: navigator.language } : {});
      if (cur.current === to) place(u, a); else useStore.setState({ conversationId: to });
    } catch (e) {
      setError(errorText(e)); await resync();
      const kept = to ? await api.messages(to).catch(() => []) : [];
      if (kept.at(-1)?.role !== "user") { setText(t); setImgs(i); setClip(v); setDocs(d); }
    }
    changed();
  };
  const again = useCallback(async () => {
    const c = cur.current;
    if (!c) return;
    stopSpeaking();
    setLive(true); setError(null);
    try { const a = await api.regenerate(c); setMsgs((ms) => { const n = ms.findLastIndex((m) => m.role === "user"); return [...ms.slice(0, n + 1), caught(a)]; }); } catch (e) { setError(errorText(e)); await resync(); }
  }, [id]);
  const editMsg = useCallback(async (mid: string, t: string) => {
    stopSpeaking();
    setLive(true); setError(null);
    try { const a = await api.editMessage(mid, t); setMsgs((ms) => { const n = ms.findIndex((m) => m.id === mid); return [...ms.slice(0, n), { ...ms[n]!, content: t }, caught(a)]; }); } catch (e) { setError(errorText(e)); await resync(); }
  }, [id]);
  const patch = async (p: Parameters<typeof api.updateConversation>[1]) => { if (!conv) return; const c = await attempt(api.updateConversation(conv.id, p)); if (c) setConv(c); };
  const attach = async (list: Iterable<File>) => {
    const all = [...list], sight = (f: File) => (f.type.startsWith("video/") || (!!model?.vision && f.type.startsWith("image/"))) && f.type !== "image/svg+xml";
    const papers = all.filter((f) => !sight(f)), fs = all.filter(sight);
    if (papers.length) {
      const at = cur.current;
      if (papers.some((f) => f.size > 50 * 1024 ** 2)) toast("Documents can be at most 50 MB each.", "bad");
      else {
        setOpening(papers.length === 1 ? papers[0]!.name : `${papers.length} documents`);
        for (const f of papers) {
          const d = await attempt(f.arrayBuffer().then((b) => api.readDocument(f.name, new Uint8Array(b))));
          if (d && cur.current === at) setDocs((x) => [...x, d].slice(0, 8));
        }
        setOpening(null);
      }
    }
    if (!fs.length) return;
    if (!model?.vision) return void toast("This model cannot see videos. Documents, and photos of text, work with every model.", "bad");
    const film = fs.find((f) => f.type.startsWith("video/"));
    if (film) {
      const at = cur.current;
      setClip("reading");
      const c = await attempt(readVideo(film));
      if (cur.current !== at) return;
      setClip(c ?? null);
      const { defaultContext, maxContext } = useStore.getState().settings;
      if (c && conv && (conv.params.context ?? defaultContext) < 8192 && maxContext >= 8192) { await patch({ params: { ...conv.params, context: 8192 } }); toast("This conversation now has 8,192 tokens of room, so the video fits."); }
      if (!fs.some((f) => f.type.startsWith("image/"))) return;
    }
    const ok = fs.filter((f) => /^image\/(png|jpeg|webp)$/.test(f.type));
    if (!ok.length) return void toast("Attach PNG, JPEG or WebP images, or a video.", "bad");
    if (ok.some((f) => f.size > 12 * 1024 ** 2)) return void toast("Images can be at most 12 MB each.", "bad");
    const b: string[] | undefined = await attempt(Promise.all(ok.map(toBase64)));
    if (b) setImgs((x) => [...x, ...b].slice(0, 4));
  };
  const readImages = async () => {
    const at = cur.current, all = imgs;
    setOpening("the text");
    for (const [n, i] of all.entries()) {
      const d = await attempt(api.readDocument(`Picture ${n + 1}`, Uint8Array.from(atob(i), (c) => c.charCodeAt(0))));
      if (d && cur.current === at) { setDocs((x) => [...x, d].slice(0, 8)); setImgs((x) => x.filter((y) => y !== i)); }
    }
    setOpening(null);
  };
  const online = useStore((s) => !s.settings.localOnly && !!s.extensions?.some((e) => e.enabled && e.online));
  const companion = useStore((s) => s.settings.companion);
  const newest = msgs.at(-1)?.role === "assistant" ? msgs.at(-1) : undefined;
  const space = useStore((s) => s.workspaces?.find((w) => w.id === conv?.workspace));
  const usable = !!conv?.model && models.some((m) => m.reference === conv.model);
  return (
    <div className="flex h-full">
      <List current={id} rev={rev} onChanged={changed} />
      <section className="flex min-w-0 flex-1 flex-col">
        {conv && (
          <div className="flex h-13 shrink-0 items-center gap-3 px-6">
            <Select label="Model" className="max-w-96 min-w-0 bg-transparent text-lg font-semibold tracking-tight -ml-3" disabled={live} value={conv.model ?? ""} onChange={(m) => patch({ model: m })}
              options={[...(usable ? [] : [{ value: conv.model ?? "", label: conv.model ? `${modelName(conv.model)} (not available)` : "Choose a model" }]), ...models.map((m) => ({ value: m.reference, label: plain(m.name), hint: simple ? undefined : [m.quant, engineName(m.runtime)].filter(Boolean).join(", ") }))]} />
            <StateDot model={conv.model} />
            {space && <button type="button" data-tip={space.folder} onClick={() => go("workspaces", { workspaceId: space.id })} className="flex min-w-0 items-center gap-1.5 text-sm text-muted hover:text-text"><FolderOpen size={14} className="shrink-0" /><span className="truncate">{space.name}</span></button>}
            <span className="flex-1" />
            {!saveHistory && <span className="text-sm text-limited">New conversations are not kept</span>}
            {companion && <IconButton label="Call Pombo" disabled={live} onClick={() => useStore.setState({ calling: true })}><Phone size={15} /></IconButton>}
            <IconButton label="Export conversation" disabled={!msgs.length} onClick={() => attempt(api.exportConversations(conv.id, "markdown")).then((p) => p && toast(`Saved to ${p}`, "good"))}><Download size={15} /></IconButton>
            <IconButton label="Conversation settings" active={open} onClick={() => setOpen(!open)}><SlidersHorizontal size={15} /></IconButton>
          </div>
        )}
        <div ref={scroller} onScroll={(e) => { const t = e.currentTarget; const near = t.scrollHeight - t.scrollTop - t.clientHeight < 60; if (near) stick.current = true; else if (performance.now() - hand.current < 600) stick.current = false; }} onWheel={touched} onTouchMove={touched} onKeyDown={touched} onPointerDown={() => { hand.current = Infinity; addEventListener("pointerup", touched, { once: true }); }} className="min-h-0 flex-1 overflow-y-auto">
          {msgs.length ? <div className="mx-auto max-w-3xl space-y-9 px-6 pt-6 pb-14">{msgs.map((m, i) => <Bubble key={m.id} m={m} live={live && i === msgs.length - 1} last={i === msgs.length - 1} onEdit={editMsg} onRetry={again} />)}</div> : (
            <div className="appear mx-auto flex h-full max-w-3xl flex-col justify-end px-6 pb-7">
              {companion && <Companion size={220} live={live} typing={!!text} trouble={!!error} asleep={!!local && !models.length} className="pop mb-4 -ml-8" />}
              <h2 className="display text-4xl text-balance">{local && !models.length ? "No model to chat with" : model && usable ? plain(model.name) : conv ? "Choose a model above" : "Start a conversation"}</h2>
              <p className="mt-4 max-w-lg text-lg text-muted">{local && !models.length ? "Download a model that fits this computer, or import one you already have." : space ? "Ask about the files in this folder, or ask for a change. You see each change before it is saved." : look ? "The model runs on this computer. The words you write are sent to DuckDuckGo and Wikipedia to look them up." : online ? "The model runs on this computer. An extension that is on can use the internet, and asks you first." : "It runs on this computer. Nothing you write here leaves it."}</p>
              {local && !models.length && <div className="mt-5"><Button variant="primary" onClick={() => go("explore")}>Explore models</Button></div>}
            </div>
          )}
        </div>
        <div className="relative mx-auto w-full max-w-3xl px-6 pb-6">
          {error && <div className="mb-2"><Notice tone="bad" action={msgs.at(-1)?.role === "user" ? <Button onClick={again}>Try again</Button> : undefined}>{error}</Notice></div>}
          <Voice active={live} beat={beat} height={34} className="mb-2" />
          <div className="relative">{companion && msgs.length > 0 && <Companion size={112} beat={beat} live={live} reply={newest?.content} trouble={!!error || !!newest?.status.startsWith("error")} typing={!!text} roam={460} className="absolute right-2 bottom-[-9px] z-10" />}</div>
          <div data-drop onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); if (e.dataTransfer.files.length) void attach(e.dataTransfer.files); }} className="rounded-xl bg-raised/70 transition-colors focus-within:bg-raised">
            {clip && <div className="flex items-center gap-3 px-3 pt-3">
              {clip === "reading" ? <p className="flex items-center gap-2 px-2 text-sm text-muted"><Pulse size={14} />Reading the video</p> : <>
                <div className="flex overflow-hidden rounded-md">{clip.frames.map((f, n) => <img key={n} alt="" src={`data:image/jpeg;base64,${f}`} style={{ "--i": n } as CSSProperties} className="frame h-14 w-10 object-cover" />)}</div>
                <div className="min-w-0 flex-1 text-sm"><p className="truncate font-medium">{clip.name}</p><p className="text-muted">Seen as {clip.frames.length} pictures, without sound</p></div>
                <IconButton label="Remove video" onClick={() => setClip(null)}><X size={15} /></IconButton></>}
            </div>}
            {(docs.length > 0 || opening) && <div className="flex flex-wrap gap-2 px-3 pt-3">{docs.map((d, n) => <Paper key={n} d={info(d)} onRemove={() => setDocs(docs.filter((_, k) => k !== n))} />)}{opening && <p className="flex items-center gap-2 px-2 text-sm text-muted"><Pulse size={14} />Reading {opening}</p>}</div>}
            {imgs.length > 0 && <div className="flex flex-wrap gap-2 px-3 pt-3">{imgs.map((i, n) => <button key={n} type="button" aria-label={`Remove image ${n + 1}`} title="Remove" onClick={() => setImgs(imgs.filter((_, k) => k !== n))} className="group relative size-14 overflow-hidden rounded-md border border-line"><img alt="" src={`data:image/png;base64,${i}`} className="size-full object-cover" /><span className="absolute inset-0 flex items-center justify-center bg-[#0009] text-[#fff] opacity-0 group-hover:opacity-100"><X size={16} /></span></button>)}</div>}
            {imgs.length > 0 && <button type="button" disabled={!!opening} onClick={() => void readImages()} className="mx-4 mt-2 text-sm text-muted underline underline-offset-3 hover:text-text">Read the text in {imgs.length === 1 ? "it" : "them"} instead</button>}
            <textarea ref={box} aria-label="Message" rows={1} value={text} disabled={!models.length} placeholder={models.length ? "Write a message" : "Install a model to start chatting"} className="block max-h-56 w-full resize-none bg-transparent px-5 pt-4 pb-1 text-[0.9375rem] outline-none! [field-sizing:content] placeholder:text-faint" onChange={(e) => { setText(e.target.value); e.target.style.height = "auto"; e.target.style.height = `${e.target.scrollHeight}px`; }}
              onPaste={(e) => { const f = [...e.clipboardData.files]; if (f.length) { e.preventDefault(); void attach(f); } }}
              onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send(); } }} />
            <div className="flex items-center gap-1 px-2.5 pb-2.5">
              <input ref={file} type="file" hidden multiple accept={`${model?.vision ? "video/*," : ""}image/png,image/jpeg,image/webp,image/bmp,image/tiff,.pdf,.docx,.txt,.md,.csv,.tsv,.json,.xml,.html,.log,.yaml,.yml,.toml,.ini,.srt,.tex,.js,.ts,.tsx,.py,.rs,.go,.java,.c,.h,.cpp,.cs,.css,.sql,.sh`} onChange={(e) => { if (e.target.files) void attach(e.target.files); e.target.value = ""; }} />
              <IconButton label={model?.vision ? "Attach a document, images or a video" : "Attach a document or a photo of text"} disabled={!models.length} onClick={() => file.current?.click()}><Paperclip size={16} /></IconButton>
              <ExtensionsButton />
              <IconButton label={offline ? "Web search is off in local-only mode" : look ? "Look it up on the web: on" : "Look it up on the web"} aria-pressed={look} disabled={offline || !models.length} onClick={() => (searchOn ? setWeb(!web) : setAskWeb(true))} className={look ? "text-text" : undefined}><Globe size={16} />{look && <span aria-hidden className="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-accent" />}</IconButton>
              <IconButton label={pc ? "Use my PC in this chat: on" : "Use my PC in this chat"} aria-pressed={pc} disabled={live || !models.length} onClick={() => (pcOn ? setPc(!pc) : setAskPc(true))} className={pc ? "text-text" : undefined}><MousePointer2 size={16} />{pc && <span aria-hidden className="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-accent" />}</IconButton>
              <span className="flex-1 pr-2 text-right text-xs text-faint">Shift+Enter for a new line</span>
              <button type="button" aria-label={live ? "Stop" : "Send"} data-tip={live ? "Stop" : "Send"} data-live={live} disabled={!live && ((!text.trim() && !imgs.length && !clip && !docs.length) || clip === "reading" || !!opening || (!!conv && !usable))} onClick={() => (live ? id && void attempt(api.stop(id)) : void send())} className="swap relative flex size-9 items-center justify-center overflow-hidden rounded-lg bg-text text-bg transition-[background-color,color,transform] active:scale-[0.9] disabled:bg-line disabled:text-faint"><ArrowUp size={17} /><Square size={12} fill="currentColor" /></button>
            </div>
          </div>
        </div>
      </section>
      <Confirm open={heavy} title="This model does not fit in memory" action="Load it anyway" onConfirm={() => { if (model) accepted.add(model.reference); setHeavy(false); void send(true); }} onClose={() => setHeavy(false)}>{model?.tooBig} A smaller version of the model runs better.</Confirm>
      <Confirm open={askWeb} title="Let Pombo look things up?" action="Turn on web search" onClose={() => setAskWeb(false)} onConfirm={async () => { setAskWeb(false); if (await updateSettings({ webSearch: true })) setWeb(true); }}>
        While the globe is on, the words of your message are sent to DuckDuckGo and Wikipedia. They see those words and your internet address. The rest of the conversation, pictures and documents stay here, and the answer is still written on this computer.
        <span className="mt-3 block">You see every source under the answer. Turn it off with the globe, or for good under Settings, Privacy.</span>
      </Confirm>
      <PcConfirm open={askPc} onClose={() => setAskPc(false)} onDone={() => setPc(true)} />
      {open && conv && <Params c={conv} onSave={(params) => patch({ params })} onClose={() => setOpen(false)} />}
    </div>
  );
}
