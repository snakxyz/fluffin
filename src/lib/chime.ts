// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
export function chime(volume: number) {
  const c = new AudioContext(), out = new GainNode(c, { gain: 0.22 * volume });
  out.connect(c.destination);
  [[659.25, 0], [880, 0.16], [1318.5, 0.32]].forEach(([f, t]) => {
    const o = new OscillatorNode(c, { frequency: f }), g = new GainNode(c, { gain: 0 }), at = c.currentTime + 0.03 + t!;
    g.gain.setValueAtTime(0, at);
    g.gain.linearRampToValueAtTime(1, at + 0.012);
    g.gain.exponentialRampToValueAtTime(0.0008, at + 0.85);
    o.connect(g).connect(out);
    o.start(at);
    o.stop(at + 0.9);
  });
  setTimeout(() => void c.close(), 1600);
}
