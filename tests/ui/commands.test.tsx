import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

const read = (f: string) => readFileSync(f, "utf8");
const names = (s: string, re: RegExp) => [...s.matchAll(re)].map((m) => m[1]!).sort();

test("every command the interface calls is offered by the app and permitted", () => {
  const handler = /\nexpose!\[([\s\S]*?)\]/.exec(read("src-tauri/src/commands.rs"))![1]!;
  const offered = names(handler, /(\w+)/g);
  expect(names(read("src-tauri/build.rs").split("fn main")[0]!, /"(\w+)"/g)).toEqual(offered);
  const allowed = JSON.parse(read("src-tauri/capabilities/main.json")).permissions.filter((p: unknown) => typeof p === "string" && p.startsWith("allow-")).map((p: string) => p.slice(6).replaceAll("-", "_"));
  expect(allowed.sort()).toEqual(offered);
  for (const c of names(read("src/lib/api.ts"), /call<.*?>\("(\w+)"/g)) expect(offered).toContain(c);
});
