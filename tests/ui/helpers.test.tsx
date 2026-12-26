// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { backend, emit, message, model } from "./fake";
import { nav, start } from "./start";

const conv = { id: "c1", title: "Bridges", model: model.reference, params: { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null }, createdAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z", snippet: null, workspace: null };
const source = { title: "Bridge facts", url: "https://www.bridge.example/facts", text: "Opened in 1932." };

test("web search asks first, is sent only while the globe is on, and shows its sources", async () => {
  const step = { id: "w", function: "web_search", extension: "", title: "Looked it up", args: "{}", reads: true, state: "done" as const, result: null, at: 0, sources: [source] };
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [], open_link: () => null, send_message: () => [message({ id: "u", content: "When did it open?" }), message({ id: "a", role: "assistant", seq: 2, status: "streaming" })] });
  await user.click(nav("Chat"));
  const box = await screen.findByRole("textbox", { name: "Message" });
  await user.click(screen.getByRole("button", { name: "Look it up on the web" }));
  expect(of("set_settings")).toHaveLength(0);
  await user.click(await screen.findByRole("button", { name: "Turn on web search" }));
  await screen.findByRole("button", { name: "Look it up on the web: on" });
  await user.type(box, "When did it open?{Enter}");
  await waitFor(() => expect(of("send_message")[0]?.request.web).toBe(navigator.language));
  await act(async () => emit("chat:done", message({ id: "a", role: "assistant", seq: 2, content: "In 1932.", steps: [step] })));
  await user.click(await screen.findByRole("button", { name: /Bridge facts/ }));
  expect(of("open_link")).toEqual([{ url: source.url }]);
  await user.click(screen.getByRole("button", { name: "Look it up on the web: on" }));
  await user.type(box, "Thanks{Enter}");
  await waitFor(() => expect(of("send_message")).toHaveLength(2));
  expect(of("send_message")[1].request.web).toBeUndefined();
});

test("a photo is read as text when the model cannot see", async () => {
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [], read_document: () => ({ name: "note.png", pages: ["Buy milk"], numbered: false, words: 2, scanned: true }) });
  await user.click(nav("Chat"));
  await screen.findByRole("textbox", { name: "Message" });
  const t = new Event("drop", { bubbles: true, cancelable: true });
  Object.assign(t, { dataTransfer: { files: [new File(["x"], "note.png", { type: "image/png" })] } });
  document.querySelector("[data-drop]")!.dispatchEvent(t);
  expect(await screen.findByText("2 words, text read from a picture")).toBeTruthy();
  expect(of("read_document")).toHaveLength(1);
});

test("what Pombo learns is said at once and can be undone", async () => {
  const { user, of } = await start({ remove_memory: () => null });
  await act(async () => emit("memories:learned", [{ id: "m1", text: "I love chess", createdAt: "" }]));
  await user.click(await screen.findByRole("button", { name: "Undo" }));
  expect(of("remove_memory")).toEqual([{ id: "m1" }]);
});

test("memories can be seen, added and all deleted", async () => {
  let kept = [{ id: "m1", text: "I love chess", createdAt: "" }];
  const { user, of } = await start({ list_memories: () => kept, add_memory: (a) => ({ id: "m2", text: a.text, createdAt: "" }), clear_memories: () => { kept = []; return 1; } });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: "Pombo" }));
  await screen.findByText("I love chess");
  await user.type(screen.getByRole("textbox", { name: "Something to remember" }), "I am a vegetarian{Enter}");
  await waitFor(() => expect(of("add_memory")).toEqual([{ text: "I am a vegetarian" }]));
  await user.click(screen.getByRole("button", { name: "Forget all" }));
  await user.click(screen.getAllByRole("button", { name: "Forget all" }).at(-1)!);
  await waitFor(() => expect(of("clear_memories")).toHaveLength(1));
  await act(async () => emit("memories:changed", null));
  await waitFor(() => expect(screen.queryByText("I love chess")).toBeNull());
});

test("an update is shown, and installed only after a yes", async () => {
  const { user, of } = await start({ check_update: () => ({ current: "1.0.0", latest: "1.2.0", newer: true, url: "https://github.com/x", notes: "Better naps", size: 5e7 }), install_update: () => new Promise(() => {}), cancel_update: () => null });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: "Application" }));
  await user.click(await screen.findByRole("button", { name: "Check for updates" }));
  await screen.findByText("Better naps");
  expect(of("install_update")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: /^Update, / }));
  await waitFor(() => expect(of("install_update")).toHaveLength(1));
  await act(async () => emit("update:progress", { done: 25e6, total: 5e7 }));
  expect(screen.getByRole("progressbar", { name: "Update download" }).getAttribute("aria-valuenow")).toBe("50");
});

test("an unseen download page is not called the newest version", async () => {
  const { user } = await start({ check_update: () => ({ current: "1.0.0", latest: null, newer: false, url: null, notes: "", size: null }) });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: "Application" }));
  await user.click(await screen.findByRole("button", { name: "Check for updates" }));
  await screen.findByText(/cannot be seen/);
  expect(screen.queryByText("This is the newest version.")).toBeNull();
});

test("a backup says what is in it before it is brought back", async () => {
  const { user, of } = await start({ pick_backup: () => ({ version: "1.0.0", createdAt: new Date().toISOString(), conversations: 3, messages: 9, reminders: 1, memories: 0, workspaces: 0, skills: 0 }), restore_backup: () => ({}) });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: "Application" }));
  await user.click(await screen.findByRole("button", { name: "Choose file" }));
  await screen.findByText(/It has 3 chats, 1 reminder\./);
  expect(of("restore_backup")).toHaveLength(0);
  await user.click(screen.getByRole("switch", { name: "Also use its settings" }));
  await user.click(screen.getByRole("button", { name: "Bring back" }));
  await waitFor(() => expect(of("restore_backup")).toEqual([{ settings: false }]));
});

async function little(marked: unknown) {
  const b = backend({ marked_text: () => marked, little_height: () => null, hide_little: () => null, replace_text: () => null, create_conversation: () => ({ ...conv, id: "q1" }), update_conversation: () => conv, send_message: () => [message({}), message({ id: "a", role: "assistant" })] });
  const { Little } = await import("../../src/windows/Little");
  const { bootLittle } = await import("../../src/lib/store");
  await act(() => bootLittle());
  render(<Little />);
  return { ...b, user: userEvent.setup() };
}

test("marked text is fixed, and replaced only on a click", async () => {
  const { user, of } = await little({ text: "I has a dog", problem: null });
  await user.click(await screen.findByRole("button", { name: "Fix" }));
  await waitFor(() => expect(of("send_message")).toHaveLength(1));
  expect(of("send_message")[0].request).toMatchObject({ quoted: true, content: expect.stringContaining("<text>\nI has a dog\n</text>") });
  expect(screen.queryByRole("button", { name: "Replace it" })).toBeNull();
  await act(async () => emit("chat:done", message({ conversationId: "q1", role: "assistant", content: "\"I have a dog\"" })));
  expect(of("replace_text")).toHaveLength(0);
  await user.click(await screen.findByRole("button", { name: "Replace it" }));
  expect(of("replace_text")).toEqual([{ text: "I have a dog" }]);
});

test("an explanation does not offer to replace the text, and nothing marked says so", async () => {
  const { user } = await little({ text: "E = mc2", problem: null });
  await user.click(await screen.findByRole("button", { name: "Explain" }));
  await act(async () => emit("chat:done", message({ conversationId: "q1", role: "assistant", content: "Energy and mass." })));
  await screen.findByText("Energy and mass.");
  expect(screen.queryByRole("button", { name: "Replace it" })).toBeNull();
});
test("with nothing marked he says what to do", async () => {
  await little({ text: "", problem: "No text is marked." });
  expect(await screen.findByText("No text is marked.")).toBeTruthy();
});
