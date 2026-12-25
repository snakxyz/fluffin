//! The complete list of things the interface can ask for. Each command is a thin,
//! typed wrapper: validation and all real work live in muse-core.
use muse_core::{
    app::*, bench::BenchResult, catalog::{recommend::Recommendation, *}, chat::*, diag, downloads::Job, error::*, extensions::{Custom, Extension}, hardware::HardwareReport, perf::Sample,
    runtime::{install, RuntimeStatus}, settings::Settings, voice::VoiceStatus,
};
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

type M<'a> = State<'a, Arc<Muse>>;

/// Defines the commands and the handler from one list, so neither can miss an entry.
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
    local_models, load_model, unload_model, remove_model, import_model, check_model_update, list_conversations, create_conversation, update_conversation, delete_conversation, delete_all_conversations,
    export_conversations, get_messages, send_message, regenerate, edit_message, stop_generation, active_chats, watch_performance, run_benchmark, cancel_benchmark, list_benchmarks, delete_benchmark,
    check_update, logs, open_folder, export_diagnostics, open_link, pick_folder, pick_llama_server,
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
async fn set_settings(m: M<'_>, settings: Settings) -> Result<Settings> {
    m.set_settings(settings)
}

// Hardware
#[tauri::command]
fn get_hardware(m: M<'_>) -> Option<HardwareReport> {
    m.hardware()
}
#[tauri::command]
async fn scan_hardware(m: M<'_>, animate: bool) -> Result<HardwareReport> {
    m.scan(Duration::from_millis(if animate { 420 } else { 0 })).await
}

// Catalogue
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
async fn model_detail(m: M<'_>, key: String, context: Option<u32>, force: bool) -> Result<ModelDetail> {
    m.detail(&key, context, force).await
}

// Downloads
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

// Runtimes and local models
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
/// Raw 16-bit samples, so a long sentence does not travel as text.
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
/// The path comes from the system file dialog, never from the interface.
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

// Chat
#[tauri::command]
async fn list_conversations(m: M<'_>, search: String) -> Result<Vec<Conversation>> {
    m.chats.list(&search)
}
#[tauri::command]
async fn create_conversation(m: M<'_>, model: Option<String>, params: ChatParams) -> Result<Conversation> {
    m.chats.create(model, params)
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

// Performance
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
/// Deletes one result, or all of them when no id is given.
#[tauri::command]
async fn delete_benchmark(m: M<'_>, id: Option<String>) -> Result<()> {
    match id {
        Some(i) => m.bench.delete(&i),
        None => m.bench.clear(),
    }
}

// Application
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
/// Opens one of three known folders. The interface cannot name an arbitrary path.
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

/// Links in model cards and chat replies are untrusted: only plain web links are opened,
/// and always in the user's browser.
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
