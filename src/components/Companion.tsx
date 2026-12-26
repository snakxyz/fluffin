// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { api } from "../lib/api";
import type { Feeling } from "../lib/face";
import { feel } from "../lib/feelings";
import { bytes } from "../lib/format";
import { mouthNow, speakText, useSpeech } from "../lib/speaker";
import { attempt, installVoice, useStore } from "../lib/store";
import { Fluff } from "./Fluff";
import { Confirm } from "./ui";

const POKED = ["Hey, that tickles!", "Hello there, friend!", "Boing! Do that again!", "I was just stretching my ears."];
const FADE = 9000, DOZE = 120000;

export function Companion({ size, roam, live = false, reply, trouble, typing, asleep, beat, className }: {
  size: number; roam?: number; live?: boolean; reply?: string; trouble?: boolean; typing?: boolean; asleep?: boolean; beat?: RefObject<number>; className?: string;
}) {
  const speaking = useSpeech((s) => s.id != null);
  const said = useSpeech((s) => s.feeling);
  const playful = useStore((s) => s.settings?.playful ?? true);
  const fur = useStore((s) => s.settings?.fur), hat = useStore((s) => s.settings?.hat);
  const talks = useStore((s) => !!s.voice?.installed);
  const mood = useMemo(() => feel(reply?.trimEnd().split(/(?<=[.!?…])\s+|\n+/).slice(-2).join(" ") ?? ""), [reply]);
  const [fresh, setFresh] = useState(false);
  const [doze, setDoze] = useState(false);
  const was = useRef(live);
  useEffect(() => {
    if (was.current === live) return;
    was.current = live;
    if (live) return setFresh(false);
    setFresh(true);
    const t = setTimeout(() => setFresh(false), FADE);
    return () => clearTimeout(t);
  }, [live]);
  useEffect(() => {
    let t = 0;
    const awake = () => { clearTimeout(t); setDoze(false); t = window.setTimeout(() => setDoze(true), DOZE); };
    awake();
    const on = ["pointermove", "keydown", "wheel"] as const;
    on.forEach((e) => addEventListener(e, awake, { passive: true }));
    return () => { clearTimeout(t); on.forEach((e) => removeEventListener(e, awake)); };
  }, []);
  const feeling: Feeling = asleep ? "sleepy" : trouble ? "worried" : speaking && said ? said : live ? (reply ? mood : "thinking") : fresh ? mood : typing ? "curious" : doze && playful ? "sleepy" : "calm";
  const poke = () => { if (talks && !live && !useSpeech.getState().id) speakText("hello", POKED[Math.floor(Math.random() * POKED.length)]!); };
  return <Fluff playful={playful} size={size} fur={fur} hat={hat} feeling={feeling} beat={beat} mouth={speaking ? mouthNow : undefined} roam={roam} onPoke={poke} className={className} />;
}

export function VoiceDialog() {
  const open = useStore((s) => s.voiceAsk), v = useStore((s) => s.voice);
  const offline = useStore((s) => s.settings?.localOnly);
  const close = () => useStore.setState({ voiceAsk: false });
  if (!v) return null;
  return (
    <Confirm open={open} title="Give Pombo a voice?" action={`Download ${bytes(v.size)}`} onClose={close} onConfirm={() => { close(); if (!offline) void installVoice(); }}>
      {offline ? "Local-only mode is on, so nothing can be downloaded. Turn it off under Settings, Privacy first." : <>
        He reads replies aloud with Supertonic 3, a speech model that runs on this computer. What he says never leaves it.
        <span className="mt-3 block">Downloads {bytes(v.size)} from Hugging Face and Microsoft's GitHub page, and checks every file. Saved in {v.folder}.</span>
        <span className="mt-3 block">The model's OpenRAIL-M licence is free to use but forbids harmful uses, such as pretending to be a real person. <button type="button" className="underline underline-offset-3 hover:text-text" onClick={() => attempt(api.openLink(v.license))}>Read the licence</button></span>
      </>}
    </Confirm>
  );
}
