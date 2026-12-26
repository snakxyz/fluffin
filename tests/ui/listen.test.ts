// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { expect, test, vi } from "vitest";
import { Turns, wav } from "../../src/lib/listen";

const frame = (v: number) => Float32Array.from({ length: 320 }, (_, i) => Math.sin(i) * v);
const feed = (t: Turns, v: number, n: number, wary = false) => { for (let i = 0; i < n; i++) t.push(frame(v), wary); };
const make = () => { const on = { onStart: vi.fn(), onEnd: vi.fn(), onDrop: vi.fn() }; return { on, t: new Turns(on) }; };

test("a sentence is cut out with a little room around it", () => {
  const { on, t } = make();
  feed(t, 0.001, 60); feed(t, 0.2, 50); feed(t, 0.001, 20);
  expect(on.onStart).toHaveBeenCalledTimes(1);
  expect(on.onEnd).not.toHaveBeenCalled();
  feed(t, 0.001, 30);
  expect(on.onEnd).toHaveBeenCalledTimes(1);
  const secs = (on.onEnd.mock.calls[0]![0] as Float32Array).length / 16000;
  expect(secs).toBeGreaterThan(1);
  expect(secs).toBeLessThan(1.7);
});
test("silence, a hum and a click are not speech", () => {
  const { on, t } = make();
  feed(t, 0.001, 100); feed(t, 0.3, 2); feed(t, 0.001, 60);
  expect(on.onStart).not.toHaveBeenCalled();
  feed(t, 0.2, 7); feed(t, 0.001, 60);
  expect(on.onEnd).not.toHaveBeenCalled();
  expect(on.onDrop).toHaveBeenCalledTimes(1);
});
test("while he talks, his own quiet echo does not count as an interruption", () => {
  const { on, t } = make();
  feed(t, 0.001, 60); feed(t, 0.025, 60, true);
  expect(on.onStart).not.toHaveBeenCalled();
  feed(t, 0.25, 12, true);
  expect(on.onStart).toHaveBeenCalledTimes(1);
});
test("the recording is a plain 16 kHz wave file", () => {
  const b = wav(Float32Array.from([0, 1, -1])), v = new DataView(b.buffer);
  expect(new TextDecoder().decode(b.slice(0, 4))).toBe("RIFF");
  expect([v.getUint32(24, true), v.getUint32(40, true), v.getInt16(46, true)]).toEqual([16000, 6, 32767]);
});
test("a short pause lets him start listening early, and going on cancels that", () => {
  const on = { onStart: vi.fn(), onEnd: vi.fn(), onDrop: vi.fn(), onPause: vi.fn(), onResume: vi.fn() }, t = new Turns(on);
  feed(t, 0.001, 60); feed(t, 0.2, 40); feed(t, 0.001, 14);
  expect(on.onPause).toHaveBeenCalledTimes(1);
  feed(t, 0.2, 10);
  expect(on.onResume).toHaveBeenCalledTimes(1);
  feed(t, 0.001, 30);
  expect([on.onPause.mock.calls.length, on.onEnd.mock.calls.length]).toEqual([2, 1]);
  expect(on.onEnd.mock.calls[0]![0].length).toBeLessThanOrEqual(on.onPause.mock.calls[1]![0].length);
});
