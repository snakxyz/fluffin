import type { Mouth } from "./face";

/** What is worth saying out loud: no code, tables, links or symbols. */
export function spoken(md: string): string {
  return md
    .replace(/```[\s\S]*?(```|$)/g, " ")
    .replace(/^\s*\|.*\|?\s*$/gm, " ")
    .replace(/\$\$[\s\S]*?(\$\$|$)/g, " ")
    .replace(/!\[[^\]]*\]\([^)]*\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/https?:\/\/\S+/g, " ")
    .replace(/`([^`\n]*)`/g, "$1")
    .replace(/^\s{0,3}(#{1,6}|>|[-*+]|\d+[.)])\s+/gm, "")
    .replace(/^\s*([-*_]\s*){3,}$/gm, " ")
    .replace(/(\*\*|__|\*|~~)/g, "")
    .replace(/\p{Extended_Pictographic}|\uFE0F|\u200D/gu, "")
    .replace(/[ \t]+/g, " ");
}

const SHORT = /(?:\b(?:Mr|Mrs|Ms|Dr|Prof|St|vs|etc|e\.g|i\.e|No|approx)|\b[A-Z])\.$/;
/** Cuts finished sentences off the front of the raw text. `rest` waits for more, unless `end` says none will come. */
export function sentences(text: string, end: boolean): { done: string[]; rest: string } {
  const done: string[] = [];
  let from = 0;
  const re = /[.!?…]+["'”’)\]]*(?=\s)|[。！？]+|\n+/g;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    const s = text.slice(from, m.index + m[0].length).trim();
    if (m[0][0] === "." && SHORT.test(s)) continue;
    // Very short pieces sound chopped alone, so they join the next one.
    if (s.length < 12 && m[0][0] !== "\n") continue;
    if (/[\p{L}\p{N}]/u.test(s)) done.push(s);
    from = m.index + m[0].length;
  }
  const rest = text.slice(from);
  if (!end) return { done, rest };
  if (/[\p{L}\p{N}]/u.test(rest)) done.push(rest.trim());
  return { done, rest: "" };
}
/** The voice reads up to about 280 characters well; longer sentences break at a comma or a space. */
export function split(s: string): string[] {
  const out: string[] = [];
  while (s.length > 280) {
    const cut = Math.max(s.lastIndexOf(", ", 260), s.lastIndexOf("; ", 260), s.lastIndexOf(": ", 260));
    const at = cut > 80 ? cut + 1 : s.lastIndexOf(" ", 260) > 0 ? s.lastIndexOf(" ", 260) : 260;
    out.push(s.slice(0, at).trim());
    s = s.slice(at).trim();
  }
  if (s) out.push(s);
  return out;
}

const COMMON: Record<string, RegExp> = {
  en: /\b(the|and|is|you|to|of|that|it|for|with|are|this|have|what|i)\b/gi,
  es: /\b(el|la|que|los|una|es|por|con|para|está|como|pero|más|del)\b/gi,
  fr: /\b(le|la|les|des|est|une|vous|je|et|pour|dans|que|avec|pas|ce)\b/gi,
  de: /\b(der|die|das|und|ist|ich|nicht|ein|eine|mit|für|sie|auf|zu)\b/gi,
  it: /\b(il|di|che|è|per|una|sono|con|non|della|questo|ciao|gli)\b/gi,
  pt: /\b(o|os|que|não|uma|para|com|você|é|do|da|em|por|isso)\b/gi,
  nl: /\b(de|het|een|en|van|ik|je|niet|dat|voor|met|zijn|op)\b/gi,
  pl: /\b(nie|jest|się|to|na|że|do|jak|tak|dla|czy|w|z)\b/gi,
  tr: /\b(bir|ve|bu|için|çok|ne|ile|da|de|merhaba|değil)\b/gi,
};
/** The language to read in, from the script and the most common words. Null when the voice cannot read it. */
export function language(text: string): string | null {
  const has = (re: RegExp) => (text.match(re)?.length ?? 0) > Math.max(1, text.replace(/\s/g, "").length * 0.2);
  if (has(/[\u3040-\u30ff]/g)) return "ja";
  if (has(/[\uac00-\ud7af]/g)) return "ko";
  if (has(/[\u4e00-\u9fff]/g)) return /[\u3040-\u30ff]/.test(text) ? "ja" : null;
  if (has(/[\u0370-\u03ff\u1f00-\u1fff]/g)) return "el";
  if (has(/[\u0400-\u04ff]/g)) return /[іїєґ]/i.test(text) ? "uk" : "ru";
  if (has(/[\u0600-\u06ff]/g)) return "ar";
  if (has(/[\u0900-\u097f]/g)) return "hi";
  if (has(/[\u0590-\u05ff\u0e00-\u0e7f]/g)) return null;
  let best = "en", most = 0;
  for (const [l, re] of Object.entries(COMMON)) { const n = text.match(re)?.length ?? 0; if (n > most) [best, most] = [l, n]; }
  return best;
}

export const FRAME = 1 / 60;
/**
 * Mouth shapes from the sound itself, one per 1/60 s. Loudness opens the mouth; the balance of low,
 * middle and high frequencies tells "oo" from "ee" and shows teeth for "s".
 */
export function lips(pcm: Float32Array, rate: number): Mouth[] {
  const hop = Math.round(rate * FRAME), n = Math.round(rate * 0.024), out: Mouth[] = [];
  // Energy around these frequencies, by the Goertzel method: cheap, and enough for a cartoon mouth.
  const F = [300, 500, 750, 1000, 1400, 2000, 2600, 3300, 5500, 7500];
  let peak = 1e-4;
  const raw: { e: number; b: number[] }[] = [];
  for (let p = 0; p < pcm.length; p += hop) {
    let e = 0;
    for (let i = 0; i < n; i++) { const v = pcm[p + i - (n >> 1)] ?? 0; e += v * v; }
    e = Math.sqrt(e / n);
    peak = Math.max(peak, e);
    const b = F.map((f) => {
      const k = 2 * Math.cos((2 * Math.PI * f) / rate);
      let a = 0, c = 0;
      for (let i = 0; i < n; i++) { const w = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n), s = (pcm[p + i - (n >> 1)] ?? 0) * w + k * a - c; c = a; a = s; }
      return Math.sqrt(Math.max(0, a * a + c * c - k * a * c)) / n;
    });
    raw.push({ e, b });
  }
  let last: Mouth = { open: 0, wide: 0, round: 0, teeth: 0 };
  for (const { e, b } of raw) {
    const loud = Math.min(1, e / (peak * 0.62)), sum = b.reduce((x, y) => x + y, 1e-6);
    const part = (from: number, to: number) => b.slice(from, to).reduce((x, y) => x + y, 0) / sum;
    const low = part(0, 2), mid = part(2, 5), front = part(5, 8), hiss = part(8, 10);
    const voiced = loud > 0.06 ? 1 : 0, s = hiss > 0.42 ? 1 : 0;
    const want: Mouth = {
      open: voiced * Math.min(1, (0.18 + 0.95 * Math.pow(loud, 0.75)) * (0.55 + mid * 1.1)) * (s ? 0.3 : 1),
      wide: voiced * Math.min(1, front * 3.2 + s * 0.6),
      round: voiced * Math.min(1, Math.max(0, low - 0.42) * 2.4) * (1 - Math.min(1, front * 3)),
      teeth: voiced * Math.min(1, s + front * 1.8),
    };
    // Lips open faster than they close.
    const f = (k: keyof Mouth) => last[k] + (want[k] - last[k]) * (want[k] > last[k] ? 0.62 : 0.4);
    last = { open: f("open"), wide: f("wide"), round: f("round"), teeth: f("teeth") };
    out.push(last);
  }
  return out;
}
