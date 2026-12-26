// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
const NAMES: Record<string, string> = { Control: "Ctrl", Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right" };
export const keyLabel = (k: string) => k.split("+").map((p) => NAMES[p] ?? p.replace(/^(Key|Digit)(?=.)/, "")).join(" + ");

const ALLOWED = /^(Key[A-Z]|Digit\d|F([1-9]|1\d|2[0-4])|Space|Arrow(Up|Down|Left|Right)|Backquote|Minus|Equal|BracketLeft|BracketRight|Backslash|Semicolon|Quote|Comma|Period|Slash|Insert|Home|End|PageUp|PageDown)$/;
export function readKey(e: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string | null {
  if (e.metaKey || !ALLOWED.test(e.code)) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
  if (!mods.length && !/^F\d/.test(e.code)) return null;
  return [...mods, e.code].join("+");
}
