// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
export type Level = "unknown" | "not_recommended" | "limited" | "good" | "excellent";
export type LicenseClass = "open-source" | "open-weight" | "restricted" | "unknown";

export interface Gpu {
  index: number;
  vendor: string;
  name: string;
  kind: "discrete" | "integrated" | "unknown" | "";
  vramTotal: number | null;
  vramUsed: number | null;
  sharedTotal: number | null;
  driver: string | null;
  utilization: number | null;
  temperature: number | null;
  source: string;
}
export interface Cpu {
  vendor: string | null;
  model: string | null;
  arch: string;
  physicalCores: number | null;
  logicalCores: number | null;
  maxMhz: number | null;
  currentMhz: number | null;
  features: string[];
}
export interface Memory { total: number; available: number; used: number; percent: number }
export interface Drive { mount: string; name: string; total: number; free: number; kind: string | null; fileSystem: string; removable: boolean; recommended: boolean }
export interface Backend { id: string; name: string; available: boolean; detail: string }
export interface Hardware {
  scannedAt: string;
  durationMs: number;
  cpu: Cpu;
  gpus: Gpu[];
  backends: Backend[];
  cudaVersion: string | null;
  memory: Memory;
  drives: Drive[];
  os: { name: string | null; version: string | null; build: string | null; arch: string; dependencies: { name: string; status: string | null }[] };
  notes: string[];
}
export interface Stage { index: number; id: string; state: "running" | "done"; data: unknown }

export type Thinking = "quick" | "short" | "full";
export interface CustomServer { id: string; name: string; url: string }
export interface Settings {
  theme: "dark" | "light" | "system";
  animation: "full" | "reduced" | "off";
  uiScale: number;
  modelsDir: string;
  defaultModel: string | null;
  defaultRuntime: "auto" | "ollama" | "llamacpp";
  autoRefreshHours: number;
  maxParallelDownloads: number;
  notifyDownloads: boolean;
  gpuOffload: "auto" | "max" | "custom" | "off";
  gpuLayers: number;
  cpuThreads: number;
  defaultContext: number;
  maxContext: number;
  ramReserveGb: number;
  vramReserveGb: number;
  keepLoadedMinutes: number;
  ollamaUrl: string;
  llamaServerPath: string | null;
  lmstudioUrl: string;
  customServers: CustomServer[];
  localOnly: boolean;
  saveHistory: boolean;
  hideFromCapture: boolean;
  blurUnfocused: boolean;
  deleteAfterDays: number;
  clearOnExit: boolean;
  stripMetadata: boolean;
  proxy: string;
  thinking: Thinking;
  connections: number;
  welcome: boolean;
  autoSetup: boolean;
  companion: boolean;
  readAloud: boolean;
  simple: boolean;
  pomboKey: string | null;
  talkKey: string | null;
  stay: boolean;
  sayReminders: boolean;
  fur: string;
  hat: string;
  voiceMood: "natural" | "lively" | "gentle";
  callModel: string | null;
  voice: string;
  voiceSpeed: number;
  voiceVolume: number;
  checkUpdates: boolean;
  textKey: string | null;
  memory: boolean;
  webSearch: boolean;
  usePc: boolean;
  exact: boolean;
  instructions: string;
  playful: boolean;
  onboarded: boolean;
}

export interface VoiceStatus { installed: boolean; supported: boolean; size: number; folder: string; license: string }
export interface Reason { tone: "good" | "warn" | "bad" | "info"; text: string }
export interface Compat {
  level: Level;
  headline: string;
  reasons: Reason[];
  mode: "gpu" | "hybrid" | "cpu" | "none";
  weights: number;
  kvCache: number;
  overhead: number;
  total: number;
  onGpu: number;
  onRam: number;
  vramUsable: number;
  ramUsable: number;
  ramAvailableNow: number;
  diskNeeded: number;
  diskFree: number | null;
  diskOk: boolean;
  context: number;
  sizeExact: boolean;
  kvExact: boolean;
}

export interface ModelEntry {
  family: string;
  key: string;
  source: "huggingface" | "ollama";
  id: string;
  name: string;
  creator: string;
  baseModel: string | null;
  description: string;
  params: number | null;
  paramsPublished: boolean;
  activeParams: number | null;
  architecture: string | null;
  contextLength: number | null;
  license: string | null;
  licenseClass: LicenseClass;
  gated: boolean;
  cloud: boolean;
  downloads: number | null;
  likes: number | null;
  updatedAt: string | null;
  createdAt: string | null;
  task: string | null;
  categories: string[];
  capabilities: string[];
  format: string;
  runtimes: string[];
  url: string;
  customCode: boolean;
  projector: boolean;
  quants: string[];
}
export interface Pick { label: string; size: number | null; params: number | null; compat: Compat }
export interface Card extends ModelEntry { pick: Pick | null; duplicates: number }
export interface Recommendation { slot: string; title: string; card: Card; why: string[] }
export interface Query {
  text?: string;
  sort?: string;
  category?: string | null;
  source?: string | null;
  format?: string | null;
  quant?: string | null;
  licenseClass?: LicenseClass | null;
  license?: string | null;
  fits?: "gpu" | "cpu" | null;
  level?: Level | null;
  freeOnly?: boolean;
  runnableOnly?: boolean;
  showDuplicates?: boolean;
  page?: number;
  pageSize?: number;
}
export interface QueryResult { items: Card[]; total: number; page: number; pages: number; licenses: [string, number][]; quants: [string, number][] }
export interface CatalogStatus {
  refreshing: boolean;
  done: number;
  steps: number;
  models: number;
  canLoadMore: boolean;
  refreshedAt: string | null;
  sources: { id: string; name: string; ok: boolean | null; error: string | null; checkedAt: string | null; models: number }[];
}
export interface FileRef { path: string; size: number; sha256: string | null }
export interface Variant { id: string; label: string; quant: string | null; bits: number | null; size: number | null; sizeExact: boolean; files: FileRef[]; params: number | null; compat: Compat | null }
export interface GgufMeta { architecture: string | null; params: number | null; contextLength: number | null; blockCount: number | null; quant: string | null }
export interface ModelDetail { entry: ModelEntry; variants: Variant[]; projector: FileRef | null; parts?: (FileRef & { role: string; repo: string })[]; header: GgufMeta | null; summary: string | null; recommended: string | null; fetchedAt: string }

export interface DownloadPlan {
  key: string;
  variant: string;
  name: string;
  license: string | null;
  url: string;
  folder: string;
  files: number;
  size: number | null;
  free: number | null;
  projectorSize: number | null;
  parts?: [string, string, number][];
  verifiable: boolean;
  compat: Compat | null;
  installed: boolean;
  downloading: boolean;
  blocked: string | null;
}
export type JobState = "queued" | "downloading" | "paused" | "verifying" | "completed" | "failed" | "cancelled";
export interface Job {
  id: string;
  key: string;
  variant: string;
  name: string;
  creator: string;
  source: string;
  dir: string;
  ollama: string | null;
  total: number;
  downloaded: number;
  speed: number;
  etaSeconds: number | null;
  state: JobState;
  error: string | null;
  verified: boolean;
  createdAt: string;
  finishedAt: string | null;
}

export interface RuntimeStatus { id: string; name: string; installed: boolean; running: boolean; outdated?: boolean; version: string | null; detail: string; path: string | null; managed: boolean; canStart: boolean; optional: boolean }
export interface LocalModel {
  reference: string;
  runtime: string;
  id: string;
  name: string;
  size: number | null;
  quant: string | null;
  params: string | null;
  architecture: string | null;
  contextLength: number | null;
  vision: boolean;
  chat: boolean;
  kind?: string | null;
  modifiedAt: string | null;
  path: string | null;
  key: string | null;
  license: string | null;
  removable: boolean;
  managed: boolean;
  missing: boolean;
  tooBig?: string | null;
}
export interface LoadedModel { reference: string; name: string; memory: number | null; vram: number | null; context: number | null; detail: string | null }
export interface LocalModels { models: LocalModel[]; loaded: LoadedModel[]; errors: string[] }
export interface LlamaBuild { id: string; label: string; why: string; recommended: boolean; size: number; assets: { name: string }[] }
export interface LlamaPlan { version: string; page: string; folder: string; builds: LlamaBuild[] }

export interface ChatParams { systemPrompt: string; temperature: number | null; topP: number | null; maxTokens: number | null; context: number | null; thinking?: Thinking | "none" | null; plain?: boolean; pc?: boolean }
export interface Conversation { id: string; title: string; model: string | null; params: ChatParams; createdAt: string; updatedAt: string; snippet: string | null; workspace: string | null }
export interface Workspace { id: string; name: string; folder: string; instructions: string; model: string | null; createdAt: string; missing: boolean; chats: number }
export interface Change { path: string; before: string | null; after: string; undone: boolean }
export interface ChatStats {
  loadMs: number | null;
  ttftMs: number | null;
  promptTokens: number | null;
  promptMs: number | null;
  outputTokens: number | null;
  outputMs: number | null;
  tokensPerSecond: number | null;
  engineTimed: boolean;
  finish: string | null;
  context: number | null;
  trimmed: number;
  parts?: [number, number] | null;
}
export type Repeat = "never" | "daily" | "weekly" | "monthly";
export interface Reminder { id: string; text: string; at: string; repeat: Repeat; ringing: boolean }
export interface Document { name: string; pages: string[]; numbered: boolean; words: number; scanned?: boolean }
export interface DocumentInfo { name: string; pages: number | null; words: number; scanned?: boolean }
export interface Message { documents?: DocumentInfo[]; id: string; conversationId: string; seq: number; role: "user" | "assistant"; content: string; reasoning: string | null; images: string[]; model: string | null; stats: ChatStats | null; status: string; createdAt: string; steps: Step[] }
export interface Step { id: string; function: string; extension: string; title: string; args: string; reads: boolean; state: "asking" | "running" | "done" | "failed" | "refused" | "stopped"; result: string | null; at: number; change?: Change | null; sources?: Source[] }
export interface Source { title: string; url: string; text: string }
export interface Remembered { id: string; text: string; createdAt: string }
export interface Marked { text: string; problem: string | null }
export interface BackupSummary { version: string; createdAt: string; conversations: number; messages: number; reminders: number; memories: number; workspaces: number; skills: number }
export interface Extension {
  id: string; name: string; maker: string | null; about: string | null; url: string | null; license: string | null;
  added: boolean; enabled: boolean; running: boolean; online: boolean; needsFolder: boolean; folder: string | null; command: string | null;
  secrets: string[]; tools: { name: string; title: string | null; description: string; reads: boolean }[]; tokens: number; download: number; error: string | null;
}
export interface CustomExtension { name: string; command: string; secrets: string[]; download: number }
export type ModelStateName = "loading" | "ready" | "generating" | "unloading" | "offline" | "error";
export interface ModelState { model: string; state: ModelStateName; detail: string | null }

export interface Sample {
  at: string;
  cpu: number | null;
  ramUsed: number | null;
  ramTotal: number | null;
  gpus: { name: string; utilization: number | null; vramUsed: number | null; vramTotal: number | null; temperature: number | null; source: string }[];
  speed: number | null;
}
export interface BenchResult {
  id: string;
  createdAt: string;
  model: string;
  name: string;
  quant: string | null;
  runtime: string;
  runtimeVersion: string | null;
  protocol: { id: string; runs: number; maxTokens: number; context: number; offload: string; layers: number; threads: number };
  loadMs: number | null;
  ttftMs: number | null;
  tokensPerSecond: number | null;
  promptTokensPerSecond: number | null;
  memory: number | null;
  vram: number | null;
  cpuAverage: number | null;
  gpuAverage: number | null;
  engineTimed: boolean;
  placement: string | null;
  cpuName: string | null;
  gpuName: string | null;
}
export interface BenchProgress { model: string; name: string; step: string; done: number; total: number }
export interface UpdateInfo { current: string; latest: string | null; newer: boolean; url: string | null; notes: string; size: number | null }
export interface AppInfo { version: string; dataFolder: string; webview: string | null; hosts: [string, string][] }

export interface MediaModel { id: string; name: string; kind: "image" | "video"; size: number; quant: string | null; width: number; height: number; multiple: number; steps: number; missing: boolean; compat: Compat }
export interface MakeRequest { model: string; prompt: string; avoid: string; width: number | null; height: number | null; steps: number | null; seconds: number | null; seed: number | null }
export interface MakeProgress { id: string; stage: string; step: number; steps: number; etaSeconds: number | null; preview: number }
export interface Creation { id: string; kind: "image" | "video"; prompt: string; model: string; width: number; height: number; steps: number; seed: number; seconds: number; file: string; createdAt: string }
export interface HearingStatus { ready: boolean; download: number }
export interface Skill { id: string; name: string; about: string; source: string; license: string; text: string; tokens: number; enabled: boolean; added: boolean }
export interface FoundSkills { source: string; license: string; skills: Skill[]; programs: string[] }
export interface Contact { host: string; why: string; times: number; at: string }
