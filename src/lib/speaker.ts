import { create } from "zustand";
import { api, errorText } from "./api";
import type { Feeling, Mouth } from "./face";
import { feel, PACE } from "./feelings";
import { FRAME, language, lips, sentences, split, spoken } from "./speech";
import { toast, useStore } from "./store";

export const useSpeech = create<{ id: string | null; feeling: Feeling | null }>(() => ({ id: null, feeling: null }));

interface Line { text: string; feeling: Feeling }
interface Sound { from: number; to: number; mouth: Mouth[] }
const RATE = 44100;
const AHEAD = 2;

let ctx: AudioContext | null = null, gain: GainNode | null = null, input: AudioNode | null = null;
let run = 0, raw = "", at = 0, ended = false, making = false, free = 0, lang = "en";
let lines: Line[] = [], sounds: Sound[] = [], nodes: AudioBufferSourceNode[] = [], timers: number[] = [];

function audio() {
  if (!ctx) {
    ctx = new AudioContext();
    gain = ctx.createGain();
    const even = new DynamicsCompressorNode(ctx, { threshold: -16, knee: 8, ratio: 5, attack: 0.004, release: 0.16 });
    const lift = new GainNode(ctx, { gain: 1.7 });
    const cap = new DynamicsCompressorNode(ctx, { threshold: -2, knee: 0, ratio: 20, attack: 0.001, release: 0.06 });
    even.connect(lift).connect(cap).connect(gain).connect(ctx.destination);
    input = even;
  }
  void ctx.resume();
  gain!.gain.value = useStore.getState().settings.voiceVolume;
  return ctx;
}
const heard = () => (ctx ? ctx.currentTime - (ctx.outputLatency || ctx.baseLatency || 0) : 0);

export function stopSpeaking() {
  run++;
  for (const n of nodes) { n.onended = null; try { n.stop(); } catch { } }
  timers.forEach(clearTimeout);
  [lines, sounds, nodes, timers] = [[], [], [], []];
  [raw, at, ended, making, free] = ["", 0, false, false, 0];
  if (useSpeech.getState().id) useSpeech.setState({ id: null, feeling: null });
}
export function beginSpeaking(id: string) {
  stopSpeaking();
  audio();
  useSpeech.setState({ id });
}
export function hear(id: string, text: string, end: boolean) {
  if (useSpeech.getState().id !== id || ended) return;
  raw = text;
  for (;;) {
    const tail = raw.slice(at), fence = tail.indexOf("```");
    const { done, rest } = sentences(fence < 0 ? tail : tail.slice(0, fence), end || fence >= 0);
    for (const d of done) for (const text of split(spoken(d).trim())) if (/[\p{L}\p{N}]/u.test(text)) lines.push({ text, feeling: feel(text) });
    if (fence < 0) { at = raw.length - rest.length; break; }
    const close = tail.indexOf("```", fence + 3);
    if (close < 0) { at += end ? tail.length : fence; break; }
    at += close + 3;
  }
  ended = end;
  void make();
}
export function speakText(id: string, text: string) {
  beginSpeaking(id);
  hear(id, text, true);
}

async function make() {
  if (making) return;
  making = true;
  const mine = run;
  while (mine === run && lines.length && sounds.filter((s) => s.to > heard()).length <= AHEAD) {
    const l = lines.shift()!, s = useStore.getState().settings;
    const lg = language(l.text);
    if (!lg) { toast("The voice cannot read this language.", "bad"); stopSpeaking(); return; }
    lang = l.text.length > 24 || !/^\p{Script=Latin}/u.test(l.text) ? lg : /^(en|es|fr|de|it|pt|nl|pl|tr)$/.test(lang) ? lang : lg;
    try {
      const pcm = new Int16Array(await api.speak(l.text, s.voice, lang, s.voiceSpeed * (PACE[l.feeling] ?? 1)));
      if (mine !== run) return;
      play(pcm, l.feeling, mine);
    } catch (e) {
      if (mine !== run) return;
      stopSpeaking();
      toast(errorText(e), "bad");
      return;
    }
  }
  if (mine !== run) return;
  making = false;
  finish();
}
export function level(f: Float32Array): number {
  let sum = 0, n = 0;
  for (const x of f) if (Math.abs(x) > 0.01) { sum += x * x; n++; }
  return n ? Math.max(0.5, Math.min(6, 0.16 / Math.sqrt(sum / n))) : 1;
}
function play(pcm: Int16Array, feeling: Feeling, mine: number) {
  const c = audio(), f = new Float32Array(pcm.length);
  for (let i = 0; i < f.length; i++) f[i] = pcm[i]! / 32768;
  const mouth = lips(f, RATE), loud = level(f), b = c.createBuffer(1, Math.max(1, f.length), RATE), n = c.createBufferSource();
  for (let i = 0; i < f.length; i++) f[i] = f[i]! * loud;
  b.copyToChannel(f, 0);
  n.buffer = b;
  n.connect(input!);
  const from = Math.max(c.currentTime + 0.04, free);
  n.start(from);
  free = from + b.duration + 0.14;
  sounds.push({ from, to: from + b.duration, mouth });
  nodes.push(n);
  timers.push(window.setTimeout(() => mine === run && useSpeech.setState({ feeling }), (from - c.currentTime) * 1000));
  n.onended = () => { if (mine !== run) return; nodes = nodes.filter((x) => x !== n); sounds = sounds.filter((x) => x.to > heard()); void make(); };
}
function finish() {
  if (ended && !lines.length && !nodes.length) stopSpeaking();
}
export function setVolume(v: number) { if (gain) gain.gain.value = v; }

const SHUT: Mouth = { open: 0, wide: 0, round: 0, teeth: 0 };
export function mouthNow(): Mouth | null {
  if (!sounds.length) return null;
  const t = heard();
  for (const s of sounds) {
    if (t < s.from) return SHUT;
    if (t < s.to) return s.mouth[Math.min(s.mouth.length - 1, Math.floor((t - s.from) / FRAME))] ?? SHUT;
  }
  return SHUT;
}
