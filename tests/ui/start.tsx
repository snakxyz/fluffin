// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, vi } from "vitest";
import { backend } from "./fake";

export async function start(over: Parameters<typeof backend>[0] = {}) {
  const b = backend(over);
  const { App } = await import("../../src/App");
  const { boot } = await import("../../src/lib/store");
  render(<App />);
  await act(() => boot());
  return { ...b, user: userEvent.setup() };
}
beforeEach(() => vi.resetModules());
export const nav = (n: string) => within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: n });
