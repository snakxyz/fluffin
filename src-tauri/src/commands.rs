// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::keys;
use muse_core::{
    app::*, backup::{self, Summary}, memory::Memory, update::UpdateInfo, bench::BenchResult, catalog::{recommend::Recommendation, *}, chat::*, diag, downloads::Job, error::*, hearing::{Heard, HearingStatus}, media::{Creation, MakeProgress, MakeRequest, MediaModel}, net::Contact, skills::{Found, Skill}, extensions::{Custom, Extension}, hardware::HardwareReport, perf::Sample,
    runtime::{install, RuntimeStatus}, reminders::{Reminder, Repeat}, settings::Settings, voice::VoiceStatus, workspaces::Workspace,
};
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

type M<'a> = State<'a, Arc<Muse>>;

macro_rules! expose {
    ($($name:ident),* $(,)?) => {
        pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
            tauri::generate_handler![$($name),*]
        }
    };
}
expose![
    app_info, get_settings, set_settings, get_hardware, scan_hardware, catalog_query, catalog_status, catalog_refresh, catalog_clear, recommendations, model_detail,
    plan_download, start_download, list_downloads, pause_download, resume_download, cancel_download, dismiss_download, runtime_status, start_ollama, stop_ollama, plan_llama, install_llama, setup_engine, cancel_install,
    voice_status, install_voice, cancel_voice_install, remove_voice, speak,
    list_extensions, add_extension, read_custom_extension, add_custom_extension, cancel_add_extension, enable_extension, set_extension_folder, remove_extension, answer_tool,
    local_models, load_model, warm_call, unload_model, remove_model, import_model, check_model_update, list_conversations, create_conversation, update_conversation, delete_conversation, delete_all_conversations,
    export_conversations, get_messages, send_message, regenerate, edit_message, stop_generation, active_chats, watch_performance, run_benchmark, cancel_benchmark, list_benchmarks, delete_benchmark,
    best_for, catalog_more, search_online, media_models, make_media, cancel_media, media_progress, list_creations, creation_file, creation_preview, save_creation, delete_creation,
    hearing_status, setup_hearing, start_hearing, stop_hearing, hear, list_skills, look_for_skills, add_skill, enable_skill, remove_skill, contacts, forget_contacts,
    check_update, logs, open_folder, export_diagnostics, open_link, pick_folder, list_workspaces, save_workspace, remove_workspace, open_workspace, undo_change, pick_llama_server,
    list_reminders, add_reminder, remove_reminder, finish_reminder, delay_reminder, read_document, key_problems, hide_little, little_height, open_chat, show_ear, ear_state, ear_shape, ear_level, hang_up, needs_pc, stop_pc, show_main, type_text,
    install_update, cancel_update, list_memories, add_memory, remove_memory, clear_memories, save_backup, pick_backup, restore_backup, marked_text, replace_text,
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    data_folder: String,
    webview: Option<String>,
    hosts: Vec<(&'static str, &'static str)>,
}

#[tauri::command]
fn app_info(m: M<'_>) -> AppInfo {
    AppInfo { version: VERSION, data_folder: m.paths.data.to_string_lossy().into(), webview: tauri::webview_version().ok(), hosts: muse_core::net::HOSTS.to_vec() }
}
#[tauri::command]
fn get_settings(m: M<'_>) -> Settings {
    m.settings.read().clone()
}
#[tauri::command]
async fn set_settings(app: AppHandle, m: M<'_>, settings: Settings) -> Result<Settings> {
    let settings = settings.validate()?;
    let before = m.settings.read().clone();
    keys::apply(&app, &settings)?;
    let s = match m.set_settings(settings) {
        Ok(s) => s,
        Err(e) => {
            let _ = keys::apply(&app, &before);
            return Err(e);
        }
    };
    keys::stay(&app, s.stay);
    if before.hide_from_capture != s.hide_from_capture {
        for w in app.webview_windows().values().filter(|w| w.label() != keys::EAR) {
            let _ = w.set_content_protected(s.hide_from_capture);
        }
    }
    Ok(s)
}

#[tauri::command]
fn get_hardware(m: M<'_>) -> Option<HardwareReport> {
    m.hardware()
}
#[tauri::command]
async fn scan_hardware(m: M<'_>, animate: bool) -> Result<HardwareReport> {
    m.scan(Duration::from_millis(if animate { 420 } else { 0 })).await
}

#[tauri::command]
async fn catalog_query(m: M<'_>, query: Query, context: Option<u32>) -> Result<QueryResult> {
    Ok(m.search(&query, context))
}
#[tauri::command]
fn catalog_status(m: M<'_>) -> Result<Status> {
    m.catalog.status()
}
#[tauri::command]
async fn catalog_refresh(m: M<'_>, force: bool) -> Result<Status> {
    let h = m.settings.read().auto_refresh_hours;
    if m.net.local_only() {
        return Err(Error::LocalOnly("the model registries".into()));
    }
    m.catalog.refresh(if force { 0 } else { h.max(1) }).await
}
#[tauri::command]
async fn catalog_clear(m: M<'_>) -> Result<()> {
    m.catalog.clear()
}
#[tauri::command]
async fn recommendations(m: M<'_>) -> Result<Vec<Recommendation>> {
    Ok(m.recommendations())
}
#[tauri::command]
async fn best_for(m: M<'_>, purpose: String) -> Result<Vec<Recommendation>> {
    Ok(m.best_for(&purpose))
}
#[tauri::command]
async fn catalog_more(m: M<'_>) -> Result<Status> {
    m.catalog.load_more().await
}
#[tauri::command]
async fn search_online(m: M<'_>, text: String) -> Result<usize> {
    m.catalog.search_online(&text).await
}
#[tauri::command]
async fn media_models(m: M<'_>) -> Result<Vec<MediaModel>> {
    m.media_models()
}
#[tauri::command]
async fn make_media(m: M<'_>, request: MakeRequest) -> Result<Creation> {
    m.make(request).await
}
#[tauri::command]
fn cancel_media(m: M<'_>) {
    m.cancel_install();
    m.media.cancel();
}
#[tauri::command]
fn media_progress(m: M<'_>) -> Option<MakeProgress> {
    m.media.progress()
}
#[tauri::command]
async fn list_creations(m: M<'_>) -> Result<Vec<Creation>> {
    m.media.list()
}
#[tauri::command]
async fn creation_file(m: M<'_>, id: String) -> Result<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(std::fs::read(m.media.file(&id)?)?))
}
#[tauri::command]
async fn creation_preview(m: M<'_>) -> Result<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(m.media.preview()?))
}
#[tauri::command]
async fn save_creation(app: AppHandle, m: M<'_>, id: String) -> Result<Option<String>> {
    let from = m.media.file(&id)?;
    let ext = from.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Save a copy").set_file_name(format!("muse-{}.{ext}", &id[..8.min(id.len())])).add_filter(&ext, &[&ext]).save_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(p) = path_of(rx.await.ok().flatten()) else { return Ok(None) };
    std::fs::copy(from, &p)?;
    Ok(Some(p.to_string_lossy().into()))
}
#[tauri::command]
async fn delete_creation(m: M<'_>, id: String) -> Result<()> {
    m.media.delete(&id)
}
#[tauri::command]
fn hearing_status(m: M<'_>) -> HearingStatus {
    m.hearing.status()
}
#[tauri::command]
async fn setup_hearing(m: M<'_>) -> Result<()> {
    m.setup_hearing().await
}
#[tauri::command]
async fn start_hearing(m: M<'_>) -> Result<()> {
    m.hearing.start().await
}
#[tauri::command]
async fn stop_hearing(m: M<'_>) -> Result<()> {
    m.hearing.stop().await;
    Ok(())
}
#[tauri::command]
async fn hear(m: M<'_>, request: tauri::ipc::Request<'_>) -> Result<Heard> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(b) => m.hearing.hear(b.clone()).await,
        _ => Err(Error::Invalid("That recording cannot be used.".into())),
    }
}
#[tauri::command]
async fn list_skills(m: M<'_>) -> Result<Vec<Skill>> {
    Ok(m.skills.list())
}
#[tauri::command]
async fn look_for_skills(m: M<'_>, address: String) -> Result<Found> {
    m.skills.look(&address).await
}
#[tauri::command]
async fn add_skill(m: M<'_>, id: String) -> Result<()> {
    m.skills.add(&id)
}
#[tauri::command]
async fn enable_skill(m: M<'_>, id: String, on: bool) -> Result<()> {
    m.skills.set_enabled(&id, on)
}
#[tauri::command]
async fn remove_skill(m: M<'_>, id: String) -> Result<()> {
    m.skills.remove(&id)
}
#[tauri::command]
fn contacts(m: M<'_>) -> Vec<Contact> {
    m.net.contacts()
}
#[tauri::command]
fn forget_contacts(m: M<'_>) {
    m.net.forget_contacts()
}
#[tauri::command]
async fn model_detail(m: M<'_>, key: String, context: Option<u32>, force: bool) -> Result<ModelDetail> {
    m.detail(&key, context, force).await
}

#[tauri::command]
async fn plan_download(m: M<'_>, key: String, variant: String, context: Option<u32>) -> Result<DownloadPlan> {
    m.plan_download(&key, &variant, context).await
}
#[tauri::command]
async fn start_download(m: M<'_>, key: String, variant: String, confirmed_bytes: u64) -> Result<Job> {
    m.start_download(&key, &variant, confirmed_bytes).await
}
#[tauri::command]
fn list_downloads(m: M<'_>) -> Vec<Job> {
    m.downloads.list()
}
#[tauri::command]
async fn pause_download(m: M<'_>, id: String) -> Result<()> {
    m.downloads.pause(&id)
}
#[tauri::command]
async fn resume_download(m: M<'_>, id: String) -> Result<()> {
    m.downloads.resume(&id)
}
#[tauri::command]
async fn cancel_download(m: M<'_>, id: String) -> Result<()> {
    m.downloads.cancel(&id)
}
#[tauri::command]
async fn dismiss_download(m: M<'_>, id: String) -> Result<()> {
    m.downloads.dismiss(&id)
}

#[tauri::command]
async fn runtime_status(m: M<'_>) -> Result<Vec<RuntimeStatus>> {
    Ok(m.runtime_status().await)
}
#[tauri::command]
async fn start_ollama(m: M<'_>) -> Result<()> {
    m.ollama.start().await
}
#[tauri::command]
async fn stop_ollama(m: M<'_>) -> Result<()> {
    m.ollama.stop().await
}
#[tauri::command]
async fn plan_llama(m: M<'_>) -> Result<install::Plan> {
    m.plan_llama().await
}
#[tauri::command]
async fn install_llama(m: M<'_>, version: String, build: String) -> Result<()> {
    m.install_llama(&version, &build).await
}
#[tauri::command]
async fn setup_engine(m: M<'_>) -> Result<()> {
    m.setup_engine().await
}
#[tauri::command]
fn cancel_install(m: M<'_>) {
    m.cancel_install()
}
#[tauri::command(async)]
fn list_extensions(m: M<'_>) -> Vec<Extension> {
    m.extensions.list()
}
#[tauri::command]
async fn add_extension(m: M<'_>, id: String, folder: Option<String>) -> Result<()> {
    m.extensions.add(&id, folder).await
}
#[tauri::command(async)]
fn read_custom_extension(m: M<'_>, text: String) -> Result<Vec<Custom>> {
    m.extensions.read_custom(&text)
}
#[tauri::command]
async fn add_custom_extension(m: M<'_>, text: String, confirmed: Vec<String>) -> Result<()> {
    m.extensions.add_custom(&text, &confirmed).await
}
#[tauri::command]
fn cancel_add_extension(m: M<'_>) {
    m.extensions.cancel_add()
}
#[tauri::command]
async fn enable_extension(m: M<'_>, id: String, on: bool) -> Result<()> {
    m.extensions.set_enabled(&id, on).await
}
#[tauri::command]
async fn set_extension_folder(m: M<'_>, id: String, folder: String) -> Result<()> {
    m.extensions.set_folder(&id, &folder).await
}
#[tauri::command]
async fn remove_extension(m: M<'_>, id: String) -> Result<()> {
    m.extensions.remove(&id).await
}
#[tauri::command]
fn answer_tool(m: M<'_>, step: String, answer: Answer) -> Result<()> {
    m.chats.answer(&step, answer)
}
#[tauri::command]
fn voice_status(m: M<'_>) -> VoiceStatus {
    m.voice.status()
}
#[tauri::command]
async fn install_voice(m: M<'_>) -> Result<()> {
    m.voice.install().await
}
#[tauri::command]
fn cancel_voice_install(m: M<'_>) {
    m.voice.cancel_install()
}
#[tauri::command]
async fn remove_voice(m: M<'_>) -> Result<()> {
    m.voice.remove()
}
#[tauri::command]
async fn speak(m: M<'_>, text: String, voice: String, lang: String, speed: f32) -> Result<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(m.voice.speak(&text, &voice, &lang, speed).await?))
}
#[tauri::command]
async fn local_models(m: M<'_>) -> Result<LocalModels> {
    Ok(m.local_models().await)
}
#[tauri::command]
async fn load_model(m: M<'_>, reference: String, context: Option<u32>) -> Result<()> {
    m.load_model(&reference, context).await
}
#[tauri::command]
async fn warm_call(m: M<'_>, id: String) -> Result<()> {
    m.warm(&id).await
}
#[tauri::command]
async fn unload_model(m: M<'_>, reference: String) -> Result<()> {
    m.unload_model(&reference).await
}
#[tauri::command]
async fn remove_model(m: M<'_>, reference: String) -> Result<u64> {
    m.remove_model(&reference).await
}
#[tauri::command]
async fn check_model_update(m: M<'_>, reference: String) -> Result<bool> {
    m.has_update(&reference).await
}
#[tauri::command]
async fn import_model(app: AppHandle, m: M<'_>) -> Result<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Import a model").add_filter("GGUF model", &["gguf"]).pick_file(move |f| {
        let _ = tx.send(f);
    });
    match path_of(rx.await.ok().flatten()) {
        Some(p) => Ok(Some(m.import_model(&p)?.name)),
        None => Ok(None),
    }
}

#[tauri::command]
async fn list_conversations(m: M<'_>, search: String) -> Result<Vec<Conversation>> {
    m.chats.list(&search)
}
#[tauri::command]
async fn create_conversation(m: M<'_>, workspace: Option<String>, model: Option<String>, params: ChatParams) -> Result<Conversation> {
    m.chats.create_in(workspace, model, params)
}
#[tauri::command]
async fn list_workspaces(m: M<'_>) -> Result<Vec<Workspace>> {
    m.workspaces.list()
}
#[tauri::command]
async fn save_workspace(m: M<'_>, workspace: Workspace) -> Result<Workspace> {
    m.workspaces.save(workspace)
}
#[tauri::command]
async fn remove_workspace(m: M<'_>, id: String) -> Result<()> {
    m.workspaces.remove(&id)
}
#[tauri::command]
async fn open_workspace(app: AppHandle, m: M<'_>, id: String) -> Result<()> {
    let w = m.workspaces.get(&id)?;
    if w.missing {
        return Err(Error::NotFound(format!("The folder is not there: {}", w.folder)));
    }
    app.opener().open_path(w.folder, None::<&str>).map_err(|e| Error::Runtime(format!("The folder could not be opened: {e}")))
}
#[tauri::command]
async fn undo_change(m: M<'_>, message: String, step: String) -> Result<Vec<Step>> {
    m.chats.undo_change(&message, &step)
}
#[tauri::command]
async fn update_conversation(m: M<'_>, id: String, title: Option<String>, model: Option<String>, params: Option<ChatParams>) -> Result<Conversation> {
    m.chats.update(&id, title, model, params)
}
#[tauri::command]
async fn delete_conversation(m: M<'_>, id: String) -> Result<()> {
    m.chats.delete(&id)
}
#[tauri::command]
async fn delete_all_conversations(m: M<'_>) -> Result<usize> {
    m.chats.delete_all()
}
#[tauri::command]
async fn get_messages(m: M<'_>, id: String) -> Result<Vec<Message>> {
    m.chats.messages(&id)
}
#[tauri::command]
async fn send_message(m: M<'_>, request: SendRequest) -> Result<(Message, Message)> {
    m.send(request)
}
#[tauri::command]
async fn regenerate(m: M<'_>, id: String) -> Result<Message> {
    m.regenerate(&id)
}
#[tauri::command]
async fn edit_message(m: M<'_>, id: String, content: String) -> Result<Message> {
    m.edit_message(&id, &content)
}
#[tauri::command]
fn stop_generation(m: M<'_>, id: String) {
    m.chats.stop(&id)
}
#[tauri::command]
fn active_chats(m: M<'_>) -> Vec<String> {
    m.chats.active_ids()
}
#[tauri::command]
async fn export_conversations(app: AppHandle, m: M<'_>, id: Option<String>, format: String) -> Result<Option<String>> {
    let text = m.chats.export(id.as_deref(), &format)?;
    let ext = if format == "json" { "json" } else { "md" };
    save_text(&app, "Export conversations", &format!("muse-conversations.{ext}"), ext, text).await
}

#[tauri::command]
fn watch_performance(m: M<'_>, on: bool) -> Vec<Sample> {
    m.watch_performance(on)
}
#[tauri::command]
async fn run_benchmark(m: M<'_>, models: Vec<String>, protocol: String) -> Result<Vec<BenchResult>> {
    m.run_benchmark(models, &protocol).await
}
#[tauri::command]
fn cancel_benchmark(m: M<'_>) {
    m.cancel_benchmark()
}
#[tauri::command]
async fn list_benchmarks(m: M<'_>) -> Result<Vec<BenchResult>> {
    m.bench.list()
}
#[tauri::command]
async fn delete_benchmark(m: M<'_>, id: Option<String>) -> Result<()> {
    match id {
        Some(i) => m.bench.delete(&i),
        None => m.bench.clear(),
    }
}

#[tauri::command]
async fn check_update(m: M<'_>) -> Result<UpdateInfo> {
    m.check_update().await
}
#[tauri::command]
async fn logs(m: M<'_>) -> Result<Vec<String>> {
    diag::tail(&m.logs_dir(), 300)
}
#[tauri::command]
async fn export_diagnostics(app: AppHandle, m: M<'_>) -> Result<Option<String>> {
    let text = m.diagnostics().await?;
    save_text(&app, "Save diagnostics", "muse-diagnostics.json", "json", text).await
}
#[tauri::command]
async fn open_folder(app: AppHandle, m: M<'_>, which: String) -> Result<()> {
    let p = match which.as_str() {
        "logs" => m.logs_dir(),
        "data" => m.paths.data.clone(),
        "models" => m.settings.read().models_dir.clone().into(),
        _ => return Err(Error::Invalid("Unknown folder.".into())),
    };
    std::fs::create_dir_all(&p)?;
    app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| Error::Runtime(format!("The folder could not be opened: {e}")))
}

#[tauri::command]
async fn open_link(app: AppHandle, url: String) -> Result<()> {
    let u = url::Url::parse(&url).ok().filter(|u| matches!(u.scheme(), "https" | "http") && u.host_str().is_some() && u.username().is_empty() && u.password().is_none());
    let u = u.ok_or_else(|| Error::Invalid("Only web links can be opened.".into()))?;
    app.opener().open_url(u.as_str(), None::<&str>).map_err(|e| Error::Runtime(format!("The link could not be opened: {e}")))
}

fn path_of(f: Option<FilePath>) -> Option<std::path::PathBuf> {
    f.and_then(|f| f.into_path().ok())
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Choose a folder").pick_folder(move |f| {
        let _ = tx.send(f);
    });
    path_of(rx.await.ok().flatten()).map(|p| p.to_string_lossy().into())
}
#[tauri::command]
async fn pick_llama_server(app: AppHandle) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let d = app.dialog().file().set_title("Choose llama-server");
    let d = if cfg!(windows) { d.add_filter("llama-server", &["exe"]) } else { d };
    d.pick_file(move |f| {
        let _ = tx.send(f);
    });
    path_of(rx.await.ok().flatten()).map(|p| p.to_string_lossy().into())
}

async fn save_text(app: &AppHandle, title: &str, name: &str, ext: &str, text: String) -> Result<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(title).set_file_name(name).add_filter(ext, &[ext]).save_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(p) = path_of(rx.await.ok().flatten()) else { return Ok(None) };
    std::fs::write(&p, text)?;
    Ok(Some(p.to_string_lossy().into()))
}

#[tauri::command]
fn key_problems(app: AppHandle) -> Vec<String> {
    keys::problems(&app)
}
#[tauri::command]
fn hide_little(app: AppHandle) {
    keys::hide_little(&app);
}
#[tauri::command]
fn little_height(app: AppHandle, height: f64) {
    keys::little_height(&app, height);
}
#[tauri::command]
fn open_chat(app: AppHandle, id: String) {
    keys::hide_little(&app);
    keys::reveal(&app);
    let _ = app.emit_to("main", "chat:open", id);
}
#[tauri::command]
async fn show_ear(app: AppHandle, state: Option<String>) {
    keys::ear(&app, state);
}
#[tauri::command]
fn ear_state(app: AppHandle) -> Option<String> {
    keys::ear_state(&app)
}
#[tauri::command]
fn ear_shape(app: AppHandle, shape: [f64; 4]) {
    keys::ear_shape(&app, shape);
}
#[tauri::command]
fn hang_up(app: AppHandle) {
    let _ = app.emit_to("main", "call:end", ());
}
#[tauri::command]
fn needs_pc(text: String) -> bool {
    muse_core::maker::asks_for_the_pc(&text)
}
#[tauri::command]
fn ear_level(app: AppHandle, level: f32) {
    let _ = app.emit_to(keys::EAR, "ear:level", level.clamp(0.0, 1.0));
}
#[tauri::command]
fn stop_pc(app: AppHandle) {
    keys::stop_pc(&app);
}
#[tauri::command]
fn show_main(app: AppHandle) {
    keys::ear(&app, None);
    keys::reveal(&app);
}
#[tauri::command]
async fn type_text(app: AppHandle, text: String) -> Result<()> {
    tokio::task::spawn_blocking(move || keys::type_text(&app, &text)).await.map_err(|e| Error::Runtime(e.to_string()))?
}

#[tauri::command]
async fn read_document(request: tauri::ipc::Request<'_>) -> Result<muse_core::documents::Document> {
    let bad = || Error::Invalid("That file cannot be used.".into());
    let name = request.headers().get("name").and_then(|v| v.to_str().ok()).ok_or_else(bad)?;
    let name = url::form_urlencoded::parse(format!("n={name}").as_bytes()).next().map(|x| x.1.into_owned()).ok_or_else(bad)?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err(bad()) };
    let bytes = bytes.clone();
    tokio::task::spawn_blocking(move || muse_core::documents::read(&name, &bytes)).await.map_err(|e| Error::Runtime(e.to_string()))?
}

#[tauri::command]
fn list_reminders(m: M<'_>) -> Result<Vec<Reminder>> {
    m.reminders.list()
}
#[tauri::command]
fn add_reminder(m: M<'_>, text: String, at: String, repeat: Repeat) -> Result<Reminder> {
    let at = chrono::DateTime::parse_from_rfc3339(&at).map_err(|_| Error::Invalid("That is not a time.".into()))?;
    m.reminders.add(&text, at.to_utc(), repeat)
}
#[tauri::command]
fn remove_reminder(m: M<'_>, id: String) -> Result<()> {
    m.reminders.remove(&id)
}
#[tauri::command]
fn finish_reminder(m: M<'_>, id: String) -> Result<()> {
    m.reminders.done(&id)
}
#[tauri::command]
fn delay_reminder(m: M<'_>, id: String, minutes: u32) -> Result<()> {
    m.reminders.later(&id, minutes)
}

#[tauri::command]
async fn install_update(app: AppHandle, m: M<'_>) -> Result<()> {
    if !cfg!(windows) {
        return Err(Error::Invalid("Fluffin can only update itself on Windows.".into()));
    }
    let file = m.download_update().await?;
    std::process::Command::new(&file).args(["/P", "/R", "/UPDATE"]).spawn().map_err(|e| Error::Runtime(format!("The new version could not be started: {e}")))?;
    app.exit(0);
    Ok(())
}
#[tauri::command]
fn cancel_update(m: M<'_>) {
    m.cancel_update()
}
#[tauri::command]
async fn list_memories(m: M<'_>) -> Result<Vec<Memory>> {
    m.chats.memories.list()
}
#[tauri::command]
async fn add_memory(m: M<'_>, text: String) -> Result<Memory> {
    m.chats.memories.add(&text)
}
#[tauri::command]
async fn remove_memory(m: M<'_>, id: String) -> Result<()> {
    m.chats.memories.remove(&id)
}
#[tauri::command]
async fn clear_memories(m: M<'_>) -> Result<usize> {
    m.chats.memories.clear()
}

#[derive(Default)]
pub struct Picked(parking_lot::Mutex<Option<std::path::PathBuf>>);

#[tauri::command]
async fn save_backup(app: AppHandle, m: M<'_>) -> Result<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let name = format!("Fluffin {}.{}", chrono::Local::now().format("%Y-%m-%d"), backup::EXTENSION);
    app.dialog().file().set_title("Save a backup").set_file_name(name).add_filter("Fluffin backup", &[backup::EXTENSION]).save_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(p) = path_of(rx.await.ok().flatten()) else { return Ok(None) };
    let (me, to) = (m.inner().clone(), p.clone());
    tokio::task::spawn_blocking(move || me.save_backup(&to)).await.map_err(|e| Error::Runtime(e.to_string()))??;
    Ok(Some(p.to_string_lossy().into()))
}
#[tauri::command]
async fn pick_backup(app: AppHandle, picked: State<'_, Picked>) -> Result<Option<Summary>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Choose a backup").add_filter("Fluffin backup", &[backup::EXTENSION]).pick_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(p) = path_of(rx.await.ok().flatten()) else { return Ok(None) };
    let s = backup::look(&p)?;
    *picked.0.lock() = Some(p);
    Ok(Some(s))
}
#[tauri::command]
async fn restore_backup(app: AppHandle, m: M<'_>, picked: State<'_, Picked>, settings: bool) -> Result<Summary> {
    let p = picked.0.lock().take().ok_or_else(|| Error::Invalid("Choose a backup first.".into()))?;
    let me = m.inner().clone();
    let (sum, mut saved) = tokio::task::spawn_blocking(move || me.restore_backup(&p)).await.map_err(|e| Error::Runtime(e.to_string()))??;
    if settings {
        let now = m.settings.read().clone();
        if keys::apply(&app, &saved).is_err() {
            (saved.pombo_key, saved.talk_key, saved.text_key) = (now.pombo_key, now.talk_key, now.text_key);
        }
        set_settings(app.clone(), m, saved).await?;
    }
    Ok(sum)
}

#[tauri::command]
fn marked_text(app: AppHandle) -> Option<keys::Marked> {
    keys::take_marked(&app)
}
#[tauri::command]
async fn replace_text(app: AppHandle, text: String) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        let r = keys::replace_marked(&app, &text);
        if r.is_err() {
            keys::show_little(&app);
        }
        r
    }).await.map_err(|e| Error::Runtime(e.to_string()))?
}
