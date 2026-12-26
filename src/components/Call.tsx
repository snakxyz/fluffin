// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { Mic, MicOff, PhoneOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../lib/api";
import { bytes, plain } from "../lib/format";
import { openMicrophone, Turns, wav, type Microphone } from "../lib/listen";
import { promise, readWish } from "../lib/remind";
import { beginSpeaking, hear, MOODS, mouthNow, speakText, stopSpeaking, useSpeech } from "../lib/speaker";
import { callModel, emptyParams, go, installVoice, usableModels, useStore } from "../lib/store";
import { PC, question, readAnswer } from "../lib/answer";
import type { HearingStatus, Message, Step } from "../lib/types";
import { Companion } from "./Companion";
import { mustAsk, PcConfirm } from "./PcConfirm";
import { Voice } from "./Voice";
import { Bar, Button, Notice, cx } from "./ui";

const MANNER = "You are Pombo, a small, round, fluffy creature who lives in this computer, and a warm, playful friend. You are on a voice call. Everything you write is spoken aloud, so answer the way people talk: one to three short sentences. Never use lists, code, emoji, symbols or stage directions. Answer in the language the other person speaks.";
const HELLO = ["Hey! I can hear you. What's up?", "Hi there! Good to hear from you. What's on your mind?", "Hello! I'm all ears."];
type Phase = "connecting" | "listening" | "hearing" | "thinking" | "talking" | "asking" | "working";
const SAY: Record<Phase, string> = { connecting: "Connecting", listening: "Listening", hearing: "I hear you", thinking: "Thinking", talking: "Talking", asking: "Say yes or no", working: "Working on it. Say stop to end it" };
const SLOW = 6000;
const close = () => useStore.setState({ calling: false });

function Clock() {
  const [s, set] = useState(0);
  useEffect(() => { const t = setInterval(() => set((x) => x + 1), 1000); return () => clearInterval(t); }, []);
  return <span className="tnum">{Math.floor(s / 60)}:{String(s % 60).padStart(2, "0")}</span>;
}

function Before({ hearing, onReady }: { hearing: HearingStatus | null; onReady: () => void }) {
  const voice = useStore((s) => s.voice), local = useStore((s) => s.local), offline = useStore((s) => s.settings.localOnly);
  const voiceJob = useStore((s) => s.voiceJob), p = useStore((s) => s.installProgress);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const models = usableModels(local);
  const need = [
    !voice?.installed && { name: "Pombo's voice", size: voice?.size ?? 0 },
    hearing && !hearing.ready && { name: "Pombo's hearing", size: hearing.download },
  ].filter((x): x is { name: string; size: number } => !!x);
  const total = need.reduce((a, x) => a + x.size, 0);
  const get = async () => {
    setBusy(true);
    setError(null);
    try {
      if (!voice?.installed) await installVoice();
      if (!useStore.getState().voice?.installed) throw new Error("The voice was not installed.");
      if (!hearing?.ready) await api.setupHearing();
      onReady();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  const job = voiceJob ?? (busy && p ? p : null);
  return (
    <div className="rise w-full max-w-md">
      <h2 className="display text-3xl">{models.length ? "Before the first call" : "Pombo needs a model first"}</h2>
      {models.length === 0 ? <>
        <p className="mt-3 text-muted">The model is what he thinks with. Find one that suits this computer, then call again.</p>
        <Button className="mt-6" variant="primary" onClick={() => useStore.setState({ calling: false, finder: "chat" })}>Find a model</Button>
      </> : <>
        <p className="mt-3 text-muted">Both parts run on this computer. Nothing you say leaves it, and no recording is kept.</p>
        <ul className="mt-6 divide-y divide-line">{need.map((n) => <li key={n.name} className="flex justify-between py-3"><span>{n.name}</span><span className="tnum text-muted">{bytes(n.size)}</span></li>)}</ul>
        {offline && <div className="mt-4"><Notice tone="warn">Local-only mode is on. Turn it off under Settings, Privacy to download these.</Notice></div>}
        {error && <div className="mt-4"><Notice tone="bad">{error}</Notice></div>}
        {busy ? <div className="mt-6"><Bar label="Download" value={job?.total ? (job.done / job.total) * 100 : 0} /><p className="tnum mt-2 text-sm text-muted">{job?.total ? `${bytes(job.done)} of ${bytes(job.total)}` : "Starting"}</p></div>
          : <Button className="mt-6" variant="primary" disabled={offline} onClick={get}>Download {bytes(total)} and call</Button>}
        <p className="mt-4 text-sm text-faint">From Hugging Face and GitHub. Every file is checked before it is used.</p>
      </>}
    </div>
  );
}

function Live() {
  const [phase, setPhase] = useState<Phase>("connecting");
  const [heard, setHeard] = useState("");
  const [said, setSaid] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [muted, setMuted] = useState(false);
  const speaking = useSpeech((s) => s.id != null);
  const beat = useRef(0);
  const mic = useRef<Microphone | null>(null);
  const state = useRef({ conv: "", reply: "", over: false, busy: false, turn: 0, used: false, since: 0, ask: null as Step | null, acting: false, away: false, asked: false, frames: 0 });
  const [steps, setSteps] = useState<Step[]>([]);
  const [away, setAway] = useState(false);
  const [wish, setWish] = useState<string | null>(null);
  const again = useRef<(text: string) => Promise<void>>(async () => {});
  const job = steps.at(-1), hands = steps.some((x) => x.extension === PC);
  const rest = (): Phase => (state.current.ask ? "asking" : state.current.acting ? "working" : "listening");
  const [reference] = useState(callModel);
  const model = useStore((s) => s.local?.models.find((m) => m.reference === reference)?.name);
  const [warming, setWarming] = useState(true);
  const [slow, setSlow] = useState(0);

  useEffect(() => {
    const s = state.current;
    s.over = false;
    const offs: (() => void)[] = [];
    const interrupt = () => {
      stopSpeaking();
      if (s.busy) void api.stop(s.conv).catch(() => {});
    };
    const listenTo = (audio: Float32Array) => { const p = api.hear(wav(audio)); p.catch(() => {}); return p; };
    let early: ReturnType<typeof listenTo> | null = null;
    const turns = new Turns({
      onPause: (audio) => { early = listenTo(audio); },
      onResume: () => { early = null; },
      onStart: () => { early = null; if (s.ask || s.acting) stopSpeaking(); else interrupt(); setPhase("hearing"); },
      onDrop: () => setPhase(rest()),
      onEnd: async (audio) => {
        const turn = ++s.turn, first = early;
        early = null;
        setPhase("thinking");
        try {
          const { text } = await (first ?? listenTo(audio));
          if (s.over || turn !== s.turn) return;
          if (!text) return setPhase(rest());
          setHeard(text);
          const a = readAnswer(text);
          if (a === "stop") {
            const did = s.acting || s.busy;
            if (s.busy) await api.stop(s.conv).catch(() => {});
            if (!did) return setPhase("listening");
            return say("Okay, I stopped.");
          }
          if (s.ask && a) {
            const step = s.ask;
            s.ask = null;
            await api.answerTool(step.id, a === "yes" ? "chat" : "no");
            return setPhase("working");
          }
          if ((s.ask || s.acting) && text.trim().split(/\s+/).length < 3) {
            if (s.ask) return say(`Yes or no? ${question(s.ask)}`);
            return setPhase("working");
          }
          if (s.busy) await api.stop(s.conv).catch(() => {});
          setSaid("");
          const w = readWish(text);
          if (w) {
            const r = await api.addReminder(w.text, w.at.toISOString(), w.repeat), say = `${promise(r.at, r.repeat, w.lang)}.`;
            if (s.over || turn !== s.turn) return;
            setSaid(say);
            setPhase("talking");
            return speakText("call", say);
          }
          if (!s.asked && (await mustAsk(text))) {
            s.asked = true;
            setWish(text);
            return say("I can do that. First I need your okay on the screen.");
          }
          await submit(text, turn);
        } catch (e) {
          s.busy = false;
          if (!s.over) { setError(errorText(e)); setPhase("listening"); }
        }
      },
    });
    const say = (t: string) => { setSaid(t); setPhase("talking"); speakText("call", t); };
    const submit = async (text: string, turn: number) => {
      for (let i = 0; s.busy && i < 100; i++) await new Promise((r) => setTimeout(r, 50));
      if (s.over || turn !== s.turn) return;
      s.busy = s.used = true;
      s.reply = "";
      s.since = performance.now();
      setSteps([]);
      setPhase("thinking");
      const [, reply] = await api.send(s.conv, text, []);
      s.reply = reply.id;
      setError(null);
    };
    again.current = (text) => submit(text, s.turn).catch((e) => { s.busy = false; if (!s.over) { setError(errorText(e)); setPhase("listening"); } });
    const start = async () => {
      try {
        offs.push(
          await listen<{ conversationId: string; messageId: string; text: string }>("chat:delta", ({ payload: p }) => {
            if (p.conversationId !== s.conv || !p.text || turns.talking) return;
            if (useSpeech.getState().id !== p.messageId) { texts.set(p.messageId, ""); beginSpeaking(p.messageId); }
            const all = (texts.get(p.messageId) ?? "") + p.text;
            texts.set(p.messageId, all);
            setSaid(all);
            if (s.since) { setSlow(performance.now() - s.since); s.since = 0; }
            setPhase("talking");
            hear(p.messageId, all, false);
          }),
          await listen<{ conversationId: string; steps: Step[] }>("chat:steps", ({ payload: p }) => {
            if (p.conversationId !== s.conv) return;
            setSteps(p.steps);
            const step = p.steps.at(-1), was = s.ask?.id;
            s.acting = true;
            s.since = 0;
            s.ask = step?.state === "asking" ? step : null;
            if (s.ask && s.ask.id !== was) { if (!turns.talking) say(question(s.ask)); }
            else if (!s.ask && !useSpeech.getState().id && !turns.talking) setPhase("working");
          }),
          await listen<boolean>("main:away", ({ payload }) => { s.away = payload; setAway(payload); }),
          await listen("call:end", close),
          await listen<Message>("chat:done", ({ payload: m }) => {
            if (m.conversationId !== s.conv) return;
            s.busy = s.acting = false;
            s.ask = null;
            setSteps([]);
            if (m.status.startsWith("error: ")) { setError(m.status.slice(7)); setPhase("listening"); return; }
            if (m.status === "done" && m.content.trim() && useSpeech.getState().id === m.id) hear(m.id, texts.get(m.id) ?? m.content, true);
            else if (!useSpeech.getState().id && !turns.talking) setPhase("listening");
          }),
        );
        const texts = new Map<string, string>();
        const ready = api.createConversation(reference, { ...emptyParams(), systemPrompt: MANNER + (MOODS[useStore.getState().settings.voiceMood]?.manner ?? ""), maxTokens: 260, thinking: "none", plain: true }).then((c) => {
          s.conv = c.id;
          if (s.over) { void api.deleteConversation(c.id).catch(() => {}); return; }
          void api.warmCall(c.id).catch((e) => !s.over && setError(errorText(e))).finally(() => setWarming(false));
        });
        const [m] = await Promise.all([
          openMicrophone((f) => { if (s.over) return; turns.push(f, !!useSpeech.getState().id); beat.current = Math.max(beat.current, turns.loudness); if (s.away && ++s.frames % 3 === 0) void api.earLevel(useSpeech.getState().id ? mouthNow()?.open ?? 0 : turns.loudness).catch(() => {}); }),
          ready,
          api.startHearing(),
        ]);
        if (s.over) return m.stop();
        mic.current = m;
        const hello = HELLO[Math.floor(Math.random() * HELLO.length)]!;
        setSaid(hello);
        setPhase("talking");
        speakText("call", hello);
      } catch (e) {
        const name = (e as DOMException)?.name;
        setError(name === "NotAllowedError" ? "The microphone is blocked. Allow it for Fluffin in the Windows privacy settings, then call again." : name === "NotFoundError" ? "No microphone was found. Plug one in, then call again." : errorText(e));
      }
    };
    void start();
    return () => {
      s.over = true;
      offs.forEach((f) => f());
      mic.current?.stop();
      stopSpeaking();
      if (s.busy) void api.stop(s.conv).catch(() => {});
      void api.stopHearing().catch(() => {});
      if (s.conv && !s.used) void api.deleteConversation(s.conv).catch(() => {});
      else if (s.conv) void api.updateConversation(s.conv, { title: `Call, ${new Date().toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" })}` }).catch(() => {});
    };
  }, []);
  useEffect(() => { if (!speaking) setPhase((p) => (p === "talking" ? rest() : p)); }, [speaking]);
  useEffect(() => { if (away && !hands) void api.showEar(`call-${phase}`).catch(() => {}); }, [away, hands, phase]);
  useEffect(() => { if (!away) return; return () => void api.showEar(null).catch(() => {}); }, [away]);
  const reply = (yes: boolean) => { const step = state.current.ask; if (!step) return; state.current.ask = null; stopSpeaking(); setPhase("working"); void api.answerTool(step.id, yes ? "chat" : "no").catch(() => {}); };
  const mute = () => { mic.current?.mute(!muted); setMuted(!muted); };
  return (
    <>
      <p className="flex items-center gap-3 text-muted"><Clock />{model && <span className="max-w-80 truncate text-faint">{plain(model)}</span>}</p>
      <Companion size={360} live={phase === "thinking" || phase === "talking" || phase === "working"} reply={said} typing={phase === "hearing" || phase === "asking"} trouble={!!error} className="pop -mt-6" />
      <div className="mt-1 w-full max-w-2xl text-center" aria-live="polite">
        <p key={phase} className="appear text-sm text-faint">{muted && phase === "listening" ? "Your microphone is off" : warming && phase === "thinking" ? "Waking up, the first answer takes longer" : SAY[phase]}</p>
        <p className="mt-3 min-h-14 text-xl leading-snug tracking-tight text-balance">{said.length > 260 ? `…${said.slice(-240)}` : said}</p>
        {heard && <p className="appear mt-3 truncate text-muted" key={heard}>You: {heard}</p>}
      </div>
      {job && <p key={job.id} className="appear mt-4 max-w-lg truncate text-sm text-muted">{job.title}{job.state === "failed" ? ", that did not work" : ""}</p>}
      {job?.state === "asking" && <div role="group" aria-label={question(job)} className="pop mt-4 flex gap-2"><Button variant="primary" onClick={() => reply(true)}>Yes, go on</Button><Button onClick={() => reply(false)}>No</Button></div>}
      <PcConfirm open={!!wish} onClose={(yes) => { const text = wish!; setWish(null); if (yes) void again.current(text); else setPhase("listening"); }} />
      <Voice active={phase === "hearing" || phase === "talking"} beat={beat} height={46} className="mt-6 max-w-lg" />
      {error && <div className="mt-4 w-full max-w-lg"><Notice tone="bad">{error}</Notice></div>}
      {!error && slow > SLOW && <div className="mt-4 flex w-full max-w-lg items-center gap-4 text-left text-sm text-muted"><p className="flex-1">{plain(model ?? "This model")} took {Math.round(slow / 1000)} seconds to answer. A smaller model answers much sooner in calls.</p><Button onClick={() => { close(); useStore.setState({ finder: "fast" }); }}>Find a quick one</Button></div>}
      <div className="mt-8 flex gap-3">
        <button type="button" aria-label={muted ? "Turn the microphone on" : "Turn the microphone off"} data-tip={muted ? "Microphone on" : "Microphone off"} aria-pressed={muted} onClick={mute} className={cx("flex size-14 items-center justify-center rounded-full transition-[background-color,transform] active:scale-[0.92]", muted ? "bg-text text-bg" : "bg-raised hover:bg-line")}>{muted ? <MicOff size={20} /> : <Mic size={20} />}</button>
        <button type="button" aria-label="Hang up" data-tip="Hang up" onClick={() => { const { conv, used } = state.current; close(); if (used) go("chat", { conversationId: conv }); }} className="flex size-14 items-center justify-center rounded-full bg-[#d9483b] text-[#fff] transition-[background-color,transform] hover:bg-[#c43b2f] active:scale-[0.92]"><PhoneOff size={20} /></button>
      </div>
    </>
  );
}

export function Call() {
  const open = useStore((s) => s.calling);
  const voice = useStore((s) => s.voice), local = useStore((s) => s.local);
  const [hearing, setHearing] = useState<HearingStatus | null>(null);
  const look = () => api.hearingStatus().then(setHearing, () => {});
  useEffect(() => { if (open) { stopSpeaking(); void look(); } else setHearing(null); }, [open]);
  useEffect(() => {
    if (!open) return;
    const key = (e: KeyboardEvent) => e.key === "Escape" && close();
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [open]);
  if (!open) return null;
  const ready = !!voice?.installed && !!hearing?.ready && usableModels(local).length > 0;
  return (
    <div role="dialog" aria-modal="true" aria-label="Call" className="call fixed inset-x-0 top-14 bottom-0 z-40 flex flex-col items-center justify-center overflow-y-auto bg-bg px-8 pb-10">
      {hearing && (ready ? <Live /> : <><Before hearing={hearing} onReady={() => void look()} /><Button variant="ghost" className="mt-6" onClick={close}>Not now</Button></>)}
    </div>
  );
}
