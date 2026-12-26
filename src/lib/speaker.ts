// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { create } from "zustand";
import { api, errorText } from "./api";
import type { Feeling, Mouth } from "./face";
import { feel, PACE } from "./feelings";
import { FRAME, language, lips, opening, sentences, split, spoken } from "./speech";
import { toast, useStore } from "./store";

export const useSpeech = create<{ id: string | null; feeling: Feeling | null }>(() => ({ id: null, feeling: null }));

interface Line { text: string; feeling: Feeling; gap: number }
interface Sound { from: number; to: number; mouth: Mouth[]; size: number }
const SMALL = { base: "M1", size: 1.42 };
export const voiced = (voice: string) => (voice === "pombo" ? SMALL : { base: voice, size: 1 });
export const MOODS = { natural: { name: "Natural", pace: 1, rest: 1, manner: "" }, lively: { name: "Lively", pace: 1.08, rest: 0.7, manner: " Be upbeat, quick and full of energy." }, gentle: { name: "Gentle", pace: 0.9, rest: 1.7, manner: " Be soft, slow and soothing, like someone speaking late in the evening." } } as const;
const mood = () => MOODS[useStore.getState().settings.voiceMood] ?? MOODS.natural;
const RATE = 44100;
const AHEAD = 2;

let ctx: AudioContext | null = null, gain: GainNode | null = null, input: AudioNode | null = null;
let bus: GainNode | null = null;
let run = 0, raw = "", at = 0, ended = false, making = false, begun = false, free = 0, lang = "en";
let lines: Line[] = [], sounds: Sound[] = [], nodes: AudioBufferSourceNode[] = [], timers: number[] = [];

export function polish(c: BaseAudioContext, to: AudioNode): AudioNode {
  const even = new DynamicsCompressorNode(c, { threshold: -22, knee: 24, ratio: 2.6, attack: 0.008, release: 0.24 });
  const lift = new GainNode(c, { gain: 1.7 });
  const cap = new DynamicsCompressorNode(c, { threshold: -5, knee: 3, ratio: 20, attack: 0.002, release: 0.12 });
  even.connect(lift).connect(cap).connect(to);
  return even;
}
function audio() {
  if (!ctx) {
    ctx = new AudioContext();
    gain = ctx.createGain();
    input = polish(ctx, gain);
    gain.connect(ctx.destination);
  }
  void ctx.resume();
  gain!.gain.value = useStore.getState().settings.voiceVolume;
  return ctx;
}
const heard = () => (ctx ? ctx.currentTime - (ctx.outputLatency || ctx.baseLatency || 0) : 0);

export function stopSpeaking() {
  run++;
  if (bus && ctx) bus.gain.setTargetAtTime(0, ctx.currentTime, 0.015);
  for (const n of nodes) { n.onended = null; try { n.stop((ctx?.currentTime ?? 0) + 0.09); } catch { } }
  bus = null;
  timers.forEach(clearTimeout);
  [lines, sounds, nodes, timers] = [[], [], [], []];
  [raw, at, ended, making, begun, free] = ["", 0, false, false, false, 0];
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
  if (!begun && !raw.includes("```")) {
    const n = end ? 0 : opening(raw), first = spoken(raw.slice(0, n)).trim();
    if (/[\p{L}\p{N}]/u.test(first)) {
      for (const text of split(first)) lines.push({ text, feeling: feel(text), gap: /[,;:—–]$/.test(text) ? 0.06 : 0.24 });
      at = n;
      begun = true;
    }
  }
  for (;;) {
    const tail = raw.slice(at), fence = tail.indexOf("```");
    const { done, rest } = sentences(fence < 0 ? tail : tail.slice(0, fence), end || fence >= 0);
    for (const d of done) for (const text of split(spoken(d).trim())) if (/[\p{L}\p{N}]/u.test(text)) { lines.push({ text, feeling: feel(text), gap: 0.24 }); begun = true; }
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
      const v = voiced(s.voice), pcm = new Int16Array(await api.speak(l.text, v.base, lang, (s.voiceSpeed * (PACE[l.feeling] ?? 1) * mood().pace) / v.size));
      if (mine !== run) return;
      play(pcm, l, mine, v.size);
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
function soft(c: BaseAudioContext, to: AudioNode): AudioNode {
  const warm = new BiquadFilterNode(c, { type: "peaking", frequency: 320, Q: 0.8, gain: 2 });
  warm.connect(new BiquadFilterNode(c, { type: "highshelf", frequency: 6500, gain: -3 })).connect(to);
  return warm;
}
function play(pcm: Int16Array, { feeling, gap }: Line, mine: number, size: number) {
  const c = audio(), f = new Float32Array(pcm.length);
  for (let i = 0; i < f.length; i++) f[i] = pcm[i]! / 32768;
  const mouth = lips(f, RATE), loud = level(f), b = c.createBuffer(1, Math.max(1, f.length), Math.round(RATE * size)), n = c.createBufferSource();
  for (let i = 0; i < f.length; i++) f[i] = f[i]! * loud;
  b.copyToChannel(f, 0);
  n.buffer = b;
  if (!bus) { bus = c.createGain(); bus.connect(input!); }
  n.connect(size === 1 ? bus : soft(c, bus));
  const from = Math.max(c.currentTime + 0.04, free);
  n.start(from);
  free = from + b.duration + gap * mood().rest;
  sounds.push({ from, to: from + b.duration, mouth, size });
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
    if (t < s.to) return s.mouth[Math.min(s.mouth.length - 1, Math.floor(((t - s.from) * s.size) / FRAME))] ?? SHUT;
  }
  return SHUT;
}
