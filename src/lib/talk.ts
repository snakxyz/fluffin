// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { api, errorText } from "./api";
import { openMicrophone, wav, type Microphone } from "./listen";
import { toast, useStore } from "./store";

const SHORTEST = 15, LONGEST = 5500, REST = 120000;
type Hold = { over: boolean; frames: Float32Array[]; mic: Microphone | null };

export function join(frames: Float32Array[]): Float32Array {
  const all = new Float32Array(frames.reduce((n, f) => n + f.length, 0));
  let at = 0;
  for (const f of frames) { all.set(f, at); at += f.length; }
  return all;
}

const fail = (e: unknown) => {
  const name = (e as DOMException)?.name;
  const why = name === "NotAllowedError" ? "The microphone is blocked. Allow it for Fluffin in the Windows privacy settings." : name === "NotFoundError" ? "No microphone was found." : errorText(e);
  toast(why, "bad");
  void api.showEar(`!${why}`).catch(() => {});
  setTimeout(() => void api.showEar(null).catch(() => {}), 3200);
};

export function talkToType(): () => void {
  let hold: Hold | null = null, rest = 0, over = false;
  const down = async () => {
    if (useStore.getState().calling || hold) return;
    clearTimeout(rest);
    const h: Hold = (hold = { over: false, frames: [], mic: null });
    try {
      const status = await api.hearingStatus();
      if (!status.ready) throw new Error("Talk to type needs Pombo's hearing. Get it under Settings, Pombo.");
      void api.startHearing().catch(() => {});
      let told = 0;
      const mic = await openMicrophone((f) => {
        if (h.over) return;
        if (h.frames.length < LONGEST) h.frames.push(f);
        if (performance.now() - told < 50) return;
        told = performance.now();
        let sum = 0;
        for (const v of f) sum += v * v;
        void api.earLevel(Math.min(1, Math.sqrt(sum / f.length) * 7)).catch(() => {});
      });
      if (h.over) return mic.stop();
      h.mic = mic;
      await api.showEar("listening");
      if (h.over) await api.showEar(null);
    } catch (e) {
      h.over = true;
      if (hold === h) hold = null;
      h.mic?.stop();
      fail(e);
    }
  };
  const up = async () => {
    const h = hold;
    if (!h) return;
    hold = null;
    h.over = true;
    h.mic?.stop();
    try {
      if (h.frames.length < SHORTEST) return void (await api.showEar(null));
      await api.showEar("writing");
      const { text } = await api.hear(wav(join(h.frames)));
      await api.showEar(null);
      if (text.trim() && !over) await api.typeText(text);
    } catch (e) {
      fail(e);
    } finally {
      clearTimeout(rest);
      rest = window.setTimeout(() => { if (!hold && !useStore.getState().calling) void api.stopHearing().catch(() => {}); }, REST);
    }
  };
  const off = listen<boolean>("talk:key", ({ payload }) => void (payload ? down() : up()));
  return () => { over = true; clearTimeout(rest); if (hold) { hold.over = true; hold.mic?.stop(); } void off.then((f) => f()); };
}
