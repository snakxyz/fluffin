// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
const COMMANDS: &[&str] = &[
    "app_info", "get_settings", "set_settings", "get_hardware", "scan_hardware", "catalog_query", "catalog_status", "catalog_refresh", "catalog_clear", "recommendations", "model_detail",
    "plan_download", "start_download", "list_downloads", "pause_download", "resume_download", "cancel_download", "dismiss_download", "runtime_status", "start_ollama", "stop_ollama", "plan_llama", "install_llama", "setup_engine", "cancel_install",
    "list_extensions", "add_extension", "read_custom_extension", "add_custom_extension", "cancel_add_extension", "enable_extension", "set_extension_folder", "remove_extension", "answer_tool",
    "voice_status", "install_voice", "cancel_voice_install", "remove_voice", "speak",
    "local_models", "load_model", "warm_call", "list_workspaces", "save_workspace", "remove_workspace", "open_workspace", "undo_change", "unload_model", "remove_model", "import_model", "check_model_update", "list_conversations", "create_conversation", "update_conversation", "delete_conversation", "delete_all_conversations",
    "export_conversations", "get_messages", "send_message", "regenerate", "edit_message", "stop_generation", "active_chats", "watch_performance", "run_benchmark", "cancel_benchmark", "list_benchmarks", "delete_benchmark",
    "best_for", "catalog_more", "search_online", "media_models", "make_media", "cancel_media", "media_progress", "list_creations", "creation_file", "creation_preview", "save_creation", "delete_creation", "hearing_status", "setup_hearing", "start_hearing", "stop_hearing", "hear", "list_skills", "look_for_skills", "add_skill", "enable_skill", "remove_skill", "contacts", "forget_contacts",
    "check_update", "logs", "open_folder", "export_diagnostics", "open_link", "pick_folder", "pick_llama_server",
    "list_reminders", "add_reminder", "remove_reminder", "finish_reminder", "delay_reminder", "read_document", "key_problems", "hide_little", "little_height", "open_chat", "show_ear", "ear_state", "ear_shape", "ear_level", "hang_up", "needs_pc", "stop_pc", "show_main", "type_text",
    "install_update", "cancel_update", "list_memories", "add_memory", "remove_memory", "clear_memories", "save_backup", "pick_backup", "restore_backup", "marked_text", "replace_text",
];

fn main() {
    let attrs = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attrs).expect("tauri build step failed");
}
