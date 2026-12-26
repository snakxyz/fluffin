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
