// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import type { Step } from "./types";

export const PC = "Your PC", FILES = "Files and code";
const STOP = /(^|\s)(stop|stopp|halt|cancel|quit|enough|σταμάτα|σταματα|σταμάτησε|σταματησε|στοπ|aufhören|para|detente|arrête|arrete|basta|fermati)(\s|$)/u;
const YES = /^(yes|yeah|yep|yup|sure|ok|okay|alright|fine|go ahead|do it|please do|of course|ναι|εντάξει|ενταξει|οκ|κάντο|καντο|ja|klar|mach|sí|si|claro|vale|oui|d'accord|certo|va bene|sim|tak|evet)(\s|$)/u;
const NO = /^(no|nope|nah|never|don't|do not|όχι|οχι|μη|μην|nein|nicht|non|não|nao|nie|hayır)(\s|$)/u;

export function readAnswer(text: string): "yes" | "no" | "stop" | null {
  const t = text.toLowerCase().replace(/[.,!?;:…"“”]/g, " ").replace(/\s+/g, " ").trim().replace(/^(hey |pombo |um |uh |well )+/, "");
  const n = t.split(" ").length;
  if (n <= 5 && STOP.test(t) && !/(don't|do not|not|never) stop/.test(t)) return "stop";
  if (NO.test(t) && n <= 6) return "no";
  if (YES.test(t) && n <= 6 && !/\b(but|not|don't)\b/.test(t)) return "yes";
  return null;
}

export function question(s: Step): string {
  const cut = (t: string) => (t.length > 120 ? `${t.slice(0, 117)}…` : t);
  if (s.change) return `May I ${s.change.before == null ? "make the file" : "change the file"} ${cut(s.change.path)}?`;
  return `May I ${s.title.charAt(0).toLowerCase()}${cut(s.title.slice(1))}?`;
}
