// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { act, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { keyLabel, readKey } from "../../src/lib/keys";
import { emit } from "./fake";
import { nav, start } from "./start";

let speak: ((f: Float32Array) => void) | null = null;
const stopped = vi.fn();
vi.mock("../../src/lib/listen", async (real) => ({ ...(await real<object>()), openMicrophone: async (on: (f: Float32Array) => void) => { speak = on; return { stop: stopped, mute: () => {} }; } }));
const ready = () => ({ ready: true, download: 0 });

test("only combinations that leave normal typing alone are taken", () => {
  const e = (code: string, m = {}) => readKey({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...m });
  expect(e("KeyA")).toBeNull();
  expect(e("ControlLeft", { ctrlKey: true })).toBeNull();
  expect(e("KeyA", { metaKey: true })).toBeNull();
  expect(e("F9")).toBe("F9");
  expect(e("KeyM", { ctrlKey: true, altKey: true })).toBe("Ctrl+Alt+KeyM");
  expect(keyLabel("Ctrl+Alt+KeyM")).toBe("Ctrl + Alt + M");
});

test("talk to type is off at first, and new keys are read from the keyboard", async () => {
  const { user, of } = await start({ key_problems: () => [], hearing_status: ready });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: "Pombo" }));
  await user.click(await screen.findByRole("button", { name: "Talk to type: off, choose keys" }));
  await user.keyboard("{Control>}{Alt>}[KeyD]{/Alt}{/Control}");
  await waitFor(() => expect((of("set_settings").at(-1) as { settings: { talkKey: string } }).settings.talkKey).toBe("Ctrl+Alt+KeyD"));
});

test("the microphone is on only while the key is held, and the words are typed", async () => {
  const { of } = await start({ hearing_status: ready, start_hearing: () => null, stop_hearing: () => null, show_ear: () => null, hear: () => ({ text: "Hello there", language: "en" }), type_text: () => null });
  await act(async () => emit("talk:key", true));
  await waitFor(() => expect(of("show_ear")).toEqual([{ state: "listening" }]));
  for (let i = 0; i < 30; i++) speak!(new Float32Array(320));
  expect(stopped).not.toHaveBeenCalled();
  await act(async () => emit("talk:key", false));
  expect(stopped).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(of("type_text")).toEqual([{ text: "Hello there" }]));
  expect(of("show_ear").at(-1)).toEqual({ state: null });
});

test("a quick tap types nothing", async () => {
  const { of } = await start({ hearing_status: ready, start_hearing: () => null, show_ear: () => null });
  await act(async () => emit("talk:key", true));
  await waitFor(() => expect(of("show_ear")).toHaveLength(1));
  await act(async () => emit("talk:key", false));
  await waitFor(() => expect(of("show_ear")).toHaveLength(2));
  expect(of("hear")).toHaveLength(0);
  expect(of("type_text")).toHaveLength(0);
});
