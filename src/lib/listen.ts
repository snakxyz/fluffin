// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
export const HEARING_RATE = 16000;
const FRAME = 320;
const START = 5, WINDOW = 8, PAUSE = 11, HANG = 28, PRE = 18, SHORTEST = 14, LONGEST = 1400;

const rms = (f: Float32Array) => { let s = 0; for (const v of f) s += v * v; return Math.sqrt(s / f.length); };

export interface Turn { onStart: () => void; onEnd: (speech: Float32Array) => void; onDrop: () => void; onPause?: (speech: Float32Array) => void; onResume?: () => void }

export class Turns {
  private noise = 0.004;
  private recent: boolean[] = [];
  private kept: Float32Array[] = [];
  private quiet = 0;
  private loud = 0;
  talking = false;
  loudness = 0;
  constructor(private on: Turn) {}

  push(frame: Float32Array, wary: boolean) {
    const e = rms(frame);
    this.loudness += (Math.min(1, e * 9) - this.loudness) * 0.3;
    const floor = Math.max(0.009, this.noise * 3.2) * (wary ? 2.4 : 1);
    const voice = e > floor;
    if (!voice && !this.talking) this.noise += (Math.min(e, 0.03) - this.noise) * 0.05;
    this.kept.push(frame);
    if (!this.talking) {
      this.recent.push(voice);
      if (this.recent.length > WINDOW) this.recent.shift();
      if (this.kept.length > PRE) this.kept.shift();
      if (this.recent.filter(Boolean).length >= (wary ? WINDOW : START)) {
        this.talking = true;
        this.quiet = 0;
        this.loud = this.recent.filter(Boolean).length;
        this.on.onStart();
      }
      return;
    }
    if (e > floor * 0.7) {
      if (this.quiet >= PAUSE) this.on.onResume?.();
      this.quiet = 0;
    } else this.quiet++;
    if (voice) this.loud++;
    if (this.quiet === PAUSE && this.loud >= SHORTEST) this.on.onPause?.(this.cut());
    if (this.quiet >= HANG || this.kept.length >= LONGEST) {
      const all = this.cut(), enough = this.loud >= SHORTEST;
      this.reset();
      if (!enough) return this.on.onDrop();
      this.on.onEnd(all);
    }
  }
  private cut() {
    const frames = this.kept.slice(0, this.kept.length - Math.max(0, this.quiet - 10)), all = new Float32Array(frames.length * FRAME);
    frames.forEach((f, i) => all.set(f, i * FRAME));
    return all;
  }
  reset() {
    this.talking = false;
    this.kept = [];
    this.recent = [];
    this.quiet = this.loud = 0;
  }
}

export function wav(samples: Float32Array, rate = HEARING_RATE): Uint8Array {
  const out = new DataView(new ArrayBuffer(44 + samples.length * 2));
  const text = (at: number, s: string) => { for (let i = 0; i < s.length; i++) out.setUint8(at + i, s.charCodeAt(i)); };
  text(0, "RIFF"); out.setUint32(4, 36 + samples.length * 2, true); text(8, "WAVEfmt ");
  out.setUint32(16, 16, true); out.setUint16(20, 1, true); out.setUint16(22, 1, true);
  out.setUint32(24, rate, true); out.setUint32(28, rate * 2, true); out.setUint16(32, 2, true); out.setUint16(34, 16, true);
  text(36, "data"); out.setUint32(40, samples.length * 2, true);
  samples.forEach((v, i) => out.setInt16(44 + i * 2, Math.max(-1, Math.min(1, v)) * 32767, true));
  return new Uint8Array(out.buffer);
}

export interface Microphone { stop: () => void; mute: (on: boolean) => void }
export async function openMicrophone(onFrame: (f: Float32Array) => void): Promise<Microphone> {
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } });
  const ctx = new AudioContext({ sampleRate: HEARING_RATE });
  const stop = () => { stream.getTracks().forEach((t) => t.stop()); void ctx.close().catch(() => {}); };
  try {
    await ctx.audioWorklet.addModule("/mic.js");
    const node = new AudioWorkletNode(ctx, "mic", { numberOfOutputs: 0 });
    node.port.onmessage = (e: MessageEvent<Float32Array>) => onFrame(e.data);
    ctx.createMediaStreamSource(stream).connect(node);
    await ctx.resume();
  } catch (e) {
    stop();
    throw e;
  }
  return { stop, mute: (on) => stream.getAudioTracks().forEach((t) => { t.enabled = !on; }) };
}
