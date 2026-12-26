#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod commands;
mod keys;

use muse_core::{app::*, catalog::Endpoints, diag, events::EventSink};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_notification::NotificationExt;

struct Window(AppHandle);
impl EventSink for Window {
    fn emit(&self, event: &str, payload: serde_json::Value) {
        if let Err(e) = self.0.emit(event, payload) {
            tracing::warn!("event {event} was not delivered: {e}");
        }
    }
    fn notify(&self, title: &str, body: &str) {
        let focused = self.0.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false);
        if !focused {
            let _ = self.0.notification().builder().title(title).body(body).show();
        }
    }
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            keys::reveal(app);
        }))
        .plugin(keys::plugin())
        .manage(keys::Keys::default())
        .on_window_event(keys::window_event)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(commands::handler())
        .setup(|app| {
            let data = app.path().app_local_data_dir()?;
            diag::init(&data.join("logs"))?;
            let default_models = app.path().home_dir()?.join("Muse AI").join("Models");
            let sink = Arc::new(Window(app.handle().clone()));
            let muse = tauri::async_runtime::block_on(async { Muse::new(Paths { data, default_models }, sink, Endpoints::default(), false) })
                .map_err(|e| {
                    tracing::error!("start-up failed: {e}");
                    e
                })?;
            tracing::info!("Muse AI {VERSION} started");
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_content_protected(muse.settings.read().hide_from_capture);
            }
            let settings = muse.settings.read().clone();
            app.manage(muse);
            keys::start(app.handle(), &settings);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Muse AI could not start its window");
    app.run(|app, e| {
        if let RunEvent::Exit = e {
            if let Some(m) = app.try_state::<Arc<Muse>>() {
                m.shutdown();
            }
        }
    });
}
