// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import { message, model } from "./fake";
import { nav, start } from "./start";

const conv = { id: "c1", title: "Papers", model: model.reference, params: { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null }, createdAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z", snippet: null, workspace: null };
const paper = { name: "harbour.pdf", pages: ["one", "two"], numbered: true, words: 2 };
const drop = (f: File) => { const t = new Event("drop", { bubbles: true, cancelable: true }); Object.assign(t, { dataTransfer: { files: [f] } }); document.querySelector("[data-drop]")!.dispatchEvent(t); };

test("a document is read, shown with its pages, and sent with the question", async () => {
  const { user, of } = await start({
    list_conversations: () => [conv], get_messages: () => [], read_document: () => paper,
    send_message: () => [message({ id: "u", documents: [{ name: "harbour.pdf", pages: 2, words: 2 }], content: "What is it?" }), message({ id: "a", role: "assistant", seq: 2, status: "streaming" })],
  });
  await user.click(nav("Chat"));
  await screen.findByRole("textbox", { name: "Message" });
  drop(new File(["%PDF"], "harbour.pdf", { type: "application/pdf" }));
  expect(await screen.findByText("2 pages")).toBeTruthy();
  await user.type(screen.getByRole("textbox", { name: "Message" }), "What is it?{Enter}");
  await waitFor(() => expect(of("send_message")).toHaveLength(1));
  expect(of("send_message")[0].request.documents).toEqual([paper]);
  expect(await screen.findByRole("article", { name: "You" })).toHaveProperty("innerHTML", expect.stringContaining("harbour.pdf"));
  expect(screen.queryByRole("button", { name: "Remove harbour.pdf" })).toBeNull();
});

test("a file that cannot be read says why and is not attached", async () => {
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [], read_document: () => { throw { kind: "invalid", message: "scan.pdf has no text in it." }; } });
  await user.click(nav("Chat"));
  await screen.findByRole("textbox", { name: "Message" });
  drop(new File(["%PDF"], "scan.pdf", { type: "application/pdf" }));
  expect(await screen.findByText(/has no text in it/)).toBeTruthy();
  expect(of("read_document")).toHaveLength(1);
  expect(screen.queryByRole("button", { name: "Remove scan.pdf" })).toBeNull();
});
