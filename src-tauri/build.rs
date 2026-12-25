/// Listing the commands here makes Tauri require an explicit permission for each one.
const COMMANDS: &[&str] = &[
    "app_info", "get_settings", "set_settings", "get_hardware", "scan_hardware", "catalog_query", "catalog_status", "catalog_refresh", "catalog_clear", "recommendations", "model_detail",
    "plan_download", "start_download", "list_downloads", "pause_download", "resume_download", "cancel_download", "dismiss_download", "runtime_status", "start_ollama", "stop_ollama", "plan_llama", "install_llama", "setup_engine", "cancel_install",
    "list_extensions", "add_extension", "read_custom_extension", "add_custom_extension", "cancel_add_extension", "enable_extension", "set_extension_folder", "remove_extension", "answer_tool",
    "voice_status", "install_voice", "cancel_voice_install", "remove_voice", "speak",
    "local_models", "load_model", "unload_model", "remove_model", "import_model", "check_model_update", "list_conversations", "create_conversation", "update_conversation", "delete_conversation", "delete_all_conversations",
    "export_conversations", "get_messages", "send_message", "regenerate", "edit_message", "stop_generation", "active_chats", "watch_performance", "run_benchmark", "cancel_benchmark", "list_benchmarks", "delete_benchmark",
    "check_update", "logs", "open_folder", "export_diagnostics", "open_link", "pick_folder", "pick_llama_server",
];

fn main() {
    let attrs = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attrs).expect("tauri build step failed");
}
