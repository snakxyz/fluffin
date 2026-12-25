/// <reference types="vite/client" />
import { expect, test } from "vitest";
import build from "../../src-tauri/build.rs?raw";
import main from "../../src-tauri/capabilities/main.json?raw";
import commands from "../../src-tauri/src/commands.rs?raw";
import api from "../../src/lib/api.ts?raw";

const names = (s: string, re: RegExp) => [...s.matchAll(re)].map((m) => m[1]!).sort();

test("every command the interface calls is offered by the app and permitted", () => {
  const handler = /\nexpose!\[([\s\S]*?)\]/.exec(commands)![1]!;
  const offered = names(handler, /(\w+)/g);
  expect(names(build.split("fn main")[0]!, /"(\w+)"/g)).toEqual(offered);
  const allowed = JSON.parse(main).permissions.filter((p: unknown) => typeof p === "string" && p.startsWith("allow-")).map((p: string) => p.slice(6).replaceAll("-", "_"));
  expect(allowed.sort()).toEqual(offered);
  for (const c of names(api, /call<.*?>\("(\w+)"/g)) expect(offered).toContain(c);
});
