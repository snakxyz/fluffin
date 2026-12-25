import { invoke } from "@tauri-apps/api/core";
import type * as T from "./types";

export interface ApiError { kind: string; message: string }
export const errorText = (e: unknown): string => (typeof e === "string" ? e : ((e as ApiError)?.message ?? "Something went wrong."));

const call = <R>(cmd: string, args?: Record<string, unknown>) => invoke<R>(cmd, args);

export const api = {
  appInfo: () => call<T.AppInfo>("app_info"),
  settings: () => call<T.Settings>("get_settings"),
  saveSettings: (settings: T.Settings) => call<T.Settings>("set_settings", { settings }),
  hardware: () => call<T.Hardware | null>("get_hardware"),
  scan: (animate: boolean) => call<T.Hardware>("scan_hardware", { animate }),

  query: (query: T.Query, context?: number) => call<T.QueryResult>("catalog_query", { query, context }),
  catalogStatus: () => call<T.CatalogStatus>("catalog_status"),
  catalogRefresh: (force: boolean) => call<T.CatalogStatus>("catalog_refresh", { force }),
  catalogClear: () => call<void>("catalog_clear"),
  recommendations: () => call<T.Recommendation[]>("recommendations"),
  detail: (key: string, context: number | undefined, force: boolean) => call<T.ModelDetail>("model_detail", { key, context, force }),

  planDownload: (key: string, variant: string, context?: number) => call<T.DownloadPlan>("plan_download", { key, variant, context }),
  startDownload: (key: string, variant: string, confirmedBytes: number) => call<T.Job>("start_download", { key, variant, confirmedBytes }),
  downloads: () => call<T.Job[]>("list_downloads"),
  pauseDownload: (id: string) => call<void>("pause_download", { id }),
  resumeDownload: (id: string) => call<void>("resume_download", { id }),
  cancelDownload: (id: string) => call<void>("cancel_download", { id }),
  dismissDownload: (id: string) => call<void>("dismiss_download", { id }),

  runtimes: () => call<T.RuntimeStatus[]>("runtime_status"),
  startOllama: () => call<void>("start_ollama"),
  stopOllama: () => call<void>("stop_ollama"),
  planLlama: () => call<T.LlamaPlan>("plan_llama"),
  installLlama: (version: string, build: string) => call<void>("install_llama", { version, build }),
  setupEngine: () => call<void>("setup_engine"),
  cancelInstall: () => call<void>("cancel_install"),
  voiceStatus: () => call<T.VoiceStatus>("voice_status"),
  installVoice: () => call<void>("install_voice"),
  cancelVoiceInstall: () => call<void>("cancel_voice_install"),
  removeVoice: () => call<void>("remove_voice"),
  speak: (text: string, voice: string, lang: string, speed: number) => call<ArrayBuffer>("speak", { text, voice, lang, speed }),
  localModels: () => call<T.LocalModels>("local_models"),
  load: (reference: string, context?: number) => call<void>("load_model", { reference, context }),
  unload: (reference: string) => call<void>("unload_model", { reference }),
  remove: (reference: string) => call<number>("remove_model", { reference }),
  importModel: () => call<string | null>("import_model"),
  checkModelUpdate: (reference: string) => call<boolean>("check_model_update", { reference }),

  conversations: (search: string) => call<T.Conversation[]>("list_conversations", { search }),
  createConversation: (model: string | null, params: T.ChatParams) => call<T.Conversation>("create_conversation", { model, params }),
  updateConversation: (id: string, p: { title?: string; model?: string; params?: T.ChatParams }) => call<T.Conversation>("update_conversation", { id, ...p }),
  deleteConversation: (id: string) => call<void>("delete_conversation", { id }),
  deleteAllConversations: () => call<number>("delete_all_conversations"),
  exportConversations: (id: string | null, format: "json" | "markdown") => call<string | null>("export_conversations", { id, format }),
  messages: (id: string) => call<T.Message[]>("get_messages", { id }),
  send: (conversationId: string, content: string, images: string[]) => call<[T.Message, T.Message]>("send_message", { request: { conversationId, content, images } }),
  regenerate: (id: string) => call<T.Message>("regenerate", { id }),
  editMessage: (id: string, content: string) => call<T.Message>("edit_message", { id, content }),
  stop: (id: string) => call<void>("stop_generation", { id }),
  activeChats: () => call<string[]>("active_chats"),

  watchPerformance: (on: boolean) => call<T.Sample[]>("watch_performance", { on }),
  benchmark: (models: string[], protocol: string) => call<T.BenchResult[]>("run_benchmark", { models, protocol }),
  cancelBenchmark: () => call<void>("cancel_benchmark"),
  benchmarks: () => call<T.BenchResult[]>("list_benchmarks"),
  deleteBenchmark: (id: string | null) => call<void>("delete_benchmark", { id }),

  checkUpdate: () => call<T.UpdateInfo>("check_update"),
  logs: () => call<string[]>("logs"),
  openFolder: (which: "logs" | "data" | "models") => call<void>("open_folder", { which }),
  exportDiagnostics: () => call<string | null>("export_diagnostics"),
  openLink: (url: string) => call<void>("open_link", { url }),
  pickFolder: () => call<string | null>("pick_folder"),
  pickLlamaServer: () => call<string | null>("pick_llama_server"),
};
