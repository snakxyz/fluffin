// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { Card, Compat, Hardware, LocalModel, Extension, Message, Settings } from "../../src/lib/types";

const GB = 1024 ** 3;
export const settings: Settings = {
  theme: "dark", animation: "off", uiScale: 1, modelsDir: "C:\\Users\\t\\Fluffin\\Models", defaultModel: null, defaultRuntime: "auto", autoRefreshHours: 0, maxParallelDownloads: 2, notifyDownloads: true,
  gpuOffload: "auto", gpuLayers: 20, cpuThreads: 0, defaultContext: 4096, maxContext: 32768, ramReserveGb: 3, vramReserveGb: 0.8, keepLoadedMinutes: 10, ollamaUrl: "http://127.0.0.1:11434", llamaServerPath: null,
  lmstudioUrl: "http://127.0.0.1:1234", customServers: [], localOnly: false, usePc: false, exact: false, instructions: "", saveHistory: true, autoSetup: false, companion: true, readAloud: false, simple: false, pomboKey: "Ctrl+Shift+Space", talkKey: null, stay: false, sayReminders: true, fur: "honey", hat: "none", voiceMood: "natural", callModel: null, voice: "pombo", voiceSpeed: 1.05, voiceVolume: 0.9, checkUpdates: false, textKey: "Ctrl+Shift+KeyE", memory: true, webSearch: false, playful: true, onboarded: true,
  hideFromCapture: false, blurUnfocused: false, deleteAfterDays: 0, clearOnExit: false, stripMetadata: true, proxy: "", thinking: "quick", connections: 8, welcome: true,
};
export const hardware: Hardware = {
  scannedAt: "2026-01-01T00:00:00Z", durationMs: 10, cudaVersion: null, notes: [],
  cpu: { vendor: "TestVendor", model: "Test CPU 9", arch: "x86_64", physicalCores: 8, logicalCores: 16, maxMhz: 5000, currentMhz: null, features: ["AVX2"] },
  gpus: [{ index: 0, vendor: "TestVendor", name: "Test GPU", kind: "discrete", vramTotal: 8 * GB, vramUsed: null, sharedTotal: null, driver: "1.0", utilization: null, temperature: null, source: "test" }],
  backends: [{ id: "cpu", name: "Processor", available: true, detail: "AVX2" }], memory: { total: 16 * GB, available: 10 * GB, used: 6 * GB, percent: 37 },
  drives: [{ mount: "C:\\", name: "", total: 500 * GB, free: 200 * GB, kind: "SSD", fileSystem: "NTFS", removable: false, recommended: true }],
  os: { name: "Windows", version: "11", build: "26100", arch: "x86_64", dependencies: [] },
};
export const compat = (p: Partial<Compat> = {}): Compat => ({ level: "good", headline: "Runs well", reasons: [{ tone: "good", text: "Fits in graphics memory." }], mode: "gpu", weights: 4 * GB, kvCache: GB, overhead: GB / 2, total: 5.5 * GB, onGpu: 5.5 * GB, onRam: 0, vramUsable: 7 * GB, ramUsable: 13 * GB, ramAvailableNow: 10 * GB, diskNeeded: 4 * GB, diskFree: 200 * GB, diskOk: true, context: 4096, sizeExact: true, kvExact: true, ...p });
export const card = (n: number, p: Partial<Card> = {}): Card => ({ family: `model-${n}`, key: `hf:maker/model-${n}`, source: "huggingface", id: `maker/model-${n}`, name: `Model ${n}`, creator: "maker", baseModel: null, description: "A test model.", params: 7e9, paramsPublished: true, activeParams: null, architecture: "llama", contextLength: 8192, license: "apache-2.0", licenseClass: "open-source", gated: false, cloud: false, downloads: 1000, likes: 1, updatedAt: null, createdAt: null, task: "text-generation", categories: ["chat"], capabilities: [], format: "gguf", runtimes: ["llamacpp"], url: "https://huggingface.co/maker/model", customCode: false, projector: false, quants: ["Q4_K_M"], pick: { label: "Q4_K_M", size: 4 * GB, params: 7e9, compat: compat() }, duplicates: 0, ...p });
export const model: LocalModel = { reference: "llamacpp:abc", runtime: "llamacpp", id: "abc", name: "Test 7B", size: 4 * GB, quant: "Q4_K_M", params: "7B", architecture: "llama", contextLength: 8192, vision: false, chat: true, modifiedAt: null, path: "C:\\m.gguf", key: null, license: "mit", removable: true, managed: true, missing: false };
export const message = (p: Partial<Message>): Message => ({ id: "m", conversationId: "c1", seq: 1, role: "user", content: "", reasoning: null, images: [], model: model.reference, stats: null, status: "done", createdAt: "2026-01-01T00:00:00Z", steps: [], ...p });
export const extension = (p: Partial<Extension> = {}): Extension => ({ id: "files", name: "Files", maker: "Model Context Protocol project", about: "Finds, reads and writes files in one folder you choose.", url: "https://github.com/x", license: "MIT", added: false, enabled: false, running: false, online: false, needsFolder: true, folder: null, command: null, secrets: [], tools: [], tokens: 0, download: 47e6, error: null, ...p });

type Handler = (args: any) => unknown;
const listeners = new Map<string, ((e: { payload: unknown }) => void)[]>();
export const emit = (event: string, payload: unknown) => listeners.get(event)?.forEach((f) => f({ payload }));
export function backend(over: Record<string, Handler> = {}) {
  const calls: [string, any][] = [];
  const cbs = new Map<number, (e: unknown) => void>();
  let saved = { ...settings };
  const base: Record<string, Handler> = {
    get_settings: () => saved, set_settings: (a) => (saved = a.settings), get_hardware: () => hardware, scan_hardware: () => hardware, list_downloads: () => [], recommendations: () => [],
    catalog_status: () => ({ refreshing: false, done: 0, steps: 0, models: 2, canLoadMore: false, refreshedAt: null, sources: [] }),
    catalog_query: () => ({ items: [card(1), card(2)], total: 2, page: 0, pages: 1, licenses: [], quants: [] }),
    runtime_status: () => [{ id: "llamacpp", name: "llama.cpp", installed: true, running: false, version: "b1", detail: "", path: null, managed: true, canStart: false, optional: false }],
    local_models: () => ({ models: [model], loaded: [], errors: [] }), list_conversations: () => [], get_messages: () => [], active_chats: () => [], watch_performance: () => [], list_benchmarks: () => [],
    list_extensions: () => [extension()], list_skills: () => [], list_workspaces: () => [], list_reminders: () => [], best_for: () => [], media_models: () => [], list_creations: () => [], media_progress: () => null, contacts: () => [], hearing_status: () => ({ ready: false, download: 64e6 }), stop_hearing: () => null, list_memories: () => [], key_problems: () => [],
    voice_status: () => ({ installed: false, supported: true, size: 480e6, folder: "C:\\data\\voice", license: "https://huggingface.co/x" }),
    app_info: () => ({ version: "1.0.0", dataFolder: "C:\\data", webview: "1", hosts: [["huggingface.co", "Catalogue"]] }),
  };
  listeners.clear();
  mockIPC((cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === "plugin:event|listen") {
      const { event, handler } = args as { event: string; handler: number };
      const run = cbs.get(handler) ?? ((e: unknown) => (window as any).__TAURI_INTERNALS__.runCallback(handler, e));
      listeners.set(event, [...(listeners.get(event) ?? []), run]);
      return handler;
    }
    const h = over[cmd] ?? base[cmd];
    if (!h && !cmd.startsWith("plugin:")) throw { kind: "test", message: `unexpected call: ${cmd}` };
    return h?.(args);
  });
  (window as any).__TAURI_INTERNALS__.metadata = { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } };
  return { calls, of: (c: string) => calls.filter(([n]) => n === c).map(([, a]) => a) };
}
