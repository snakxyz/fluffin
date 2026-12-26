// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { emit, message, settings } from "./fake";
import { start } from "./start";

type On = { onStart: () => void; onEnd: (a: Float32Array) => Promise<void> };
const step = (id: string, title: string, state: string, extension = "Your PC") => ({ id, function: "open", extension, title, args: "{}", reads: false, state, result: null, at: 0 });
afterEach(() => { vi.doUnmock("../../src/lib/listen"); vi.doUnmock("../../src/lib/speaker"); });

async function call(usePc: boolean) {
  let on: On | null = null, words = "";
  const said: string[] = [];
  vi.doMock("../../src/lib/listen", async (real) => ({ ...(await real<object>()), openMicrophone: async () => ({ stop() {}, mute() {} }), Turns: class { talking = false; loudness = 0; push() {} constructor(o: On) { on = o; } } }));
  vi.doMock("../../src/lib/speaker", async (real) => ({ ...(await real<object>()), speakText: (_: string, t: string) => { said.push(t); }, beginSpeaking() {}, hear() {}, stopSpeaking() {} }));
  let n = 0;
  const b = await start({
    get_settings: () => ({ ...settings, usePc }), hearing_status: () => ({ ready: true, download: 0 }), voice_status: () => ({ installed: true, supported: true, size: 0, folder: "", license: "" }),
    create_conversation: () => ({ id: "call", title: "Call", model: null, params: {}, createdAt: "", updatedAt: "" }), warm_call: () => null, start_hearing: () => null, stop_hearing: () => null, hear: () => ({ text: words, language: "en" }),
    send_message: () => [message({ id: `u${++n}`, conversationId: "call" }), message({ id: `r${n}`, conversationId: "call", role: "assistant", status: "streaming" })],
    answer_tool: () => null, stop_generation: () => null, show_ear: () => null, needs_pc: () => true, update_conversation: () => null, delete_conversation: () => null, ear_level: () => null,
  });
  const { useStore } = await import("../../src/lib/store");
  await act(async () => useStore.setState({ calling: true }));
  await waitFor(() => expect(said).toHaveLength(1));
  return { ...b, said, useStore, speak: (t: string) => act(async () => { words = t; on!.onStart(); await on!.onEnd(new Float32Array(10)); }) };
}

test("in a call he asks aloud, and a spoken yes, no or stop is obeyed", async () => {
  const { of, said, speak } = await call(true);
  await speak("Open Notepad and write a list");
  expect(of("send_message")).toHaveLength(1);
  await act(async () => emit("chat:steps", { conversationId: "call", messageId: "r1", steps: [step("s1", "Open Notepad", "asking")] }));
  expect(said.at(-1)).toBe("May I open Notepad?");
  await speak("Hmm");
  expect(of("answer_tool")).toHaveLength(0);
  expect(said.at(-1)).toContain("Yes or no?");
  await speak("Yes, go ahead.");
  expect(of("answer_tool")).toEqual([{ step: "s1", answer: "chat" }]);
  await act(async () => emit("chat:steps", { conversationId: "call", messageId: "r1", steps: [step("s1", "Open Notepad", "running")] }));
  await speak("Thank you.");
  expect(of("stop_generation")).toHaveLength(0);
  expect(of("send_message")).toHaveLength(1);
  await speak("Stop!");
  expect(of("stop_generation")).toHaveLength(1);
  expect(said.at(-1)).toBe("Okay, I stopped.");
  await act(async () => emit("chat:done", message({ id: "r1", conversationId: "call", role: "assistant", status: "stopped" })));
  await speak("Write a file");
  await act(async () => emit("chat:steps", { conversationId: "call", messageId: "r2", steps: [{ ...step("s2", "Write a file", "asking", "Files and code"), change: { path: "a/b.py", before: null, after: "x", undone: false } }] }));
  expect(said.at(-1)).toBe("May I make the file a/b.py?");
  await speak("No.");
  expect(of("answer_tool").at(-1)).toEqual({ step: "s2", answer: "no" });
});

test("the call goes on in the bar while Fluffin is away, and can be ended there", async () => {
  const { of, speak, useStore } = await call(true);
  await act(async () => emit("main:away", true));
  expect(of("show_ear").at(-1).state).toMatch(/^call-/);
  await speak("Open Notepad");
  await act(async () => emit("chat:steps", { conversationId: "call", messageId: "r1", steps: [step("s1", "Open Notepad", "running")] }));
  const shown = of("show_ear").length;
  await speak("Thanks");
  expect(of("show_ear")).toHaveLength(shown);
  await act(async () => emit("chat:done", message({ id: "r1", conversationId: "call", role: "assistant" })));
  await waitFor(() => expect(of("show_ear").length).toBeGreaterThan(shown));
  await act(async () => emit("main:away", false));
  expect(of("show_ear").at(-1).state).toBeNull();
  await act(async () => emit("call:end", null));
  expect(useStore.getState().calling).toBe(false);
});

test("without permission he asks on the screen before anything is sent", async () => {
  const { of, said, speak, user } = await call(false);
  await speak("Open Notepad");
  expect(said.at(-1)).toContain("okay on the screen");
  expect(of("send_message")).toHaveLength(0);
  await user.click(within(await screen.findByRole("dialog", { name: "Let Pombo use your PC?" })).getByRole("button", { name: "Turn on" }));
  await waitFor(() => expect(of("send_message")).toHaveLength(1));
});
