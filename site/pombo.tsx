// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useRef, useState } from "react";
import { Fluff } from "../src/components/Fluff";
import type { Feeling, Mouth } from "../src/lib/face";
import { loop, still } from "../src/lib/paint";
import { useStore } from "./store";

const jaw: Mouth = { open: 0, wide: 0, round: 0, teeth: 0 };
let level: (() => number) | null = null;
let song: { audio: HTMLAudioElement; sound: AudioContext; ears: AnalyserNode } | null = null;

const mouth = () => {
  if (!useStore.getState().speaking) return null;
  const t = performance.now() / 1000;
  const loud = level ? level() : Math.max(0, 0.45 + 0.4 * Math.sin(t * 13) + 0.25 * Math.sin(t * 7.3));
  jaw.open = Math.min(1, loud);
  jaw.wide = 0.45 + 0.4 * Math.sin(t * 5.1);
  jaw.round = 0.3 + 0.3 * Math.sin(t * 3.7);
  jaw.teeth = 0.2;
  return jaw;
};

export async function sayHello() {
  if (!song) {
    const audio = new Audio("./pombo.mp3"), sound = new AudioContext(), ears = sound.createAnalyser();
    ears.fftSize = 512;
    sound.createMediaElementSource(audio).connect(ears).connect(sound.destination);
    song = { audio, sound, ears };
  }
  const { audio, sound, ears } = song, wave = new Float32Array(ears.fftSize);
  const quiet = () => { level = null; useStore.setState({ speaking: false, feeling: null }); };
  audio.onended = audio.onpause = quiet;
  if (!audio.paused) { audio.pause(); return; }
  audio.currentTime = 0;
  try {
    await sound.resume();
    await audio.play();
  } catch { quiet(); return; }
  level = () => { ears.getFloatTimeDomainData(wave); return Math.sqrt(wave.reduce((a, v) => a + v * v, 0) / wave.length) * 6; };
  useStore.setState({ speaking: true, feeling: "happy" });
}

interface Perch { x: number; y: number; size: number }
const where = (el: HTMLElement): Perch => { const r = el.getBoundingClientRect(); return { x: r.left + scrollX, y: r.top + scrollY, size: r.width }; };

export function Traveller({ onSection }: { onSection: (el: HTMLElement) => void }) {
  const wrap = useRef<HTMLDivElement>(null);
  const { fur, hat } = useStore((s) => s.settings);
  const own = useStore((s) => s.feeling), eating = useStore((s) => !!s.snack);
  const [base, setBase] = useState<Feeling>("happy");
  const [leaping, setLeaping] = useState(false);
  const [size] = useState(() => (innerWidth < 720 ? 300 : 460));

  useEffect(() => {
    let perch: HTMLElement | null = null, from: Perch | null = null, t = 1;
    const put = (p: Perch, lift = 0) => { wrap.current!.style.transform = `translate3d(${p.x}px, ${p.y - lift}px, 0) scale(${p.size / size})`; };
    const now: Perch = { x: 0, y: 0, size };
    const l = loop((dt) => {
      if (!perch) return false;
      const goal = where(perch);
      t = Math.min(1, t + dt / 860);
      const k = t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2, a = from ?? goal;
      now.x = a.x + (goal.x - a.x) * k; now.y = a.y + (goal.y - a.y) * k; now.size = a.size + (goal.size - a.size) * k;
      put(now, Math.sin(k * Math.PI) * Math.min(130, Math.abs(goal.x - a.x) * 0.22));
      if (t === 1) setLeaping(false);
      return t < 1;
    });
    const choose = () => {
      const line = innerHeight * 0.55;
      const all = [...document.querySelectorAll<HTMLElement>("section[data-room]")];
      const room = all.findLast((s) => s.getBoundingClientRect().top <= line) ?? all[0]!;
      const next = room.querySelector<HTMLElement>("[data-perch]");
      if (!next || next === perch) return;
      const first = !perch;
      perch = next;
      onSection(room);
      setBase((room.dataset.feel as Feeling) ?? "calm");
      if (first || still()) { t = 1; Object.assign(now, where(next)); put(now); return; }
      from = { ...now }; t = 0;
      setLeaping(true);
      l.wake();
    };
    const settle = () => { choose(); if (perch && t === 1) { Object.assign(now, where(perch)); put(now); } };
    settle();
    addEventListener("scroll", choose, { passive: true });
    const ro = new ResizeObserver(settle);
    ro.observe(document.body);
    for (const p of document.querySelectorAll("[data-perch]")) ro.observe(p.parentElement!);
    void document.fonts.ready.then(settle);
    return () => { l.stop(); ro.disconnect(); removeEventListener("scroll", choose); };
  }, [size]);

  return (
    <div ref={wrap} aria-hidden className="traveller" style={{ width: size, height: size }}>
      <div className="traveller-in" data-away={eating}>
        <Fluff size={size} fur={fur} hat={hat} playful mouth={mouth} feeling={leaping ? "excited" : own ?? base} />
      </div>
    </div>
  );
}
