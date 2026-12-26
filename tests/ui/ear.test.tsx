import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { backend, emit, message } from "./fake";
import { nav, start } from "./start";

const step = (title: string, state: "running" | "asking" | "done") => ({ id: "s1", function: "click", extension: "Your PC", title, args: "{}", reads: false, state, result: null, at: 0 });

async function bar(over = {}) {
  const b = backend({ ear_state: () => "using", ear_height: () => null, show_ear: () => null, stop_pc: () => null, show_main: () => null, answer_tool: () => null, ...over });
  const { Ear } = await import("../../src/windows/Ear");
  const { bootEar } = await import("../../src/lib/store");
  await act(() => bootEar());
  render(<Ear />);
  return { ...b, user: userEvent.setup() };
}

test("the bar says what he does from its first moment, and its button stops him", async () => {
  const { user, of } = await bar();
  await screen.findByText("Thinking about the next step");
  expect(screen.queryByText("Listening")).toBeNull();
  await act(async () => emit("chat:steps", { steps: [step("Open Google", "running")] }));
  await screen.findByText("Open Google");
  await user.click(screen.getByRole("button", { name: "Stop" }));
  expect(of("stop_pc")).toHaveLength(1);
  await act(async () => emit("ear:state", "stopped"));
  await screen.findByText("Stopped");
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
});

test("the bar asks before a step and shows how it ended", async () => {
  const { user, of } = await bar();
  await act(async () => emit("chat:steps", { steps: [step("Click “Send” in Mail", "asking")] }));
  await screen.findByText("Click “Send” in Mail");
  await user.click(screen.getByRole("button", { name: "Don't allow" }));
  expect(of("answer_tool")).toEqual([{ step: "s1", answer: "no" }]);
  await act(async () => { emit("ear:state", "done"); emit("chat:done", message({ role: "assistant", content: "I did **not** send it.", steps: [step("Click “Send” in Mail", "done")] })); });
  await screen.findByText("I did not send it.");
  await user.click(screen.getByRole("button", { name: "Open Fluffin" }));
  expect(of("show_main")).toHaveLength(1);
});

test("custom instructions are saved only with the button", async () => {
  const { user, of } = await start();
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: "Models" }));
  await user.type(await screen.findByRole("textbox", { name: /Every model reads this first/ }), "Call me Alex.");
  expect(of("set_settings")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(of("set_settings").at(-1).settings.instructions).toBe("Call me Alex."));
});
