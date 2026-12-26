// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { act, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { emit, model } from "./fake";
import { nav, start } from "./start";

vi.mock("../../src/lib/chime", () => ({ chime: vi.fn() }));
const conv = { id: "c1", title: "Papers", model: model.reference, params: { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null }, createdAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z", snippet: null, workspace: null };

test("asking in a chat sets a reminder and does not bother the model", async () => {
  const { user, of } = await start({ list_conversations: () => [conv], add_reminder: (a) => ({ id: "r", ringing: false, ...a }) });
  await user.click(nav("Chat"));
  await user.type(await screen.findByRole("textbox", { name: "Message" }), "remind me in 20 minutes to check the oven{Enter}");
  await waitFor(() => expect(of("add_reminder")).toHaveLength(1));
  expect(of("add_reminder")[0]).toMatchObject({ text: "Check the oven", repeat: "never" });
  expect(await screen.findByText(/I will remind you .*Check the oven/)).toBeTruthy();
  expect(of("send_message")).toHaveLength(0);
});

test("a ringing reminder can be finished or put off", async () => {
  let list = [{ id: "r1", text: "Call mom", at: "2026-01-01T18:00:00Z", repeat: "never", ringing: true }];
  const { user, of } = await start({ list_reminders: () => list, delay_reminder: () => null, finish_reminder: () => { list = []; return null; } });
  const card = await screen.findByRole("alertdialog", { name: "Reminder" });
  expect(card.textContent).toContain("Call mom");
  await user.click(screen.getByRole("button", { name: "In 10 minutes" }));
  expect(of("delay_reminder")).toEqual([{ id: "r1", minutes: 10 }]);
  await user.click(screen.getByRole("button", { name: "Done" }));
  await act(async () => emit("reminders:changed", null));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
});
