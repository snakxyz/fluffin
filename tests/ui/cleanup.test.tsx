// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { model } from "./fake";
import { nav, start } from "./start";

const params = { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null };
const chat = (n: number, workspace: string | null = null) => ({ id: `c${n}`, title: `Chat ${n}`, model: model.reference, params, createdAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z", snippet: null, workspace });

test("deleting all chats asks first, really deletes, and empties the list", async () => {
  let rows = [chat(1), chat(2)];
  const { user, of } = await start({ list_conversations: () => rows, delete_all_conversations: () => { const n = rows.length; rows = []; return n; } });
  await user.click(nav("Chat"));
  await screen.findByText("Chat 1");
  await user.click(screen.getByRole("button", { name: "Delete all chats" }));
  let d = await screen.findByRole("dialog", { name: "Delete all chats?" });
  await user.click(within(d).getByRole("button", { name: "Cancel" }));
  expect(of("delete_all_conversations")).toHaveLength(0);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await user.click(screen.getByRole("button", { name: "Delete all chats" }));
  d = await screen.findByRole("dialog", { name: "Delete all chats?" });
  await user.click(within(d).getByRole("button", { name: "Delete all chats" }));
  await waitFor(() => expect(of("delete_all_conversations")).toHaveLength(1));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Chat 1" })).toBeNull());
  await screen.findByText("Conversations appear here.");
  await waitFor(() => expect(screen.queryByRole("button", { name: "Delete all chats" })).toBeNull());
});

test("a failed delete shows no trash can and keeps the chats", async () => {
  const { user } = await start({ list_conversations: () => [chat(1)], delete_all_conversations: () => { throw { kind: "db", message: "The disk is full." }; } });
  await user.click(nav("Chat"));
  await user.click(await screen.findByRole("button", { name: "Delete all chats" }));
  const d = await screen.findByRole("dialog", { name: "Delete all chats?" });
  await user.click(within(d).getByRole("button", { name: "Delete all chats" }));
  await screen.findByText(/The disk is full/);
  expect(document.querySelector(".sweep")).toBeNull();
  expect(screen.getByText("Chat 1")).toBeTruthy();
});

test("deleting one chat removes only that one, and a failed delete gives Pombo nothing", async () => {
  let rows = [chat(1), chat(2)], broken = true;
  const { user, of } = await start({ list_conversations: () => rows, delete_conversation: (a) => { if (broken) throw { kind: "db", message: "The disk is full." }; rows = rows.filter((c) => c.id !== a.id); return null; } });
  const { useStore } = await import("../../src/lib/store");
  const real = Element.prototype.getBoundingClientRect;
  Element.prototype.getBoundingClientRect = () => ({ left: 16, top: 100, right: 240, bottom: 152, width: 224, height: 52, x: 16, y: 100, toJSON: () => ({}) });
  document.documentElement.dataset.animation = "full";
  try {
    await user.click(nav("Chat"));
    const remove = async () => {
      const row = (await screen.findByText("Chat 2")).closest("li")!;
      await user.click(within(row).getByRole("button", { name: "Delete" }));
      await user.click(within(await screen.findByRole("dialog", { name: "Delete this conversation?" })).getByRole("button", { name: "Delete conversation" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    };
    await remove();
    expect(useStore.getState().snack).toBeNull();
    broken = false;
    await remove();
    expect(of("delete_conversation").map((a) => a.id)).toEqual(["c2", "c2"]);
    expect(screen.getByText("Chat 1")).toBeTruthy();
    await waitFor(() => expect(useStore.getState().snack).toBeNull(), { timeout: 5000 });
  } finally { Element.prototype.getBoundingClientRect = real; }
});
