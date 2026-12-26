// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
export interface Line { kind: "same" | "gone" | "new"; text: string }
export interface Hunk { at: number; lines: Line[] }
const ROOM = 3, LIMIT = 1_500_000;

export function diff(before: string | null, after: string): { hunks: Hunk[]; added: number; removed: number } {
  const cut = (t: string) => { const l = t.replace(/\r\n/g, "\n").split("\n"); if (l.at(-1) === "") l.pop(); return l; };
  const a = before == null ? [] : cut(before), b = cut(after);
  let from = 0, x = a.length, y = b.length;
  while (from < x && from < y && a[from] === b[from]) from++;
  while (x > from && y > from && a[x - 1] === b[y - 1]) { x--; y--; }
  const n = x - from, m = y - from, mid: Line[] = [];
  if (n * m > LIMIT) {
    for (let i = from; i < x; i++) mid.push({ kind: "gone", text: a[i]! });
    for (let j = from; j < y; j++) mid.push({ kind: "new", text: b[j]! });
  } else {
    const w = m + 1, t = new Uint32Array((n + 1) * w);
    for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) t[i * w + j] = a[from + i] === b[from + j] ? t[(i + 1) * w + j + 1]! + 1 : Math.max(t[(i + 1) * w + j]!, t[i * w + j + 1]!);
    let i = 0, j = 0;
    while (i < n || j < m) {
      if (i < n && j < m && a[from + i] === b[from + j]) { mid.push({ kind: "same", text: a[from + i]! }); i++; j++; }
      else if (i < n && (j === m || t[(i + 1) * w + j]! >= t[i * w + j + 1]!)) mid.push({ kind: "gone", text: a[from + i++]! });
      else mid.push({ kind: "new", text: b[from + j++]! });
    }
  }
  const all: Line[] = [...a.slice(0, from).map((text) => ({ kind: "same" as const, text })), ...mid, ...a.slice(x).map((text) => ({ kind: "same" as const, text }))];
  const hunks: Hunk[] = [];
  let line = 1, last = -Infinity;
  const starts = all.map((l) => { const s = line; if (l.kind !== "gone") line++; return s; });
  all.forEach((l, i) => {
    if (l.kind === "same") return;
    const s = Math.max(0, i - ROOM);
    if (s > last + 1 || !hunks.length) { hunks.push({ at: starts[s]!, lines: all.slice(s, i) }); }
    else hunks.at(-1)!.lines.push(...all.slice(last + 1, i));
    hunks.at(-1)!.lines.push(l);
    last = i;
    const next = all.slice(i + 1, i + 1 + ROOM), stop = next.findIndex((z) => z.kind !== "same"), tail = stop < 0 ? next : next.slice(0, stop);
    hunks.at(-1)!.lines.push(...tail);
    last += tail.length;
  });
  return { hunks, added: all.filter((l) => l.kind === "new").length, removed: all.filter((l) => l.kind === "gone").length };
}
