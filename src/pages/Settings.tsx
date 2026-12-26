import { css, FURS, type FurName } from "../lib/fur";
import { HATS } from "../lib/hats";
import { KeyField } from "../components/KeyField";
import { FolderOpen, Plus, Trash2 } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Companion } from "../components/Companion";
import { ExtensionsTab } from "../components/Extensions";
import { HardwareReport, ScanProgress } from "../components/Hardware";
import { Facts } from "../components/ModelCard";
import { Select } from "../components/Select";
import { PcConfirm } from "../components/PcConfirm";
import { Bar, Button, Confirm, Empty, IconButton, Notice, Panel, Segmented, Toggle, cx } from "../components/ui";
import { api } from "../lib/api";
import { UNKNOWN, ago, bytes, percent, plain, time } from "../lib/format";
import { MOODS, setVolume, speakText, stopSpeaking, useSpeech } from "../lib/speaker";
import { attempt, refreshRecommendations, refreshExtensions, refreshMemories, refreshReminders, refreshVoice, refreshWorkspaces, lookForUpdate, scan, toast, updateSettings, usableModels, useStore } from "../lib/store";
import type { AppInfo, BackupSummary, Contact, HearingStatus, Settings as S } from "../lib/types";
import { THINK } from "./Chat";
import { engineName } from "./Models";

const TABS = [["appearance", "Appearance"], ["companion", "Pombo"], ["extensions", "Extensions"], ["models", "Models"], ["performance", "Performance"], ["privacy", "Privacy"], ["application", "Application"], ["hardware", "Hardware"]] as const;

const Row = ({ title, hint, children }: { title: string; hint?: ReactNode; children: ReactNode }) => (
  <div className="flex min-h-14 items-center justify-between gap-8 py-3.5"><div className="min-w-0"><p className="font-medium">{title}</p>{hint && <p className="selectable max-w-xl text-sm break-words text-muted">{hint}</p>}</div><div className="flex shrink-0 items-center gap-2">{children}</div></div>
);
const Group = ({ title, children }: { title: string; children: ReactNode }) => <Panel title={title}><div className="divide-y divide-line">{children}</div></Panel>;

function NumberField({ label, value, min, max, step = 1, unit, onSave }: { label: string; value: number; min: number; max: number; step?: number; unit?: string; onSave: (v: number) => void }) {
  const [t, setT] = useState(String(value));
  useEffect(() => setT(String(value)), [value]);
  const save = () => { const n = Number(t); if (t.trim() === "" || !Number.isFinite(n)) return setT(String(value)); const v = Math.min(max, Math.max(min, n)); setT(String(v)); if (v !== value) onSave(v); };
  return <><input aria-label={label} type="number" className="field w-28 text-right" value={t} min={min} max={max} step={step} onChange={(e) => setT(e.target.value)} onBlur={save} onKeyDown={(e) => e.key === "Enter" && save()} />{unit && <span className="w-14 text-sm text-muted">{unit}</span>}</>;
}
function TextField({ label, value, placeholder, onSave }: { label: string; value: string; placeholder?: string; onSave: (v: string) => void }) {
  const [t, setT] = useState(value);
  useEffect(() => setT(value), [value]);
  const save = () => t !== value && onSave(t.trim());
  return <input aria-label={label} className="field w-72" value={t} placeholder={placeholder} spellCheck={false} onChange={(e) => setT(e.target.value)} onBlur={save} onKeyDown={(e) => e.key === "Enter" && save()} />;
}

function Appearance({ s }: { s: S }) {
  return (
    <Group title="Appearance">
      <Row title="Theme"><Segmented label="Theme" value={s.theme} onChange={(theme) => updateSettings({ theme })} options={[["dark", "Dark"], ["light", "Light"], ["system", "System"]]} /></Row>
      <Row title="Simple mode" hint="Hides technical words and the finer chat settings. Everything keeps working the same."><Toggle label="Simple mode" checked={s.simple} onChange={(simple) => updateSettings({ simple })} /></Row>
      <Row title="Animation" hint="Windows' own reduced-motion setting always wins."><Segmented label="Animation" value={s.animation} onChange={(animation) => updateSettings({ animation })} options={[["full", "Full"], ["reduced", "Reduced"], ["off", "Off"]]} /></Row>
      <Row title="Welcome when Fluffin opens" hint="A click or any key skips it."><Toggle label="Welcome when Fluffin opens" checked={s.welcome} onChange={(welcome) => updateSettings({ welcome })} /></Row>
      <Row title="Interface size" hint="Also Ctrl and plus or minus."><Select label="Interface size" className="min-w-44" value={String(s.uiScale)} options={[...[0.8, 0.9, 1, 1.1, 1.2, 1.3, 1.4, 1.5].map((v) => ({ value: String(v), label: `${Math.round(v * 100)}%` }))]} onChange={(v) => updateSettings({ uiScale: +v })} /></Row>
    </Group>
  );
}
const VOICES = [["F1", "Voice 1", "high"], ["F2", "Voice 2", "high, lively"], ["F4", "Voice 3", "high"], ["F3", "Voice 4", "medium high"], ["F5", "Voice 5", "medium"], ["M1", "Voice 6", "medium, lively"], ["M4", "Voice 7", "low"], ["M3", "Voice 8", "low"], ["M2", "Voice 9", "low, lively"], ["M5", "Voice 10", "very low"]] as const;

function Slider({ label, value, min, max, onSave, onMove }: { label: string; value: number; min: number; max: number; onSave: (v: number) => void; onMove?: (v: number) => void }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  const save = () => v !== value && onSave(v);
  return <><input type="range" aria-label={label} className="w-44 accent-(--color-accent)" min={min} max={max} step={0.05} value={v} onChange={(e) => { setV(+e.target.value); onMove?.(+e.target.value); }} onPointerUp={save} onKeyUp={save} onBlur={save} /><span className="tnum w-12 text-right text-sm text-muted">{percent(v * 100)}</span></>;
}
function Anywhere({ s }: { s: S }) {
  const [problems, setProblems] = useState<string[]>([]);
  const [hearing, setHearing] = useState<HearingStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [hands, setHands] = useState(false);
  const look = () => { void api.keyProblems().then(setProblems, () => {}); void api.hearingStatus().then(setHearing, () => {}); };
  useEffect(look, [s.pomboKey, s.talkKey, s.textKey]);
  const get = async () => { setBusy(true); await attempt(api.setupHearing()); setBusy(false); look(); };
  return (
    <Group title="In any program">
      {problems.map((p) => <Notice key={p} tone="warn">{p}</Notice>)}
      <Row title="Ask Pombo" hint="These keys open his small window over whatever you are doing. Press them again to close it."><KeyField label="Ask Pombo" value={s.pomboKey} onSave={(pomboKey) => void updateSettings({ pomboKey })} /></Row>
      <Row title="Explain or rewrite" hint="Mark text in any program, then press these keys. Pombo explains it, fixes it or rewrites it, and can put the new text in its place. He copies the marked text to read it, and puts your clipboard back."><KeyField label="Explain or rewrite" value={s.textKey} onSave={(textKey) => void updateSettings({ textKey })} /></Row>
      <Row title="Talk to type" hint="Hold the keys and speak. When you let go, your words are typed where the cursor is. The microphone is on only while you hold them, and nothing leaves this computer."><KeyField label="Talk to type" value={s.talkKey} onSave={(talkKey) => void updateSettings({ talkKey })} /></Row>
      {s.talkKey && hearing && !hearing.ready && <Row title="Pombo's hearing" hint={`Talk to type needs it. Downloads ${bytes(hearing.download)} once, from Hugging Face and GitHub.`}><Button variant="primary" busy={busy} disabled={s.localOnly} onClick={get}>Download {bytes(hearing.download)}</Button></Row>}
      <Row title="Let Pombo use your PC" hint="“Open Google”, “new tab” and other plain requests are done at once, in any chat. For everything else, press the pointer button in a chat: any model that can use tools then sees your screen, clicks and types, and he asks first. Esc, his Stop button, or your own mouse stops him. Small models click wrong more often, so they ask more."><Toggle label="Let Pombo use your PC" checked={s.usePc} onChange={(on) => (on ? setHands(true) : void updateSettings({ usePc: false }))} /></Row>
      <Row title="Stay by the clock" hint="Closing the window keeps Fluffin running, so the keys still work. Quit from its icon by the clock."><Toggle label="Stay by the clock" checked={s.stay} onChange={(stay) => updateSettings({ stay })} /></Row>
      <PcConfirm open={hands} onClose={() => setHands(false)} />
    </Group>
  );
}
function Memories({ s }: { s: S }) {
  const list = useStore((x) => x.memories);
  const [text, setText] = useState("");
  const [all, setAll] = useState(false);
  const add = async () => { if (text.trim() && (await attempt(api.addMemory(text.trim())))) setText(""); };
  return (
    <Group title="What Pombo remembers">
      <Row title="Remember me" hint="Your name, what you like, and whatever you ask him to remember. He uses it in every conversation. It is kept only on this computer."><Toggle label="Remember me" checked={s.memory} onChange={(memory) => updateSettings({ memory })} /></Row>
      {list.map((m) => <div key={m.id} className="flex items-center gap-3 py-2.5"><p className="selectable min-w-0 flex-1 break-words">{m.text}</p><IconButton label={`Forget: ${m.text}`} onClick={() => void attempt(api.removeMemory(m.id))}><Trash2 size={15} /></IconButton></div>)}
      <form className="flex gap-2 py-3.5" onSubmit={(e) => { e.preventDefault(); void add(); }}><input aria-label="Something to remember" className="field min-w-0 flex-1" placeholder="I am a vegetarian" maxLength={300} value={text} onChange={(e) => setText(e.target.value)} /><Button type="submit" disabled={!text.trim()}>Remember</Button>{list.length > 0 && <Button variant="danger" onClick={() => setAll(true)}>Forget all</Button>}</form>
      <Confirm open={all} title="Forget everything about you?" action="Forget all" danger onClose={() => setAll(false)} onConfirm={async () => { setAll(false); await attempt(api.clearMemories(), "Pombo forgot everything"); }}>All {list.length} things he remembers are deleted for good. Old conversations stay.</Confirm>
    </Group>
  );
}
function CompanionTab({ s }: { s: S }) {
  const v = useStore((x) => x.voice), job = useStore((x) => x.voiceJob);
  const models = usableModels(useStore((x) => x.local));
  const talking = useSpeech((x) => x.id === "try");
  const [gone, setGone] = useState(false);
  const say = () => (talking ? stopSpeaking() : speakText("try", "Hello! I am Pombo, and I am so happy you are here. What should we make today?"));
  return (
    <>
      {s.companion && <Companion size={200} className="-mt-10 mb-3! -ml-6" />}
      <Group title="Pombo">
        <Row title="Show Pombo" hint="The fluffy one on Home and in chats. His face follows what the model does and the words in its reply. Stroke him, or click him."><Toggle label="Show Pombo" checked={s.companion} onChange={(companion) => updateSettings({ companion })} /></Row>
        <Row title="Colour"><div role="radiogroup" aria-label="Colour" className="flex gap-2">{(Object.keys(FURS) as FurName[]).map((k) => <button key={k} type="button" role="radio" aria-checked={s.fur === k} aria-label={FURS[k].name} data-tip={FURS[k].name} onClick={() => void updateSettings({ fur: k })} className={cx("size-8 rounded-full ring-offset-2 ring-offset-bg transition-[box-shadow,transform] active:scale-90", s.fur === k ? "ring-2 ring-text" : "hover:ring-2 hover:ring-line")} style={{ background: css(FURS[k].colour.tip) }} />)}</div></Row>
        <Row title="Hat"><Select label="Hat" className="min-w-52" value={s.hat} options={Object.entries(HATS).map(([value, label]) => ({ value: value as string, label }))} onChange={(hat) => void updateSettings({ hat })} /></Row>
        <Row title="Naps and tricks" hint="He plays a little by himself, and falls asleep when you leave him alone for two minutes."><Toggle label="Naps and tricks" checked={s.playful} onChange={(playful) => updateSettings({ playful })} /></Row>
      </Group>
      <Memories s={s} />
      <Anywhere s={s} />
      <Group title="Calls">
        <Row title="Model for calls" hint="Automatic uses your usual model if it is quick here, and otherwise the best quick one you have."><Select label="Model for calls" className="min-w-52" value={s.callModel ?? ""} options={[{ value: "", label: "Automatic" }, ...models.map((m) => ({ value: m.reference, label: plain(m.name) }))]} onChange={(r) => void updateSettings({ callModel: r || null })} /></Row>
      </Group>
      <Group title="Voice">
        {!v?.installed ? (
          <Row title="Voice" hint={v?.supported === false ? "The voice needs 64-bit Windows." : job ? <>Downloading, {bytes(job.done)} of {bytes(job.total)}</> : `A natural voice that runs on this computer, in 31 languages. ${v ? `Downloads ${bytes(v.size)} once.` : ""}`}>
            {job ? <><span className="w-40"><Bar label="Voice download" value={job.total ? (job.done / job.total) * 100 : 0} /></span><Button onClick={() => attempt(api.cancelVoiceInstall())}>Cancel</Button></> : <Button variant="primary" disabled={!v?.supported} onClick={() => useStore.setState({ voiceAsk: true })}>Get the voice</Button>}
          </Row>
        ) : <>
          <Row title="Read chat replies aloud" hint="Off: he talks only in calls and when you click him. On: he also reads what he writes in chats."><Toggle label="Read chat replies aloud" checked={s.readAloud} onChange={(readAloud) => { if (!readAloud) stopSpeaking(); void updateSettings({ readAloud }); }} /></Row>
          <Row title="Voice"><Select label="Voice" className="min-w-52" value={s.voice} options={VOICES.map(([value, label, hint]) => ({ value: value as string, label, hint }))} onChange={(voice) => { stopSpeaking(); void updateSettings({ voice }); }} /><Button onClick={say}>{talking ? "Stop" : "Listen"}</Button></Row>
          <Row title="Mood" hint="Changes how quickly he speaks, his pauses, and how he words things in calls."><Segmented label="Mood" value={s.voiceMood} onChange={(voiceMood) => { stopSpeaking(); void updateSettings({ voiceMood }); }} options={(Object.keys(MOODS) as (keyof typeof MOODS)[]).map((k) => [k, MOODS[k].name])} /></Row>
          <Row title="Speed"><Slider label="Speed" value={s.voiceSpeed} min={0.8} max={1.3} onSave={(voiceSpeed) => updateSettings({ voiceSpeed })} /></Row>
          <Row title="Volume"><Slider label="Volume" value={s.voiceVolume} min={0} max={1} onMove={setVolume} onSave={(voiceVolume) => updateSettings({ voiceVolume })} /></Row>
          <Row title="Voice files" hint={<>Supertonic 3 by Supertone, OpenRAIL-M licence. {v.folder}</>}><Button variant="ghost" onClick={() => attempt(api.openLink(v.license))}>Licence</Button><Button onClick={() => setGone(true)}>Remove</Button></Row>
        </>}
      </Group>
      <Confirm open={gone} title="Remove the voice?" action="Remove voice" danger onClose={() => setGone(false)} onConfirm={async () => { setGone(false); stopSpeaking(); await attempt(api.removeVoice(), "Voice removed"); void refreshVoice(); }}>Its files are deleted from this computer. You can download them again.</Confirm>
    </>
  );
}
function Instructions({ s }: { s: S }) {
  const [text, setText] = useState(s.instructions);
  useEffect(() => setText(s.instructions), [s.instructions]);
  const changed = text.trim() !== s.instructions;
  return (
    <Group title="Custom instructions">
      <div className="py-3.5">
        <label htmlFor="instructions" className="text-sm text-muted">Every model reads this first, in every chat and call. Say who you are, and how you want your answers.</label>
        <textarea id="instructions" className="field mt-3 h-auto! min-h-32 w-full resize-y py-3 leading-relaxed" maxLength={4000} placeholder={"Call me Alex. Answer in short, simple words.\nWhen you write code, use Python."} value={text} onChange={(e) => setText(e.target.value)} />
        <div className="mt-3 flex items-center gap-2">
          <Button variant="primary" disabled={!changed} onClick={() => void updateSettings({ instructions: text.trim() })}>{changed || !s.instructions ? "Save" : "Saved"}</Button>
          {changed && <Button variant="ghost" onClick={() => setText(s.instructions)}>Undo</Button>}
          <span className="tnum ml-auto text-sm text-faint">{text.length} of 4000</span>
        </div>
      </div>
    </Group>
  );
}
function ModelsTab({ s }: { s: S }) {
  const models = usableModels(useStore((x) => x.local));
  const cat = useStore((x) => x.catalog);
  const pick = async () => { const p = await attempt(api.pickFolder()); if (p && (await updateSettings({ modelsDir: p }))) toast("New downloads go to the new folder. Existing models stay where they are.", "good"); };
  return (
    <>
      <Group title="Models">
        <Row title="Storage folder" hint={s.modelsDir}><Button variant="ghost" onClick={() => attempt(api.openFolder("models"))}><FolderOpen size={14} />Open</Button><Button onClick={pick}>Change</Button></Row>
        <Row title="Default model" hint="Used for new conversations."><Select label="Default model" className="w-72" value={s.defaultModel ?? ""} options={[{ value: "", label: "Choose automatically" }, ...models.map((m) => ({ value: m.reference, label: m.name, hint: engineName(m.runtime) }))]} onChange={(v) => updateSettings({ defaultModel: v || null })} /></Row>
        <Row title="Run models with" hint="Breaks the tie when no default model is set."><Select label="Run models with" className="min-w-44" value={s.defaultRuntime} options={[{ value: "auto", label: "Automatic" }, { value: "ollama", label: "Ollama" }, { value: "llamacpp", label: "llama.cpp" }]} onChange={(v) => updateSettings({ defaultRuntime: v as S["defaultRuntime"] })} /></Row>
      </Group>
      <Instructions s={s} />
      <Group title="Answers">
        <Row title="Do exactly what I say" hint="Every model is told to follow your words to the letter, with no extra advice, warnings or questions. A model can still refuse something: its makers trained that in."><Toggle label="Do exactly what I say" checked={s.exact} onChange={(exact) => updateSettings({ exact })} /></Row>
        <Row title="Thinking before it answers" hint="Many new models think for a long time before the first word. Hardly any is the fastest. You can change it for one conversation too."><Select label="Thinking before it answers" className="min-w-52" value={s.thinking} options={Object.entries(THINK).map(([value, label]) => ({ value, label }))} onChange={(v) => updateSettings({ thinking: v as S["thinking"] })} /></Row>
      </Group>
      <Group title="Catalogue and downloads">
        <Row title="Refresh the catalogue" hint={`${cat?.models ?? 0} models saved, last checked ${cat?.refreshedAt ? ago(cat.refreshedAt) : "never"}.`}><Select label="Refresh the catalogue" className="min-w-44" value={String(s.autoRefreshHours)} options={[...([[0, "Only when I ask"], [6, "Every 6 hours"], [12, "Every 12 hours"], [24, "Every day"], [168, "Every week"]] as const).map(([v, l]) => ({ value: String(v), label: l }))]} onChange={(v) => updateSettings({ autoRefreshHours: +v })} /></Row>
        <Row title="Saved catalogue" hint="Clears the saved list. Installed models are not touched."><Button onClick={async () => { await attempt(api.catalogClear(), "Saved catalogue cleared"); useStore.setState({ catalog: await api.catalogStatus() }); void refreshRecommendations(true); }}>Clear</Button></Row>
        <Row title="Connections per download" hint="More connections make big files arrive faster. Lower it if other things on your network slow down."><Segmented label="Connections per download" value={String(s.connections)} onChange={(v) => updateSettings({ connections: +v })} options={[["1", "1"], ["4", "4"], ["8", "8"], ["16", "16"]]} /></Row>
        <Row title="Downloads at the same time"><Segmented label="Downloads at the same time" value={String(s.maxParallelDownloads)} onChange={(v) => updateSettings({ maxParallelDownloads: +v })} options={[["1", "1"], ["2", "2"], ["3", "3"], ["4", "4"]]} /></Row>
        <Row title="Notify when a download ends"><Toggle label="Notify when a download ends" checked={s.notifyDownloads} onChange={(notifyDownloads) => updateSettings({ notifyDownloads })} /></Row>
      </Group>
    </>
  );
}
function PerformanceTab({ s }: { s: S }) {
  const cores = useStore((x) => x.hardware?.cpu.physicalCores);
  const setServer = (i: number, p: Partial<S["customServers"][number]>) => updateSettings({ customServers: s.customServers.map((c, n) => (n === i ? { ...c, ...p } : c)) });
  return (
    <>
      <Notice>These apply the next time a model loads. Context and thread settings reach Ollama and llama.cpp; LM Studio and other servers manage their own.</Notice>
      <Group title="Processing">
        <Row title="Use the graphics card" hint="Automatic puts as much of the model on the GPU as fits."><Select label="Use the graphics card" className="min-w-44" value={s.gpuOffload} options={[{ value: "auto", label: "Automatic" }, { value: "max", label: "Everything on the GPU" }, { value: "custom", label: "Set number of layers" }, { value: "off", label: "Processor only" }]} onChange={(v) => updateSettings({ gpuOffload: v as S["gpuOffload"] })} /></Row>
        {s.gpuOffload === "custom" && <Row title="Layers on the GPU"><NumberField label="Layers on the GPU" value={s.gpuLayers} min={0} max={999} onSave={(gpuLayers) => updateSettings({ gpuLayers })} /></Row>}
        <Row title="Processor threads" hint={`0 lets the engine decide.${cores ? ` This processor has ${cores} physical cores.` : ""}`}><NumberField label="Processor threads" value={s.cpuThreads} min={0} max={256} onSave={(cpuThreads) => updateSettings({ cpuThreads })} /></Row>
      </Group>
      <Group title="Context and memory">
        <Row title="Default context" hint="How much of a conversation a model can see. More uses more memory."><NumberField label="Default context" value={s.defaultContext} min={512} max={s.maxContext} step={1024} unit="tokens" onSave={(defaultContext) => updateSettings({ defaultContext })} /></Row>
        <Row title="Largest context allowed"><NumberField label="Largest context allowed" value={s.maxContext} min={2048} max={1048576} step={1024} unit="tokens" onSave={(maxContext) => updateSettings({ maxContext })} /></Row>
        <Row title="Keep free for Windows and apps" hint="System memory left out of compatibility ratings."><NumberField label="System memory reserve" value={s.ramReserveGb} min={1} max={64} step={0.5} unit="GB" onSave={(ramReserveGb) => updateSettings({ ramReserveGb })} /></Row>
        <Row title="Keep free on the graphics card"><NumberField label="Graphics memory reserve" value={s.vramReserveGb} min={0} max={16} step={0.1} unit="GB" onSave={(vramReserveGb) => updateSettings({ vramReserveGb })} /></Row>
        <Row title="Unload an idle model after" hint="0 keeps it until you unload it."><NumberField label="Unload an idle model after" value={s.keepLoadedMinutes} min={0} max={1440} unit="minutes" onSave={(keepLoadedMinutes) => updateSettings({ keepLoadedMinutes })} /></Row>
      </Group>
      <Group title="Programs that run models">
        <Row title="Set up llama.cpp by itself" hint="It is the program that runs your models. When none is found, Fluffin downloads the official llama.cpp build from GitHub and checks it. Models are never downloaded without asking."><Toggle label="Set up llama.cpp by itself" checked={s.autoSetup} onChange={(autoSetup) => updateSettings({ autoSetup })} /></Row>
        <Row title="Ollama"><TextField label="Ollama address" value={s.ollamaUrl} onSave={(ollamaUrl) => updateSettings({ ollamaUrl })} /></Row>
        <Row title="LM Studio"><TextField label="LM Studio address" value={s.lmstudioUrl} onSave={(lmstudioUrl) => updateSettings({ lmstudioUrl })} /></Row>
        <Row title="llama-server program" hint={s.llamaServerPath ?? "Uses the one Fluffin installed, or one on your PATH."}>{s.llamaServerPath && <Button variant="ghost" onClick={() => updateSettings({ llamaServerPath: null })}>Use default</Button>}<Button onClick={async () => { const p = await attempt(api.pickLlamaServer()); if (p) void updateSettings({ llamaServerPath: p }); }}>Choose file</Button></Row>
        {s.customServers.map((c, i) => <Row key={c.id} title="OpenAI-compatible server" hint={/\/\/(localhost|127\.|\[::1\])/.test(c.url) ? undefined : "Not on this computer. Messages to its models are sent to that address."}><TextField label="Server name" value={c.name} onSave={(name) => setServer(i, { name })} /><TextField label="Server address" value={c.url} onSave={(url) => setServer(i, { url })} /><IconButton label={`Remove ${c.name}`} onClick={() => updateSettings({ customServers: s.customServers.filter((_, n) => n !== i) })}><Trash2 size={15} /></IconButton></Row>)}
        <Row title="Another local server" hint="Any program that offers the OpenAI chat interface."><Button onClick={() => updateSettings({ customServers: [...s.customServers, { id: "", name: "My server", url: "http://127.0.0.1:8080" }] })}><Plus size={14} />Add server</Button></Row>
      </Group>
    </>
  );
}
function Privacy({ s, info }: { s: S; info: AppInfo | null }) {
  const [wipe, setWipe] = useState(false);
  const [old, setOld] = useState(0);
  const [exit, setExit] = useState(false);
  const [seen, setSeen] = useState<Contact[]>([]);
  const look = () => void api.contacts().then(setSeen, () => {});
  useEffect(() => { look(); const t = setInterval(look, 4000); return () => clearInterval(t); }, []);
  const out = async (f: "json" | "markdown") => { const p = await attempt(api.exportConversations(null, f)); if (p) toast(`Saved to ${p}`, "good"); };
  return (
    <>
      <p className="max-w-xl text-lg text-muted">Models here run on this computer. Their makers never see what you write, whoever they are: a model file cannot send anything by itself.</p>
      <Group title="On the internet">
        <Row title="Local-only mode" hint="Blocks every internet request from Fluffin: catalogue, downloads and update checks. Extensions that can go online are off too. Installed models keep working."><Toggle label="Local-only mode" checked={s.localOnly} onChange={(localOnly) => updateSettings({ localOnly })} /></Row>
        <Row title="Web search" hint="Adds a globe to the message box. While you have it on, the words of your message go to DuckDuckGo and Wikipedia, and nothing else does."><Toggle label="Web search" checked={s.webSearch} onChange={(webSearch) => updateSettings({ webSearch })} /></Row>
        <Row title="Telemetry" hint="Fluffin contains no telemetry, analytics or crash reporting, so there is nothing to switch off."><span className="text-sm text-muted">None</span></Row>
        <Row title="Send traffic through a proxy" hint="For example Tor or a private proxy. Everything Fluffin downloads or looks up goes through it. If it is not running, requests fail instead of going around it. Extensions and Ollama use their own connection."><TextField label="Proxy" placeholder="socks5h://127.0.0.1:9050" value={s.proxy} onSave={(proxy) => updateSettings({ proxy })} /></Row>
      </Group>
      <Group title="On your screen">
        <Row title="Hide from screenshots and screen sharing" hint="Others see an empty window in calls, recordings and screenshots. Windows 10 version 2004 or newer."><Toggle label="Hide from screenshots and screen sharing" checked={s.hideFromCapture} onChange={(hideFromCapture) => updateSettings({ hideFromCapture })} /></Row>
        <Row title="Blur when you switch to another window"><Toggle label="Blur when you switch to another window" checked={s.blurUnfocused} onChange={(blurUnfocused) => updateSettings({ blurUnfocused })} /></Row>
      </Group>
      <Group title="On this computer">
        <Row title="Delete old conversations" hint="Counted from the last message. Deleted ones cannot be brought back."><Select label="Delete old conversations" className="min-w-44" value={String(s.deleteAfterDays)} options={[["0", "Never"], ["1", "After a day"], ["7", "After a week"], ["30", "After 30 days"], ["90", "After 90 days"]].map(([value, label]) => ({ value: value!, label: label! }))} onChange={(v) => (+v ? setOld(+v) : void updateSettings({ deleteAfterDays: 0 }))} /></Row>
        <Row title="Forget everything on exit" hint="All conversations, everything made in Create and what Pombo remembers are deleted each time Fluffin closes."><Toggle label="Forget everything on exit" checked={s.clearOnExit} onChange={(on) => (on ? setExit(true) : void updateSettings({ clearOnExit: false }))} /></Row>
        <Row title="Clean picture files" hint="Leaves your description and the settings out of the pictures and videos you make."><Toggle label="Clean picture files" checked={s.stripMetadata} onChange={(stripMetadata) => updateSettings({ stripMetadata })} /></Row>
        <Row title="Keep conversations" hint="When off, conversations you start from then on are deleted when Fluffin closes. Earlier ones stay."><Toggle label="Keep conversations" checked={s.saveHistory} onChange={(saveHistory) => updateSettings({ saveHistory })} /></Row>
        <Row title="Export conversations"><Button onClick={() => out("markdown")}>Markdown</Button><Button onClick={() => out("json")}>JSON</Button></Row>
        <Row title="Delete all conversations"><Button variant="danger" onClick={() => setWipe(true)}>Delete all</Button></Row>
        <Row title="Where your data is" hint={<>Conversations, settings and results: {info?.dataFolder}<br />Models: {s.modelsDir}</>}><Button onClick={() => attempt(api.openFolder("data"))}><FolderOpen size={14} />Open</Button></Row>
      </Group>
      <Group title="Contacted since you opened Fluffin">
        {seen.length ? seen.slice(0, 30).map((c, i) => <div key={i} className="flex justify-between gap-6 py-3 text-sm"><span><span className="selectable font-medium">{c.host}</span><span className="block text-muted">{c.why}</span></span><span className="tnum shrink-0 text-right text-muted">{time(c.at)}<span className="block text-faint">{c.times} {c.times === 1 ? "request" : "requests"}</span></span></div>) : <p className="py-4 text-muted">Nothing. Fluffin has not used the internet.</p>}
        {seen.length > 0 && <div className="py-3"><Button onClick={async () => { await attempt(api.forgetContacts()); look(); }}>Clear this list</Button></div>}
      </Group>
      <Confirm open={!!old} title="Delete old conversations by itself?" action="Turn on" danger onClose={() => setOld(0)} onConfirm={() => { void updateSettings({ deleteAfterDays: old }); setOld(0); }}>Conversations without a new message for {old === 1 ? "a day" : `${old} days`} are deleted for good, starting now. Export any you want to keep first.</Confirm>
      <Confirm open={exit} title="Forget everything on exit?" action="Turn on" danger onClose={() => setExit(false)} onConfirm={() => { void updateSettings({ clearOnExit: true }); setExit(false); }}>When you close Fluffin, all conversations, pictures, videos and what Pombo remembers are deleted for good, including the ones you have now. Models and settings stay.</Confirm>
      <Group title="What Fluffin may connect to">{info?.hosts.map(([h, why]) => <div key={h} className="flex justify-between gap-6 py-3 text-sm"><span className="selectable font-medium">{h}</span><span className="text-right text-muted">{why}</span></div>)}</Group>
      <Confirm open={wipe} title="Delete all conversations?" action="Delete all conversations" danger onClose={() => setWipe(false)} onConfirm={async () => { const n = await attempt(api.deleteAllConversations()); setWipe(false); if (n != null) { useStore.setState({ conversationId: null, lastReply: null }); toast(`Deleted ${n} ${n === 1 ? "conversation" : "conversations"}`, "good"); } }}>Every conversation is deleted from this computer. This cannot be undone. Export them first if you may need them.</Confirm>
    </>
  );
}
const count = (n: number, one: string, many: string) => `${n.toLocaleString("en")} ${n === 1 ? one : many}`;
function Backup() {
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState<BackupSummary | null>(null);
  const [mine, setMine] = useState(true);
  const save = async () => { setBusy(true); const p = await attempt(api.saveBackup()); setBusy(false); if (p) toast(`Saved to ${p}`, "good"); };
  const restore = async () => {
    setBusy(true);
    const r = await attempt(api.restoreBackup(mine));
    setBusy(false); setFound(null);
    if (!r) return;
    toast("The backup is in Fluffin now", "good");
    void refreshReminders(); void refreshMemories(); void refreshWorkspaces(); void refreshExtensions();
  };
  return (
    <Group title="Backup">
      <Row title="Save a backup" hint="One file with your chats, workspaces, reminders, skills, settings and what Pombo remembers. It has no password, so keep it where only you can read it. Models, extensions and things made in Create are not in it."><Button busy={busy && !found} onClick={save}>Save backup</Button></Row>
      <Row title="Bring a backup back" hint="Works on another computer too. It adds to what is here, and never deletes or replaces your chats."><Button onClick={async () => { const f = await attempt(api.pickBackup()); if (f) setFound(f); }}>Choose file</Button></Row>
      <Confirm open={!!found} title="Bring this backup back?" action="Bring back" busy={busy} onClose={() => setFound(null)} onConfirm={restore}>
        {found && <>Made {ago(found.createdAt)} with Fluffin {found.version}. It has {[count(found.conversations, "chat", "chats"), count(found.workspaces, "workspace", "workspaces"), count(found.reminders, "reminder", "reminders"), count(found.memories, "thing Pombo remembers", "things Pombo remembers"), count(found.skills, "skill", "skills")].filter((x) => !x.startsWith("0 ")).join(", ") || "only settings"}.
          <label className="mt-5 flex items-center gap-4 text-text"><span className="flex-1">Also use its settings</span><Toggle label="Also use its settings" checked={mine} onChange={setMine} /></label></>}
      </Confirm>
    </Group>
  );
}
function Application({ s, info }: { s: S; info: AppInfo | null }) {
  const up = useStore((x) => x.update);
  const [looked, setLooked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [logs, setLogs] = useState<string[] | null>(null);
  const check = async () => { setBusy(true); const r = await attempt(lookForUpdate()); setBusy(false); setLooked(!!r); if (r?.newer) useStore.setState({ updateOpen: true }); };
  return (
    <>
      <Group title="About">
        <Row title={`Fluffin ${info?.version ?? ""}`} hint={up?.newer ? `Version ${up.latest} is ready.` : looked ? (up?.latest ? "This is the newest version." : "Fluffin's download page is private, so newer versions cannot be seen. Run a newer installer to update.") : "Nothing is installed before you say yes."}>{up?.newer ? <Button variant="primary" onClick={() => useStore.setState({ updateOpen: true })}>See version {up.latest}</Button> : <Button busy={busy} disabled={s.localOnly} onClick={check}>Check for updates</Button>}</Row>
        <Row title="Look for new versions" hint="Once a day, on Fluffin's GitHub page. It only tells you; you decide."><Toggle label="Look for new versions" checked={s.checkUpdates} onChange={(checkUpdates) => updateSettings({ checkUpdates })} /></Row>
      </Group>
      <Backup />
      <Group title="Support">
        <Row title="Diagnostics" hint="Saves versions, hardware, settings and recent logs to a file you choose. Conversations are never included."><Button onClick={async () => { const p = await attempt(api.exportDiagnostics()); if (p) toast(`Saved to ${p}`, "good"); }}>Save report</Button></Row>
        <Row title="Logs"><Button variant="ghost" onClick={() => attempt(api.openFolder("logs"))}>Open folder</Button><Button onClick={async () => setLogs(logs ? null : ((await attempt(api.logs())) ?? null))}>{logs ? "Hide" : "Show recent"}</Button></Row>
        {logs && <pre className="selectable max-h-72 overflow-auto rounded-lg bg-(--code) p-4 font-mono text-xs leading-relaxed text-muted">{logs.length ? logs.join("\n") : "The log is empty."}</pre>}
      </Group>
      <Panel title="Components"><div className="py-4"><Facts rows={[["WebView", info?.webview ?? UNKNOWN], ["Data folder", info?.dataFolder ?? UNKNOWN]]} /></div></Panel>
    </>
  );
}

export function SettingsPage() {
  const tab = useStore((s) => s.settingsTab);
  const s = useStore((x) => x.settings);
  const { hardware: h, scanning } = useStore();
  const [info, setInfo] = useState<AppInfo | null>(null);
  useEffect(() => void api.appInfo().then(setInfo, () => {}), []);
  return (
    <div className="flex h-full">
      <div className="w-60 shrink-0 px-7 pt-8">
      <h1 className="display mb-7 pl-3 text-3xl">Settings</h1>
      <div role="tablist" aria-label="Settings sections" aria-orientation="vertical" className="relative">
        <span aria-hidden className="absolute inset-x-0 top-0 h-10 rounded-lg bg-raised transition-transform duration-420 ease-(--spring)" style={{ transform: `translate3d(0, ${TABS.findIndex(([id]) => id === tab) * 40}px, 0)` }} />
        {TABS.map(([id, l]) => <button key={id} type="button" role="tab" aria-selected={tab === id} onClick={() => useStore.setState({ settingsTab: id })} className={cx("relative block h-10 w-full rounded-lg px-3 text-left transition-colors", tab === id ? "font-medium" : "text-muted hover:text-text")}>{l}</button>)}
      </div>
      </div>
      <div role="tabpanel" className="min-w-0 flex-1 overflow-y-auto px-10 pt-8 pb-24"><div key={tab} className={cx("rise space-y-11", tab === "hardware" ? "max-w-5xl" : "max-w-3xl")}>
        {tab === "appearance" && <Appearance s={s} />}
        {tab === "companion" && <CompanionTab s={s} />}
        {tab === "extensions" && <ExtensionsTab />}
        {tab === "models" && <ModelsTab s={s} />}
        {tab === "performance" && <PerformanceTab s={s} />}
        {tab === "privacy" && <Privacy s={s} info={info} />}
        {tab === "application" && <Application s={s} info={info} />}
        {tab === "hardware" && (scanning ? <ScanProgress /> : h ? <HardwareReport h={h} /> : <Panel><Empty title="Hardware has not been scanned" action={<Button variant="primary" onClick={() => scan()}>Scan this computer</Button>} /></Panel>)}
      </div></div>
    </div>
  );
}
