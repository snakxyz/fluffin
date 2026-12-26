// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import type { Repeat } from "./types";
export type Lang = "en" | "el" | "es" | "fr" | "de" | "it" | "pt";
export interface Wish { text: string; at: Date; repeat: Repeat; lang: Lang }

type Part = "morning" | "noon" | "afternoon" | "evening" | "night";
interface Words {
  start: string;
  days: string[];
  on: string;
  every: string;
  each: [string, "daily" | "weekly" | "monthly" | Part][];
  within: string;
  units: [string, number][];
  half: string;
  numbers: Record<string, number>;
  day: [string, number, Part?][];
  part: [string, Part][];
  exact: [string, number][];
  at: string;
  oclock: string;
  minutes?: [string, number][];
  lead: string;
  drop?: string;
}

const L: Record<Lang, Words> = {
  en: {
    start: "(?:(?:please|can you|could you)\\s+)*remind me",
    days: ["sundays?", "mondays?", "tuesdays?", "wednesdays?", "thursdays?", "fridays?", "saturdays?"],
    on: "(?:on|next|this)\\s+", every: "(?:every|each)\\s+",
    each: [["(?:every|each)\\s+day|daily", "daily"], ["(?:every|each)\\s+morning", "morning"], ["(?:every|each)\\s+evening", "evening"], ["(?:every|each)\\s+night", "night"], ["(?:every|each)\\s+week", "weekly"], ["(?:every|each)\\s+month", "monthly"]],
    within: "in", half: "half an", units: [["sec(?:ond)?s?", 1], ["min(?:ute)?s?", 60], ["(?:hour|hr)s?", 3600], ["days?", 86400], ["weeks?", 604800]],
    numbers: { a: 1, an: 1, one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10, fifteen: 15, twenty: 20, thirty: 30, forty: 40, "forty[- ]five": 45 },
    day: [["(?:the\\s+)?day after tomorrow", 2], ["tomorrow", 1], ["tonight", 0, "evening"], ["today", 0]],
    part: [["(?:(?:in the|this|at)\\s+)?morning", "morning"], ["(?:(?:in the|this|at)\\s+)?afternoon", "afternoon"], ["(?:(?:in the|this|at)\\s+)?evening", "evening"], ["(?:(?:in the|this|at)\\s+)?night", "night"]],
    exact: [["at\\s+(?:noon|midday)", 12], ["at\\s+midnight", 0]],
    at: "(?:at|by)\\s+(?:about\\s+)?", oclock: "o'?clock", lead: "to|that|about|of",
  },
  es: {
    start: "(?:por favor,?\\s+)?(?:recuerdame|recordame|acuerdame|hazme acordar|avisame|(?:me )?puedes recordar(?:me)?)",
    days: ["domingos?", "lunes", "martes", "miercoles", "jueves", "viernes", "sabados?"],
    on: "(?:el|este|el proximo)\\s+", every: "(?:cada|todos los)\\s+",
    each: [["(?:cada dia|todos los dias|diariamente)", "daily"], ["(?:cada manana|todas las mananas)", "morning"], ["(?:cada noche|todas las noches)", "evening"], ["(?:cada semana|todas las semanas)", "weekly"], ["(?:cada mes|todos los meses)", "monthly"]],
    within: "(?:en|dentro de)", half: "media", units: [["segundos?", 1], ["min(?:uto)?s?", 60], ["horas?", 3600], ["dias?", 86400], ["semanas?", 604800]],
    numbers: { una: 1, un: 1, uno: 1, dos: 2, tres: 3, cuatro: 4, cinco: 5, seis: 6, siete: 7, ocho: 8, nueve: 9, diez: 10, quince: 15, veinte: 20, treinta: 30 },
    day: [["pasado manana", 2], ["esta noche", 0, "evening"], ["esta tarde", 0, "afternoon"], ["manana", 1], ["hoy", 0]],
    part: [["(?:por|de|en) la manana", "morning"], ["(?:por|de|en) la tarde", "afternoon"], ["(?:por|de|en) la noche", "evening"]],
    exact: [["al? medio ?dia", 12], ["a (?:la )?media ?noche", 0]],
    at: "(?:a|sobre) las?\\s+", oclock: "en punto|horas|hs?", minutes: [["y media", 30], ["y cuarto", 15], ["menos cuarto", -15]], lead: "que|de",
  },
  fr: {
    start: "(?:s'il te plait,?\\s+)?(?:rappelle[- ]moi|rappelez[- ]moi|fais[- ]moi penser|(?:peux[- ]tu|pouvez[- ]vous|tu peux) me rappeler)",
    days: ["dimanches?", "lundis?", "mardis?", "mercredis?", "jeudis?", "vendredis?", "samedis?"],
    on: "(?:(?:le|ce)\\s+)?", every: "(?:chaque|tous les)\\s+",
    each: [["(?:chaque jour|tous les jours)", "daily"], ["(?:chaque matin|tous les matins)", "morning"], ["(?:chaque soir|tous les soirs)", "evening"], ["(?:chaque semaine|toutes les semaines)", "weekly"], ["(?:chaque mois|tous les mois)", "monthly"]],
    within: "dans", half: "une demi[- ]", units: [["secondes?", 1], ["min(?:ute)?s?", 60], ["heures?", 3600], ["jours?", 86400], ["semaines?", 604800]],
    numbers: { une: 1, un: 1, deux: 2, trois: 3, quatre: 4, cinq: 5, six: 6, sept: 7, huit: 8, neuf: 9, dix: 10, quinze: 15, vingt: 20, trente: 30 },
    day: [["apres[- ]demain", 2], ["demain", 1], ["ce soir", 0, "evening"], ["cet apres[- ]midi", 0, "afternoon"], ["aujourd['’]hui", 0]],
    part: [["(?:(?:du|le|au|ce)\\s+)?matin", "morning"], ["(?:de |dans )?l['’]apres[- ]midi", "afternoon"], ["(?:(?:du|le|au)\\s+)?soir", "evening"]],
    exact: [["a midi", 12], ["a minuit", 0]],
    at: "(?:a|vers)\\s+", oclock: "heures?|h", minutes: [["et demie?", 30], ["et quart", 15], ["moins le quart", -15]], lead: "de|que|d['’]",
  },
  de: {
    start: "(?:bitte\\s+)?(?:erinnere? mich|erinnern sie mich|(?:kannst|konntest) du mich)(?:\\s+bitte)?",
    days: ["sonntags?", "montags?", "dienstags?", "mittwochs?", "donnerstags?", "freitags?", "samstags?|sonnabends?"],
    on: "(?:(?:am|nachsten|diesen|kommenden)\\s+)?", every: "jeden\\s+",
    each: [["(?:jeden tag|taglich)", "daily"], ["jeden morgen", "morning"], ["jeden abend", "evening"], ["(?:jede woche|wochentlich)", "weekly"], ["(?:jeden monat|monatlich)", "monthly"]],
    within: "in", half: "einer halben", units: [["sekunden?", 1], ["min(?:uten?)?", 60], ["stunden?", 3600], ["tag(?:en|e)?", 86400], ["wochen?", 604800]],
    numbers: { einem: 1, einer: 1, eine: 1, ein: 1, zwei: 2, drei: 3, vier: 4, funf: 5, sechs: 6, sieben: 7, acht: 8, neun: 9, zehn: 10, "funfzehn": 15, zwanzig: 20, "dreißig": 30 },
    day: [["ubermorgen", 2], ["morgen fruh", 1, "morning"], ["heute (?:abend|nacht)", 0, "evening"], ["heute morgen", 0, "morning"], ["heute nachmittag", 0, "afternoon"], ["morgen", 1], ["heute", 0]],
    part: [["(?:am (?:morgen|vormittag)|morgens|vormittags|vormittag)", "morning"], ["(?:am )?nachmittags?", "afternoon"], ["(?:am )?abends?", "evening"], ["(?:in der nacht|nachts)", "night"]],
    exact: [["(?:am mittag|mittags|um zwolf uhr mittags)", 12], ["um mitternacht", 0]],
    at: "(?:um|gegen)\\s+", oclock: "uhr", lead: "an|dass|zu", drop: "daran|erinnern",
  },
  it: {
    start: "(?:per favore,?\\s+)?(?:ricordami|mi ricordi|puoi ricordarmi|fammi ricordare|avvisami)",
    days: ["domenica|domeniche", "lunedi", "martedi", "mercoledi", "giovedi", "venerdi", "sabat[oi]"],
    on: "(?:(?:questo|questa|il|la|prossimo)\\s+)?", every: "(?:ogni|tutti i|tutte le)\\s+",
    each: [["(?:ogni giorno|tutti i giorni)", "daily"], ["(?:ogni mattina|tutte le mattine)", "morning"], ["(?:ogni sera|tutte le sere)", "evening"], ["(?:ogni settimana|tutte le settimane)", "weekly"], ["(?:ogni mese|tutti i mesi)", "monthly"]],
    within: "(?:tra|fra|in)", half: "mezz['’]?\\s?", units: [["second[oi]", 1], ["min(?:ut[oi])?", 60], ["or[ae]", 3600], ["giorn[oi]", 86400], ["settiman[ae]", 604800]],
    numbers: { "un['’]?": 1, una: 1, due: 2, tre: 3, quattro: 4, cinque: 5, sei: 6, sette: 7, otto: 8, nove: 9, dieci: 10, quindici: 15, venti: 20, trenta: 30 },
    day: [["dopodomani", 2], ["domattina", 1, "morning"], ["domani", 1], ["(?:stasera|stanotte)", 0, "evening"], ["oggi", 0]],
    part: [["(?:(?:di|del|la|nella) )?mattina", "morning"], ["(?:(?:di|del|il|nel) )?pomeriggio", "afternoon"], ["(?:(?:di|della|la) )?sera", "evening"], ["(?:(?:di|della) )?notte", "night"]],
    exact: [["a mezzogiorno", 12], ["a mezzanotte", 0]],
    at: "(?:alle|all['’]|verso le)\\s*", oclock: "in punto|ore", minutes: [["e mezz[ao]", 30], ["e un quarto", 15], ["meno un quarto", -15]], lead: "di|che|da",
  },
  pt: {
    start: "(?:por favor,?\\s+)?(?:lembr[ae][- ]me|me lembr[ae]|relembra[- ]me|avisa[- ]me|(?:podes|pode) (?:lembrar[- ]me|me lembrar))",
    days: ["domingos?", "segundas?(?:[- ]feiras?)?", "tercas?(?:[- ]feiras?)?", "quartas?(?:[- ]feiras?)?", "quintas?(?:[- ]feiras?)?", "sextas?(?:[- ]feiras?)?", "sabados?"],
    on: "(?:na|no|esta|este|na proxima|no proximo)\\s+", every: "(?:tod[ao]s? (?:[ao]s )?|cada )",
    each: [["(?:todos os dias|todo dia|diariamente)", "daily"], ["(?:todas as manhas|toda manha)", "morning"], ["(?:todas as noites|toda noite)", "evening"], ["(?:todas as semanas|toda semana)", "weekly"], ["(?:todos os meses|todo mes)", "monthly"]],
    within: "(?:em|daqui a|dentro de)", half: "meia", units: [["segundos?", 1], ["min(?:uto)?s?", 60], ["horas?", 3600], ["dias?", 86400], ["semanas?", 604800]],
    numbers: { uma: 1, um: 1, duas: 2, dois: 2, tres: 3, quatro: 4, cinco: 5, seis: 6, sete: 7, oito: 8, nove: 9, dez: 10, quinze: 15, vinte: 20, trinta: 30 },
    day: [["depois de amanha", 2], ["(?:hoje a|esta|logo a) noite", 0, "evening"], ["(?:hoje a|esta) tarde", 0, "afternoon"], ["amanha", 1], ["hoje", 0]],
    part: [["(?:da|de|pela) manha", "morning"], ["(?:da|de|a) tarde", "afternoon"], ["(?:da|de|a) noite", "evening"]],
    exact: [["ao meio[- ]dia", 12], ["a meia[- ]noite", 0]],
    at: "(?:as?|pelas?)\\s+", oclock: "horas?|h", minutes: [["e meia", 30], ["e (?:um )?quarto", 15]], lead: "de|que|para",
  },
  el: {
    start: "(?:σε παρακαλω,?\\s+)?(?:(?:υπεν)?θυμισε μου|θυμησε μου|(?:μπορεις )?να μου (?:υπεν)?θυμισεις)",
    days: ["κυριακ(?:η|ες)", "δευτερ(?:α|ες)", "τριτ(?:η|ες)", "τεταρτ(?:η|ες)", "πεμπτ(?:η|ες)", "παρασκευ(?:η|ες)", "σαββατ(?:ο|α)"],
    on: "(?:την|τη|το|αυτη την|αυτο το|την επομενη)\\s+", every: "καθε\\s+",
    each: [["(?:καθε (?:μερα|ημερα)|καθημερινα)", "daily"], ["καθε πρωι", "morning"], ["καθε απογευμα", "afternoon"], ["καθε βραδυ", "evening"], ["καθε εβδομαδα", "weekly"], ["καθε μηνα", "monthly"]],
    within: "(?:σε|μετα απο)", half: "μιση", units: [["δευτερολεπτ[οα]", 1], ["λεπτ[οα]", 60], ["ωρ(?:α|ες)", 3600], ["(?:η)?μερ(?:α|ες)", 86400], ["ε?βδομαδ(?:α|ες)", 604800]],
    numbers: { ενα: 1, μια: 1, μιας: 1, δυο: 2, τρια: 3, τρεις: 3, τεσσερα: 4, τεσσερις: 4, πεντε: 5, εξι: 6, επτα: 7, εφτα: 7, οκτω: 8, οχτω: 8, εννεα: 9, εννια: 9, δεκα: 10, δεκαπεντε: 15, εικοσι: 20, τριαντα: 30 },
    day: [["μεθαυριο", 2], ["αυριο", 1], ["(?:αποψε|σημερα το βραδυ)", 0, "evening"], ["σημερα", 0]],
    part: [["(?:το )?πρωι", "morning"], ["το μεσημερι", "noon"], ["το απογευμα", "afternoon"], ["(?:το )?βραδυ", "evening"], ["(?:τη )?νυχτα", "night"]],
    exact: [["τα μεσανυχτα", 0]],
    at: "(?:κατα )?(?:στις|στη|στην|τις)\\s+", oclock: "η ωρα|ακριβως", minutes: [["και μιση", 30], ["και τεταρτο", 15], ["παρα τεταρτο", -15]], lead: "για|οτι|πως",
  },
};
const ORDER = Object.keys(L) as Lang[];
const NOTHING: Record<Lang, string> = { en: "Something you asked for", es: "Algo que me pediste", fr: "Ce que tu m'as demandé", de: "Etwas, worum du gebeten hast", it: "Qualcosa che mi hai chiesto", pt: "Algo que me pediste", el: "Κάτι που μου ζήτησες" };
const USUAL: Record<Part, number> = { morning: 9, noon: 12, afternoon: 15, evening: 19, night: 21 };
const BEFORE = "^\\s*(?:(?:(?:hey|hi|hello|hola|oye|salut|hallo|ciao|ola|ei|γεια|ε),?\\s+)?pombo[,!]?\\s+)?";

const bare = (s: string) => [...s].map((c) => { const b = c.normalize("NFD")[0]!; return b.toLowerCase().length === c.length ? b.toLowerCase() : c; }).join("");
export const myLang = (): Lang => { const l = navigator.language.slice(0, 2).toLowerCase(); return l in L ? (l as Lang) : "en"; };

export function readWish(said: string, now = new Date(), open = false): Wish | null {
  const text = said.normalize("NFC").replace(/^[¿¡\s]+/, ""), low = bare(text);
  for (const lang of ORDER) {
    const m = new RegExp(`${BEFORE}(?:${L[lang].start})(?=[\\s,:]|$)`).exec(low);
    if (m) return read(lang, text.slice(m[0].length), now);
  }
  if (open) for (const lang of new Set([myLang(), ...ORDER])) { const w = read(lang, text, now); if (w) return w; }
  return null;
}

function read(lang: Lang, said: string, now: Date): Wish | null {
  const w = L[lang];
  let rest = ` ${said.trim().replace(/[.!?;]+$/, "")} `, low = bare(rest);
  const take = (re: string) => {
    const m = new RegExp(`\\s(?:${re})(?=[\\s,])`).exec(low);
    if (m) { rest = `${rest.slice(0, m.index)} ${rest.slice(m.index + m[0].length)}`; low = bare(rest); }
    return m;
  };
  const one = <V extends unknown[]>(list: [string, ...V][]) => { for (const x of list) if (take(x[0])) return x; return null; };

  let repeat: Repeat = "never", day = -1, offset: number | null = null, part: Part | null = null, at: Date | null = null;
  const each = one(w.each);
  if (each) {
    if (each[1] === "weekly" || each[1] === "monthly") repeat = each[1];
    else { repeat = "daily"; if (each[1] !== "daily") part = each[1]; }
  } else {
    day = w.days.findIndex((d) => take(`${w.every}(?:${d})`));
    if (day >= 0) repeat = "weekly";
  }
  const number = `(\\d+(?:[.,]\\d+)?|${Object.keys(w.numbers).sort((a, b) => b.length - a.length).join("|")})`;
  for (const [unit, size] of w.units) {
    const h = take(`${w.within}\\s+${w.half}\\s*(?:${unit})`), m = h ?? take(`${w.within}\\s+${number}\\s*(?:${unit})`);
    if (!m) continue;
    const n = h ? 0.5 : /^\d/.test(m[1]!) ? +m[1]!.replace(",", ".") : Object.entries(w.numbers).find(([k]) => new RegExp(`^(?:${k})$`).test(m[1]!))![1];
    if (size < 86400) at = new Date(now.getTime() + n * size * 1000);
    else offset = Math.round((n * size) / 86400);
    break;
  }
  if (!at) {
    const p = one(w.part.filter(([re]) => !/^\(\?:\(\?:/.test(re)));
    if (p) part = p[1];
    if (offset == null) { const d = one(w.day); if (d) { offset = d[1]; part ??= d[2] ?? null; } }
    if (!p) { const q = one(w.part); if (q) part = q[1]; }
    if (day < 0) day = w.days.findIndex((d) => take(`${w.on}(?:${d})`));
    const exact = one(w.exact), pointed = "am|pm|a\\.m\\.?|p\\.m\\.?|πμ|μμ|π\\.μ\\.?|μ\\.μ\\.?";
    const half = lang === "de" && !exact ? take("(?:um|gegen)\\s+halb\\s+(\\d{1,2}|eins|zwei|drei|vier|funf|sechs|sieben|acht|neun|zehn|elf|zwolf)") : null;
    const wordy = `(?:\\s+(${(w.minutes ?? []).map(([m]) => m).join("|") || "(?!)"}))?`;
    const c = exact || half ? null : take(`${w.at}(\\d{1,2})(?:[:.](\\d{2})|\\s*(?:h|uhr)\\s*(\\d{2}))?\\s*(${pointed}|${w.oclock})?${wordy}(?:\\s+(${pointed}))?(?![\\d:%]|\\s*(?:${w.units.map(([u]) => u).join("|")}|%|euros?|dollars?|people|times|personas?|personnes|leute|persone|pessoas|ατομα|ευρω)(?=[\\s,]))`);
    if (!exact && !half && !c && offset == null && day < 0 && !part && repeat === "never") return null;
    let h: number, m = 0, sure = true;
    if (exact) h = exact[1];
    else if (c || half) {
      h = half ? (/^\d/.test(half[1]!) ? +half[1]! : ["eins", "zwei", "drei", "vier", "funf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwolf"].indexOf(half[1]!) + 1) : +c![1]!;
      m = +(c?.[2] ?? c?.[3] ?? 0);
      if (h > 23 || m > 59) return null;
      const more = half ? -30 : (w.minutes ?? []).find(([re]) => c![5] && new RegExp(`^(?:${re})$`).test(c![5]))?.[1] ?? 0;
      if (more > 0) m = more;
      if (more < 0) { h = h === 1 ? 12 : h - 1; m = 60 + more; }
      const point = [c?.[4], c?.[6]].find((x) => x && /^(?:[ap]\.?m|[πμ]\.?μ)/.test(x)), late = point && /^[pμ]/.test(point);
      if (point && (h < 1 || h > 12)) return null;
      if (point) h = late ? (h % 12) + 12 : h % 12;
      else if (h >= 1 && h <= 12 && !c?.[1]?.startsWith("0")) {
        sure = !!c?.[4] && lang !== "en" && /^(?:uhr|h|heure)/.test(c[4]);
        if (part) {
          sure = true;
          h = part === "morning" ? h % 12 : part === "noon" ? (h >= 11 ? h : h + 12) : h === 12 ? (part === "afternoon" ? 12 : 0) : part === "night" && h < 5 ? h : h + 12;
        }
      }
    } else h = part ? USUAL[part] : 9;
    const base = new Date(now.getFullYear(), now.getMonth(), now.getDate() + (offset ?? 0));
    if (day >= 0) base.setDate(base.getDate() + ((day - base.getDay() + 7) % 7));
    const make = (hour: number) => new Date(base.getFullYear(), base.getMonth(), base.getDate(), hour, m);
    const fixed = offset != null || day >= 0;
    if (sure) at = make(h);
    else {
      const early = h % 12, late = early + 12;
      const good = [early, late].filter((x) => x >= 7 && x <= 22);
      at = fixed && make(good[0] ?? late) > now ? make(good[0] ?? late) : [early, late, early + 24, late + 24].map(make).find((t) => t > now && t.getHours() >= 6) ?? make(early + 24);
    }
    while (at <= now && (!fixed || day >= 0 || repeat !== "never")) at = new Date(at.getFullYear(), at.getMonth(), at.getDate() + (day >= 0 ? 7 : 1), at.getHours(), at.getMinutes());
    if (at <= now) return null;
  }
  if (w.drop) take(w.drop);
  let text = rest.replace(/\s+/g, " ").replace(/\s+,/g, ",").trim().replace(/^[,\s]+|[,\s]+$/g, "");
  const lead = new RegExp(`^(?:${w.lead.replace("|d['’]", "")})\\s+|^d['’]`).exec(bare(text));
  if (lead && (lang === "fr" || !lead[0].startsWith("d'"))) text = text.slice(lead[0].length);
  return { text: text ? text[0]!.toUpperCase() + text.slice(1) : NOTHING[lang], at, repeat, lang };
}

const AT: Record<Lang, string> = { en: "at", es: "a las", fr: "à", de: "um", it: "alle", pt: "às", el: "στις" };
const EVERY: Record<Lang, Record<Repeat, string>> = {
  en: { never: "", daily: "every day", weekly: "every week", monthly: "every month" },
  es: { never: "", daily: "todos los días", weekly: "cada semana", monthly: "cada mes" },
  fr: { never: "", daily: "tous les jours", weekly: "chaque semaine", monthly: "chaque mois" },
  de: { never: "", daily: "jeden Tag", weekly: "jede Woche", monthly: "jeden Monat" },
  it: { never: "", daily: "ogni giorno", weekly: "ogni settimana", monthly: "ogni mese" },
  pt: { never: "", daily: "todos os dias", weekly: "todas as semanas", monthly: "todos os meses" },
  el: { never: "", daily: "κάθε μέρα", weekly: "κάθε εβδομάδα", monthly: "κάθε μήνα" },
};
const PROMISE: Record<Lang, (w: string) => string> = { en: (w) => `I will remind you ${w}`, es: (w) => `Te lo recordaré ${w}`, fr: (w) => `Je te le rappellerai ${w}`, de: (w) => `Ich erinnere dich ${w}`, it: (w) => `Te lo ricorderò ${w}`, pt: (w) => `Vou lembrar-te ${w}`, el: (w) => `Θα σου το θυμίσω ${w}` };

export function when(at: Date | string, now = new Date(), lang: Lang = "en"): string {
  const d = new Date(at), time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const days = Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() - new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) / 86400000);
  const day = Math.abs(days) < 2 ? new Intl.RelativeTimeFormat(lang, { numeric: "auto" }).format(days, "day") : d.toLocaleDateString(lang === "en" ? [] : lang, days > 1 && days < 7 ? { weekday: "long" } : { day: "numeric", month: "short", ...(d.getFullYear() !== now.getFullYear() && { year: "numeric" }) });
  return `${day} ${AT[lang]} ${time}`;
}
export const promise = (at: Date | string, repeat: Repeat, lang: Lang) => PROMISE[lang](`${when(at, new Date(), lang)}${repeat === "never" ? "" : `, ${EVERY[lang][repeat]}`}`);
