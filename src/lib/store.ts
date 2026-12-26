// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { api, errorText } from "./api";
import type * as T from "./types";

export type Page = "home" | "explore" | "create" | "models" | "chat" | "workspaces" | "performance" | "benchmarks" | "settings";
export interface Toast { id: number; tone: "info" | "good" | "bad"; text: string; action?: { label: string; run: () => void } }

interface State {
  ready: boolean;
  fatal: string | null;
  page: Page;
  workspaces: T.Workspace[] | null;
  workspaceId: string | null;
  chatSpace: string | null;
  settingsTab: string;
  settings: T.Settings;
  reminders: T.Reminder[];
  remindersOpen: boolean;
  hardware: T.Hardware | null;
  scanning: boolean;
  stages: Record<string, T.Stage>;
  runtimes: T.RuntimeStatus[] | null;
  local: T.LocalModels | null;
  downloads: T.Job[];
  catalog: T.CatalogStatus | null;
  catalogRev: number;
  recommendations: T.Recommendation[] | null;
  modelStates: Record<string, T.ModelState>;
  lastReply: T.Message | null;
  detailKey: string | null;
  finder: string | null;
  calling: boolean;
  exploreText: string;
  skills: T.Skill[];
  compare: string[];
  comparing: boolean;
  confirm: { key: string; variant: string; context?: number } | null;
  palette: boolean;
  downloadsOpen: boolean;
  conversationId: string | null;
  bench: { progress: T.BenchProgress | null; running: boolean; error: string | null };
  setup: { state: "idle" | "running" | "done" | "error"; error?: string };
  installProgress: { id: string; done: number; total: number; step: string } | null;
  voice: T.VoiceStatus | null;
  voiceAsk: boolean;
  sweep: import("../components/Cleanup").Sweep | null;
  snack: import("../components/Snack").Bite | null;
  voiceJob: { done: number; total: number } | null;
  extensions: T.Extension[] | null;
  extensionJob: { id: string; step: string; done: number; total: number } | null;
  update: T.UpdateInfo | null;
  updateOpen: boolean;
  updating: { done: number; total: number } | null;
  memories: T.Remembered[];
  toasts: Toast[];
}

export const useStore = create<State>(() => ({
  ready: false,
  fatal: null,
  page: "home",
  workspaces: null,
  workspaceId: null,
  chatSpace: null,
  settingsTab: "appearance",
  settings: null as unknown as T.Settings,
  reminders: [],
  remindersOpen: false,
  hardware: null,
  scanning: false,
  stages: {},
  runtimes: null,
  local: null,
  downloads: [],
  catalog: null,
  catalogRev: 0,
  recommendations: null,
  modelStates: {},
  lastReply: null,
  detailKey: null,
  finder: null,
  calling: false,
  exploreText: "",
  skills: [],
  compare: [],
  comparing: false,
  confirm: null,
  palette: false,
  downloadsOpen: false,
  conversationId: null,
  bench: { progress: null, running: false, error: null },
  setup: { state: "idle" },
  installProgress: null,
  voice: null,
  voiceAsk: false,
  sweep: null,
  snack: null,
  voiceJob: null,
  extensions: null,
  extensionJob: null,
  update: null,
  updateOpen: false,
  updating: null,
  memories: [],
  toasts: [],
}));

const set = useStore.setState;
const get = useStore.getState;

let toastId = 0;
export function toast(text: string, tone: Toast["tone"] = "info", action?: Toast["action"]) {
  const id = ++toastId;
  set((s) => ({ toasts: [...s.toasts.filter((t) => t.text !== text).slice(-3), { id, tone, text, action }] }));
  setTimeout(() => dismissToast(id), tone === "bad" || action ? 9000 : 4500);
}
export const dismissToast = (id: number) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
export async function attempt<R>(p: Promise<R>, ok?: string): Promise<R | undefined> {
  try {
    const r = await p;
    if (ok) toast(ok, "good");
    return r;
  } catch (e) {
    toast(errorText(e), "bad");
    return undefined;
  }
}

export const go = (page: Page, more: Partial<State> = {}) => set({ page, downloadsOpen: false, ...more });
export const openModel = (key: string | null) => set({ detailKey: key });

export async function updateSettings(p: Partial<T.Settings>): Promise<boolean> {
  const before = get().settings;
  set({ settings: { ...before, ...p } });
  try {
    set({ settings: await api.saveSettings({ ...before, ...p }) });
  } catch (e) {
    set({ settings: before });
    toast(errorText(e), "bad");
    return false;
  }
  const engine: (keyof T.Settings)[] = ["ollamaUrl", "llamaServerPath", "lmstudioUrl", "customServers"];
  if (engine.some((k) => k in p)) void refreshEngines();
  const fit: (keyof T.Settings)[] = ["gpuOffload", "ramReserveGb", "vramReserveGb", "defaultContext", "modelsDir"];
  if (fit.some((k) => k in p)) void refreshRecommendations(true);
  if (p.localOnly === false && !get().catalog?.models) void refreshCatalog(false);
  return true;
}

export async function refreshEngines() {
  const [runtimes, local] = await Promise.all([api.runtimes().catch(() => null), api.localModels().catch(() => null)]);
  set((s) => ({ runtimes: runtimes ?? s.runtimes, local: local ?? s.local }));
}
export async function refreshLocal() {
  const local = await api.localModels().catch(() => null);
  if (local) set({ local });
}
export async function refreshRecommendations(bump = false) {
  const recommendations = await api.recommendations().catch(() => null);
  set((s) => ({ recommendations: recommendations ?? s.recommendations, catalogRev: s.catalogRev + (bump ? 1 : 0) }));
}
export async function refreshCatalog(force: boolean) {
  if (get().settings.localOnly) {
    if (force) toast("Local-only mode is on, so the catalogue cannot be refreshed.", "bad");
    return;
  }
  const r = await attempt(api.catalogRefresh(force));
  if (r) set({ catalog: r });
  await refreshRecommendations(true);
}
export async function scan() {
  if (get().scanning) return;
  set({ scanning: true, stages: {} });
  try {
    const animate = get().settings.animation === "full" && !matchMedia("(prefers-reduced-motion: reduce)").matches;
    set({ hardware: await api.scan(animate) });
    await refreshRecommendations(true);
  } catch (e) {
    toast(errorText(e), "bad");
  } finally {
    set({ scanning: false });
  }
}
export const hasEngine = () => !!get().runtimes?.some((r) => r.running || (r.id === "llamacpp" && r.installed));
const needsEngine = () => !hasEngine() || !!get().runtimes?.some((r) => r.outdated);
export async function setupEngine() {
  if (get().setup.state === "running") return;
  set({ setup: { state: "running" }, installProgress: null });
  try {
    await api.setupEngine();
    await refreshEngines();
    set({ setup: { state: "done" } });
    if (get().settings.onboarded) toast("Fluffin is set up and can run models", "good");
  } catch (e) {
    const cancelled = /cancel/i.test(errorText(e));
    set({ setup: cancelled ? { state: "idle" } : { state: "error", error: errorText(e) } });
    void refreshEngines();
  } finally {
    set({ installProgress: null });
  }
}
export async function setUpComputer() {
  await scan();
  const { hardware, settings } = get();
  if (hardware && settings.autoSetup && !settings.localOnly) await setupEngine();
}
export async function refreshVoice() {
  const voice = await api.voiceStatus().catch(() => null);
  if (voice) set({ voice });
}
export async function installVoice() {
  if (get().voiceJob) return;
  set({ voiceJob: { done: 0, total: get().voice?.size ?? 0 } });
  try {
    await api.installVoice();
    await refreshVoice();
    if (get().voice?.installed) toast("Pombo can talk now", "good");
  } catch (e) {
    if (!/cancel/i.test(errorText(e))) toast(errorText(e), "bad");
    void refreshVoice();
  } finally {
    set({ voiceJob: null });
  }
}
export async function refreshExtensions() {
  api.skills().then((skills) => set({ skills }), () => {});
  try { set({ extensions: await api.extensions() }); } catch { }
}
export function toggleCompare(key: string) {
  const c = get().compare;
  if (c.includes(key)) set({ compare: c.filter((k) => k !== key) });
  else if (c.length >= 4) toast("Compare up to four models at a time.");
  else set({ compare: [...c, key] });
}

export const refreshMemories = () => api.memories().then((memories) => set({ memories }), () => {});
export async function lookForUpdate(): Promise<T.UpdateInfo | null> {
  const update = await api.checkUpdate();
  set({ update });
  return update;
}
export async function installUpdate() {
  if (get().updating) return;
  set({ updating: { done: 0, total: get().update?.size ?? 0 } });
  try {
    await api.installUpdate();
  } catch (e) {
    if (!/cancel/i.test(errorText(e))) toast(errorText(e), "bad");
    set({ updating: null });
  }
}
function watchUpdates() {
  const look = () => { const s = get().settings; if (s.checkUpdates && !s.localOnly) void lookForUpdate().catch(() => {}); };
  setTimeout(look, 8000);
  setInterval(look, 24 * 3600 * 1000);
}
export const refreshReminders = () => api.reminders().then((reminders) => set({ reminders }), (e) => toast(errorText(e), "bad"));
export async function refreshWorkspaces() {
  try { set({ workspaces: await api.workspaces() }); } catch (e) { toast(errorText(e), "bad"); }
}
export async function startChat(reference: string | null, workspace: string | null = null) {
  const model = reference ?? defaultModel();
  const c = await attempt(api.createConversation(model, emptyParams(), workspace));
  if (c) go("chat", { conversationId: c.id, chatSpace: workspace });
}
export const emptyParams = (): T.ChatParams => ({ systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null, thinking: null, plain: false });

export const useSimple = () => useStore((s) => s.settings.simple);
export function usableModels(l: T.LocalModels | null): T.LocalModel[] {
  return (l?.models ?? []).filter((m) => m.chat && !m.missing);
}
export function modelName(reference: string | null | undefined): string | null {
  if (!reference) return null;
  const m = get().local?.models.find((x) => x.reference === reference);
  if (m) return m.name;
  const id = reference.slice(reference.indexOf(":") + 1);
  return /^[0-9a-f]{32}$/.test(id) ? "a removed model" : (id.split("/").pop() ?? id);
}
export function defaultModel(): string | null {
  const { local, settings } = get();
  const all = usableModels(local);
  const has = (r?: string | null) => (r && all.some((m) => m.reference === r) ? r : null);
  return has(settings.defaultModel) ?? has(local?.loaded[0]?.reference) ?? all.find((m) => m.runtime === settings.defaultRuntime)?.reference ?? all[0]?.reference ?? null;
}

const QUICK = 3.2e9;
export function callModel(): string | null {
  const { local, settings, hardware } = get();
  const all = usableModels(local), wanted = all.find((m) => m.reference === settings.callModel);
  if (wanted) return wanted.reference;
  const vram = Math.max(0, ...(hardware?.gpus ?? []).map((g) => g.vramTotal ?? 0));
  const quick = (m: T.LocalModel) => m.size != null && (m.size <= QUICK || m.size * 1.25 <= vram);
  const usual = all.find((m) => m.reference === defaultModel());
  if (!usual || quick(usual)) return usual?.reference ?? null;
  return all.filter(quick).sort((a, b) => b.size! - a.size!)[0]?.reference ?? usual.reference;
}

export async function bootLittle() {
  await Promise.all([
    listen<T.Settings>("settings:changed", ({ payload }) => set({ settings: payload })),
    listen("models:changed", () => void refreshLocal()),
  ]);
  const [settings, hardware] = await Promise.all([api.settings(), api.hardware()]);
  set({ settings, hardware });
  void refreshLocal();
  void refreshVoice();
}
export async function bootEar() {
  set({ settings: await api.settings() });
}

let booted = false;
export async function boot() {
  if (booted) return;
  booted = true;
  try {
    await Promise.all([
      listen<T.Stage>("hardware:stage", ({ payload }) => set((s) => ({ stages: { ...s.stages, [payload.id]: payload } }))),
      listen<T.Job>("downloads:update", ({ payload }) =>
        set((s) => ({ downloads: s.downloads.some((d) => d.id === payload.id) ? s.downloads.map((d) => (d.id === payload.id ? payload : d)) : [payload, ...s.downloads] })),
      ),
      listen("models:changed", () => void refreshLocal()),
      listen<T.CatalogStatus>("catalog:status", ({ payload }) => set({ catalog: payload })),
      listen<T.Settings>("settings:changed", ({ payload }) => set({ settings: payload })),
      listen<T.ModelState>("model:state", ({ payload }) => {
        set((s) => ({ modelStates: { ...s.modelStates, [payload.model]: payload } }));
        if (payload.state === "ready" || payload.state === "offline") void refreshLocal();
      }),
      listen("memories:changed", () => void refreshMemories()),
      listen<T.Remembered[]>("memories:learned", ({ payload }) => payload.forEach((m) => toast(`Pombo will remember: ${m.text}`, "good", { label: "Undo", run: () => void attempt(api.removeMemory(m.id)) }))),
      listen<{ done: number; total: number }>("update:progress", ({ payload }) => get().updating && set({ updating: payload })),
      listen("reminders:changed", () => void refreshReminders()),
      listen<string>("chat:open", ({ payload }) => go("chat", { conversationId: payload })),
      listen("extensions:changed", () => void refreshExtensions()),
      listen<NonNullable<State["extensionJob"]>>("extensions:adding", ({ payload: p }) => set((s) => (s.extensionJob ? { extensionJob: { ...p, id: s.extensionJob.id } } : {}))),
      listen<{ steps: T.Step[] }>("chat:steps", ({ payload }) => {
        const a = payload.steps.at(-1);
        if (a?.state === "asking" && get().page !== "chat") toast(`Your answer is needed in Chat: ${a.extension}, ${a.title}`);
      }),
      listen<T.Message>("chat:done", ({ payload }) => payload.stats && set({ lastReply: payload })),
      listen<T.BenchProgress | null>("bench:progress", ({ payload }) => set((s) => ({ bench: { ...s.bench, progress: payload } }))),
      listen<NonNullable<State["installProgress"]>>("runtime:install", ({ payload }) => set({ installProgress: payload })),
      listen<{ done: number; total: number }>("voice:install", ({ payload }) => get().voiceJob && set({ voiceJob: payload })),
    ]);
    const [settings, hardware, downloads, catalog] = await Promise.all([api.settings(), api.hardware(), api.downloads(), api.catalogStatus()]);
    set({ settings, hardware, downloads, catalog, ready: true });
    void refreshEngines().then(() => {
      const { settings: s, hardware: h, runtimes } = get();
      if (s.onboarded && s.autoSetup && !s.localOnly && runtimes && needsEngine() && h?.os.name?.startsWith("Windows")) void setupEngine();
    });
    void refreshRecommendations();
    void refreshVoice();
    void refreshExtensions();
    void refreshWorkspaces();
    void refreshReminders();
    void refreshMemories();
    watchUpdates();
    if (settings.autoRefreshHours > 0 && !settings.localOnly) void refreshCatalog(false);
    setInterval(() => document.visibilityState === "visible" && void refreshEngines(), 20000);
    window.addEventListener("focus", () => void refreshEngines());
  } catch (e) {
    set({ fatal: errorText(e) });
  }
}
