import type { Level, LicenseClass, ModelEntry } from "./types";

export const UNKNOWN = "Unknown";

export function bytes(b: number | null | undefined): string {
  if (b == null || !Number.isFinite(b)) return UNKNOWN;
  const g = b / 1024 ** 3;
  if (g >= 1024) return `${(g / 1024).toFixed(1)} TB`;
  if (g >= 100) return `${g.toFixed(0)} GB`;
  if (g >= 1) return `${g.toFixed(1)} GB`;
  if (b >= 1024 ** 2 || b === 0) return `${Math.round(b / 1024 ** 2)} MB`;
  return `${Math.ceil(b / 1024)} KB`;
}
export function count(n: number | null | undefined): string {
  if (n == null) return UNKNOWN;
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)}B`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
  if (n >= 1e4) return `${Math.round(n / 1e3)}K`;
  return n.toLocaleString("en");
}
export function params(n: number | null | undefined): string {
  if (n == null) return UNKNOWN;
  return n >= 1e9 ? `${+(n / 1e9).toFixed(1)}B` : `${Math.round(n / 1e6)}M`;
}
export function tokens(n: number | null | undefined): string {
  if (n == null) return UNKNOWN;
  if (n >= 1024 ** 2) return `${+(n / 1024 ** 2).toFixed(1)}M`;
  return n >= 1024 ? `${+(n / 1024).toFixed(n % 1024 ? 1 : 0)}K` : String(n);
}
export function ghz(mhz: number | null | undefined): string {
  return mhz ? `${(mhz / 1000).toFixed(2)} GHz` : UNKNOWN;
}
export function ago(iso: string | null | undefined, now = Date.now()): string {
  if (!iso) return UNKNOWN;
  const s = (now - new Date(iso).getTime()) / 1000;
  if (!Number.isFinite(s)) return UNKNOWN;
  const units: [number, string][] = [[31536000, "year"], [2592000, "month"], [604800, "week"], [86400, "day"], [3600, "hour"], [60, "minute"]];
  for (const [sec, name] of units) {
    const n = Math.floor(s / sec);
    if (n >= 1) return `${n} ${name}${n > 1 ? "s" : ""} ago`;
  }
  return "just now";
}
export function duration(s: number | null | undefined): string {
  if (s == null) return "";
  if (s < 60) return `${Math.max(1, Math.round(s))} s`;
  if (s < 3600) return `${Math.round(s / 60)} min`;
  return `${Math.floor(s / 3600)} h ${Math.round((s % 3600) / 60)} min`;
}
export function ms(v: number | null | undefined): string {
  if (v == null) return UNKNOWN;
  return v >= 1000 ? `${(v / 1000).toFixed(v >= 10000 ? 1 : 2)} s` : `${Math.round(v)} ms`;
}
export const percent = (v: number | null | undefined): string => (v == null ? UNKNOWN : `${Math.round(v)}%`);
export const time = (iso: string): string => new Date(iso).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

export const LEVEL: Record<Level, { label: string; color: string }> = {
  excellent: { label: "Excellent", color: "text-great" },
  good: { label: "Good", color: "text-good" },
  limited: { label: "Limited", color: "text-limited" },
  not_recommended: { label: "Not recommended", color: "text-bad" },
  unknown: { label: "Not rated", color: "text-faint" },
};
export const LICENSE: Record<LicenseClass, { label: string; hint: string }> = {
  "open-source": { label: "Open-source licence", hint: "You may use, change and share it, including commercially, under the licence's conditions." },
  "open-weight": { label: "Open weights", hint: "Free to download under the maker's own terms. Read them before commercial use." },
  restricted: { label: "Restricted licence", hint: "Free to download, but limited to non-commercial or research use." },
  unknown: { label: "Unknown licence", hint: "The registry does not state a licence. Check the model page before relying on it." },
};
/** How the model is offered. Paid or hosted services must never look like local models. */
export function access(e: ModelEntry): string {
  if (e.cloud) return "Cloud service with usage limits";
  if (e.gated) return "Free after accepting terms";
  return "Free to download";
}
export const RUNTIME: Record<string, string> = { ollama: "Ollama", llamacpp: "llama.cpp", lmstudio: "LM Studio" };
export const CATEGORY: Record<string, string> = {
  chat: "General chat",
  reasoning: "Reasoning",
  coding: "Coding",
  vision: "Vision",
  audio: "Audio",
  embedding: "Embeddings",
  specialised: "Specialised",
  image: "Image and video",
};

/** "Muse-Glimmer-1.5-30B" and "muse-glimmer-1.5" are the same model: Muse Glimmer 1.5. */
export function plain(name: string): string {
  if (!/^muse-/i.test(name)) return name;
  return name.replace(/:.*$/, "").replace(/-\d+B(-A\d+B)?$/i, "").split("-").map((w) => w[0]!.toUpperCase() + w.slice(1)).join(" ");
}
