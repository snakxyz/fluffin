// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { diff } from "../../src/lib/diff";
import type { Step, Workspace } from "../../src/lib/types";
import { message, model } from "./fake";
import { nav, start } from "./start";

const space: Workspace = { id: "w1", name: "My game", folder: "C:\\Users\\t\\game", instructions: "", model: null, createdAt: "2026-01-01T00:00:00Z", missing: false, chats: 1 };
const chat = (p = {}) => ({ id: "c1", title: "Speed", model: model.reference, params: { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null }, createdAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z", snippet: null, workspace: "w1", ...p });

test("a change is shown line by line with a little room around it", () => {
  const old = Array.from({ length: 30 }, (_, i) => `line ${i + 1}`), next = [...old];
  next[9] = "changed";
  next.splice(25, 1);
  const d = diff(old.join("\r\n") + "\r\n", next.join("\n") + "\n");
  expect([d.added, d.removed, d.hunks.map((h) => h.at)]).toEqual([1, 2, [7, 23]]);
  expect(d.hunks[0]!.lines.map((l) => l.kind[0]).join("")).toBe("sssgnsss");
  expect(d.hunks[1]!.lines.map((l) => l.kind[0]).join("")).toBe("sssgsss");
  expect(diff(null, "a\nb\n").hunks[0]!.lines).toEqual([{ kind: "new", text: "a" }, { kind: "new", text: "b" }]);
  expect(diff("a\nb\nc\n", "a\nx\nb\ny\nc\n").hunks).toHaveLength(1);
  expect(diff("a\nb\nc\n", "a\nx\nb\ny\nc\n").hunks[0]!.lines.map((l) => l.text)).toEqual(["a", "x", "b", "y", "c"]);
});

test("a workspace is made from a folder and a chat starts in it", async () => {
  const made: Workspace[] = [];
  const { user, of } = await start({ list_workspaces: () => made, pick_folder: () => space.folder, save_workspace: (a) => { made.push({ ...space, ...a.workspace, id: "w1", chats: 0 }); return made[0]; }, create_conversation: () => chat({ title: "New conversation" }), list_conversations: () => [chat({ title: "New conversation" })] });
  await user.click(nav("Workspaces"));
  await user.click(await screen.findByRole("button", { name: "New workspace" }));
  const save = screen.getByRole("button", { name: "Create workspace" }) as HTMLButtonElement;
  expect(save.disabled).toBe(true);
  await user.click(screen.getByRole("button", { name: "Choose a folder" }));
  await waitFor(() => expect((screen.getByLabelText("Name") as HTMLInputElement).value).toBe("game"));
  await user.click(save);
  await user.click(await screen.findByRole("button", { name: "New chat" }));
  await waitFor(() => expect(of("create_conversation")).toHaveLength(1));
  expect(of("create_conversation")[0]).toMatchObject({ workspace: "w1" });
  expect(await screen.findByText(/Ask about the files in this folder/)).toBeTruthy();
});

test("a saved change can be undone, and one that waits shows exactly what changes", async () => {
  const change = { path: "main.py", before: "speed = 1\n", after: "speed = 2\n", undone: false };
  const step = (p: Partial<Step>): Step => ({ id: "s1", function: "edit_file", extension: "My game", title: "Change a file", args: "{}", reads: false, state: "done", result: "Saved main.py.", at: 0, change, ...p });
  let steps = [step({})], active: string[] = [];
  const { user, of } = await start({ list_workspaces: () => [space], list_conversations: () => [chat()], active_chats: () => active, get_messages: () => [message({ id: "q", content: "Faster" }), message({ id: "a", role: "assistant", content: "Done.", steps })], undo_change: () => [step({ change: { ...change, undone: true } })], answer_tool: () => null });
  await user.click(nav("Chat"));
  await user.click(await screen.findByRole("button", { name: "Change: main.py" }));
  await user.click(await screen.findByRole("button", { name: "Undo this change" }));
  expect(of("undo_change")).toEqual([{ message: "a", step: "s1" }]);
  expect(await screen.findByRole("button", { name: "Change: main.py, undone" })).toBeTruthy();
  steps = [step({ state: "asking", result: null })];
  active = ["c1"];
  await user.click(nav("Home"));
  await user.click(nav("Chat"));
  const ask = await screen.findByRole("group", { name: "Save this change to main.py?" });
  expect(within(ask).getByRole("group", { name: "Change to main.py" }).textContent).toContain("speed = 2");
  await user.click(within(ask).getByRole("button", { name: "Don't save" }));
  expect(of("answer_tool")[0]).toMatchObject({ answer: "no" });
});

test("a workspace whose folder is gone says so and can be pointed at a new place", async () => {
  const { user, of } = await start({ list_workspaces: () => [{ ...space, missing: true }], pick_folder: () => "D:\\game", save_workspace: () => space });
  await user.click(nav("Workspaces"));
  expect(((await screen.findByRole("button", { name: "New chat" })) as HTMLButtonElement).disabled).toBe(true);
  await user.click(screen.getByRole("button", { name: "Choose the folder" }));
  await waitFor(() => expect(of("save_workspace")[0].workspace.folder).toBe("D:\\game"));
});
