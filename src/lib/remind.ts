import type { Repeat } from "./types";
export interface Wish { text: string; at: Date; repeat: Repeat }

const DAYS = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
const UNIT: Record<string, number> = { m: 60, h: 3600, d: 86400, w: 604800, s: 1 };
const WORDS: Record<string, number> = { a: 1, an: 1, one: 1, two: 2, three: 3, four: 4, five: 5, ten: 10, fifteen: 15, twenty: 20, thirty: 30 };
const N = "(\\d+(?:\\.\\d+)?|half an|an?|one|two|three|four|five|ten|fifteen|twenty|thirty)";
const CLOCK = "(\\d{1,2})(?:[:.](\\d{2}))?\\s*(am|pm|a\\.m\\.|p\\.m\\.|o'?clock)?(?![\\d:%]|\\s*(?:minutes?|hours?|days?|euros?|dollars?|people|times))";

export function readWish(said: string, now = new Date()): Wish | null {
  const start = /^\s*(?:(?:hey |hi )?pombo,?\s+)?(?:(?:please|can you|could you)\s+)*remind me\b/i.exec(said);
  if (!start) return null;
  let rest = ` ${said.slice(start[0].length).trim().replace(/[.!?]+$/, "")} `;
  const take = (re: string) => { const m = new RegExp(`\\s${re}(?=[\\s,])`, "i").exec(rest); if (m) rest = `${rest.slice(0, m.index)} ${rest.slice(m.index + m[0].length)}`; return m; };

  let repeat: Repeat = "never", day: number | null = null, offset: number | null = null, at: Date | null = null;
  const each = take(`(?:every|each)\\s+(day|morning|evening|night|week|month|${DAYS.join("|")})`)?.[1]?.toLowerCase();
  const daily = !each && take("daily");
  let part = each && ["morning", "evening", "night"].includes(each) ? each : null;
  if (each || daily) {
    repeat = each === "week" ? "weekly" : each === "month" ? "monthly" : each && DAYS.includes(each) ? "weekly" : "daily";
    if (each && DAYS.includes(each)) day = DAYS.indexOf(each);
  }
  const span = take(`in\\s+${N}\\s*(seconds?|secs?|minutes?|mins?|hours?|hrs?|days?|weeks?|hour)`);
  if (span) {
    const n = /^half/i.test(span[1]!) ? 0.5 : (WORDS[span[1]!.toLowerCase()] ?? +span[1]!), size = UNIT[span[2]![0]!.toLowerCase()]!;
    if (size < 86400) at = new Date(now.getTime() + n * size * 1000);
    else offset = Math.round((n * size) / 86400);
  }
  if (!at) {
    if (offset == null) {
      if (take("(?:the\\s+)?day after tomorrow")) offset = 2;
      else {
        const t = take("(today|tonight|tomorrow)")?.[1]?.toLowerCase();
        if (t) { offset = t === "tomorrow" ? 1 : 0; if (t === "tonight") part = "evening"; }
      }
    }
    if (day == null) { const d = take(`(?:on\\s+|next\\s+|this\\s+)(${DAYS.join("|")})`)?.[1]; if (d) day = DAYS.indexOf(d.toLowerCase()); }
    const p = take("(?:in the|this|at)?\\s*(morning|afternoon|evening|night)")?.[1]?.toLowerCase();
    if (p) part = p;
    const noon = take("at\\s+(noon|midday|midnight)")?.[1]?.toLowerCase();
    const c = noon ? null : take(`(?:at|by)\\s+(?:about\\s+)?${CLOCK}`);
    if (!noon && !c && offset == null && day == null && !part && repeat === "never") return null;
    let h: number, m = 0, sure = true;
    if (noon) h = noon === "midnight" ? 0 : 12;
    else if (c) {
      h = +c[1]!; m = +(c[2] ?? 0);
      const half = c[3]?.[0]?.toLowerCase();
      if (h > 23 || m > 59 || (/[ap]/.test(half ?? "") && (h < 1 || h > 12))) return null;
      if (half === "p") h = (h % 12) + 12;
      else if (half === "a") h %= 12;
      else if (h >= 1 && h <= 12 && !c[1]!.startsWith("0")) {
        sure = false;
        if (part) { h = part === "morning" ? h % 12 : h === 12 ? (part === "night" || part === "evening" ? 0 : 12) : h + 12; sure = true; }
      }
    } else h = part === "evening" ? 19 : part === "night" ? 21 : part === "afternoon" ? 15 : 9;
    const base = new Date(now.getFullYear(), now.getMonth(), now.getDate() + (offset ?? 0));
    if (day != null) base.setDate(base.getDate() + ((day - base.getDay() + 7) % 7));
    const make = (hour: number) => new Date(base.getFullYear(), base.getMonth(), base.getDate(), hour, m);
    const fixed = offset != null || day != null;
    if (sure) at = make(h);
    else {
      const early = h % 12, late = early + 12;
      const good = [early, late].filter((x) => x >= 7 && x <= 22);
      at = fixed && make(good[0] ?? late) > now ? make(good[0] ?? late) : [early, late, early + 24, late + 24].map(make).find((t) => t > now && t.getHours() >= 6) ?? make(early + 24);
    }
    while (at <= now && (!fixed || day != null || repeat !== "never")) at = new Date(at.getFullYear(), at.getMonth(), at.getDate() + (day != null ? 7 : 1), at.getHours(), at.getMinutes());
    if (at <= now) return null;
  }
  const text = rest.replace(/\s+/g, " ").replace(/\s+,/g, ",").trim().replace(/^[,\s]*(?:to|that|about|of)\s+/i, "").replace(/^[,\s]+|[,\s]+$/g, "");
  return { text: text ? text[0]!.toUpperCase() + text.slice(1) : "Something you asked for", at, repeat };
}

export function when(at: Date | string, now = new Date()): string {
  const d = new Date(at), time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const days = Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() - new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) / 86400000);
  const day = days === 0 ? "today" : days === 1 ? "tomorrow" : days === -1 ? "yesterday" : d.toLocaleDateString([], days > 1 && days < 7 ? { weekday: "long" } : { day: "numeric", month: "short", ...(d.getFullYear() !== now.getFullYear() && { year: "numeric" }) });
  return `${day} at ${time}`;
}
