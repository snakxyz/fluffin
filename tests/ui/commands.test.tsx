// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
/// <reference types="vite/client" />
import { expect, test } from "vitest";
import build from "../../src-tauri/build.rs?raw";
import main from "../../src-tauri/capabilities/main.json?raw";
import pombo from "../../src-tauri/capabilities/pombo.json?raw";
import ear from "../../src-tauri/capabilities/ear.json?raw";
import commands from "../../src-tauri/src/commands.rs?raw";
import api from "../../src/lib/api.ts?raw";

const names = (s: string, re: RegExp) => [...s.matchAll(re)].map((m) => m[1]!).sort();

test("every command the interface calls is offered by the app and permitted", () => {
  const handler = /\nexpose!\[([\s\S]*?)\]/.exec(commands)![1]!;
  const offered = names(handler, /(\w+)/g);
  expect(names(build.split("fn main")[0]!, /"(\w+)"/g)).toEqual(offered);
  const allowed = (file: string): string[] => JSON.parse(file).permissions.filter((p: string) => p.startsWith("allow-")).map((p: string) => p.slice(6).replaceAll("-", "_"));
  expect([...new Set([main, pombo, ear].flatMap(allowed))].sort()).toEqual(offered);
  expect(allowed(ear)).toEqual(["get_settings", "ear_state", "ear_shape", "show_ear", "stop_pc", "show_main", "answer_tool", "hang_up"]);
  for (const c of ["type_text", "set_settings", "remove_model", "undo_change"]) expect(allowed(pombo)).not.toContain(c);
  for (const c of names(api, /call<.*?>\("(\w+)"/g)) expect(offered).toContain(c);
});
