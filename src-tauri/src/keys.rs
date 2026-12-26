use enigo::{Enigo, Keyboard};
use muse_core::{app::Muse, error::*, settings::Settings};
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    plugin::TauriPlugin,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent, Wry,
};
use tauri_plugin_global_shortcut::{Builder, Code, GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

pub const LITTLE: &str = "pombo";
const EAR: &str = "ear";
const WIDTH: f64 = 600.0;
const BLINK: Duration = Duration::from_millis(400);
const PERMIT: Duration = Duration::from_secs(120);
const LONGEST: usize = 8000;

#[derive(Default)]
pub struct Keys(Mutex<State>);
#[derive(Default)]
struct State {
    little: Option<Shortcut>,
    talk: Option<Shortcut>,
    held: bool,
    permit: Option<Instant>,
    problems: Vec<String>,
    left: Option<Instant>,
}

pub fn parse(s: &str) -> Result<Shortcut> {
    let k: Shortcut = s.parse().map_err(|_| Error::Invalid(format!("\"{s}\" is not a key combination.")))?;
    if k.mods.is_empty() && !is_function(k.key) {
        return Err(Error::Invalid("Use Ctrl, Alt or Shift together with another key, so normal typing still works.".into()));
    }
    Ok(k)
}
fn is_function(c: Code) -> bool {
    let name = c.to_string();
    name.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok())
}

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new().with_handler(pressed).build()
}

fn pressed(app: &AppHandle, key: &Shortcut, e: ShortcutEvent) {
    let keys = app.state::<Keys>();
    let mut s = keys.0.lock();
    let down = e.state() == ShortcutState::Pressed;
    if s.little.as_ref() == Some(key) {
        drop(s);
        if down {
            let app = app.clone();
            std::thread::spawn(move || toggle_little(&app));
        }
    } else if s.talk.as_ref() == Some(key) && s.held != down {
        s.held = down;
        if down {
            s.permit = Some(Instant::now());
        }
        drop(s);
        let _ = app.emit_to("main", "talk:key", down);
    }
}

pub fn apply(app: &AppHandle, s: &Settings) -> Result<()> {
    let read = |k: &Option<String>| k.as_deref().map(parse).transpose();
    let (little, talk) = (read(&s.pombo_key)?, read(&s.talk_key)?);
    if little.is_some() && little == talk {
        return Err(Error::Invalid("Pombo's window and talk to type need different keys.".into()));
    }
    let keys = app.state::<Keys>();
    let (was_little, was_talk) = { let k = keys.0.lock(); (k.little, k.talk) };
    if (was_little, was_talk) == (little, talk) {
        return Ok(());
    }
    let g = app.global_shortcut();
    let old: Vec<_> = [was_little, was_talk].into_iter().flatten().collect();
    for k in &old {
        let _ = g.unregister(*k);
    }
    let mut done = vec![];
    for (k, name) in [(little, &s.pombo_key), (talk, &s.talk_key)] {
        let Some(k) = k else { continue };
        if let Err(e) = g.register(k) {
            tracing::warn!("key {name:?} was refused: {e}");
            for d in done {
                let _ = g.unregister(d);
            }
            for o in old {
                let _ = g.register(o);
            }
            return Err(Error::Invalid(format!("{} is already used by another program. Choose other keys.", name.as_deref().unwrap_or_default())));
        }
        done.push(k);
    }
    let mut k = keys.0.lock();
    k.little = little;
    k.talk = talk;
    k.held = false;
    k.problems.clear();
    Ok(())
}

pub fn start(app: &AppHandle, s: &Settings) {
    for one in [Settings { talk_key: None, ..s.clone() }, s.clone()] {
        if let Err(e) = apply(app, &one) {
            app.state::<Keys>().0.lock().problems.push(e.to_string());
            break;
        }
    }
    stay(app, s.stay);
}
pub fn problems(app: &AppHandle) -> Vec<String> {
    app.state::<Keys>().0.lock().problems.clone()
}

pub fn reveal(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn floating(app: &AppHandle, label: &str, width: f64, height: f64, takes_focus: bool) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window(label) {
        return Ok(w);
    }
    let hidden = app.try_state::<Arc<Muse>>().is_some_and(|m| m.settings.read().hide_from_capture);
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("index.html#{label}").into()))
        .title("Pombo")
        .inner_size(width, height)
        .resizable(false)
        .decorations(false)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(takes_focus)
        .focusable(takes_focus)
        .visible(false)
        .content_protected(hidden)
        .build()
}
fn place(w: &WebviewWindow, width: f64, height: f64, down: f64) {
    let screen = w.cursor_position().ok().and_then(|p| w.monitor_from_point(p.x, p.y).ok().flatten()).or_else(|| w.primary_monitor().ok().flatten());
    if let Some(m) = screen {
        let (area, scale) = (m.work_area(), m.scale_factor());
        let x = area.position.x + ((area.size.width as f64 - width * scale) / 2.0) as i32;
        let y = area.position.y + ((area.size.height as f64 - height * scale) * down) as i32;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
}
fn toggle_little(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LITTLE) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            return;
        }
    }
    if app.state::<Keys>().0.lock().left.take().is_some_and(|t| t.elapsed() < BLINK) {
        return;
    }
    match floating(app, LITTLE, WIDTH, 112.0, true) {
        Ok(w) => {
            place(&w, WIDTH, 112.0, 0.24);
            let _ = w.show();
            let _ = w.set_focus();
            let _ = w.emit_to(LITTLE, "little:open", ());
        }
        Err(e) => tracing::error!("Pombo's window did not open: {e}"),
    }
}
pub fn little_height(app: &AppHandle, height: f64) {
    if let (Some(w), true) = (app.get_webview_window(LITTLE), height.is_finite()) {
        let _ = w.set_size(LogicalSize::new(WIDTH, height.clamp(96.0, 520.0)));
    }
}
pub fn hide_little(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LITTLE) {
        let _ = w.hide();
    }
}

pub fn ear(app: &AppHandle, state: Option<String>) {
    match state {
        None => {
            if let Some(w) = app.get_webview_window(EAR) {
                let _ = w.hide();
            }
        }
        Some(s) => match floating(app, EAR, 250.0, 56.0, false) {
            Ok(w) => {
                place(&w, 250.0, 56.0, 0.94);
                let _ = w.show();
                let _ = w.emit_to(EAR, "ear:state", s);
            }
            Err(e) => tracing::error!("the listening sign did not open: {e}"),
        },
    }
}

pub fn type_text(app: &AppHandle, text: &str) -> Result<()> {
    let allowed = app.state::<Keys>().0.lock().permit.take().is_some_and(|t| t.elapsed() < PERMIT);
    if !allowed {
        return Err(Error::Invalid("Hold the talk key first.".into()));
    }
    let text = typed(text);
    if text.is_empty() {
        return Ok(());
    }
    let_go();
    let bad = |e: String| Error::Runtime(format!("Windows did not accept the text: {e}"));
    let mut keyboard = Enigo::new(&enigo::Settings::default()).map_err(|e| bad(e.to_string()))?;
    let sent = keyboard.text(&text).map_err(|e| bad(e.to_string()));
    #[cfg(not(windows))]
    std::thread::sleep(Duration::from_millis(400));
    sent
}
fn typed(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect()
}
#[cfg(windows)]
fn let_go() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT};
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN].iter().any(|k| unsafe { GetAsyncKeyState(*k as i32) } < 0) {
        std::thread::sleep(Duration::from_millis(15));
    }
}
#[cfg(not(windows))]
fn let_go() {
    std::thread::sleep(Duration::from_millis(150));
}

pub fn stay(app: &AppHandle, on: bool) {
    if !on {
        app.remove_tray_by_id("muse");
        return;
    }
    if app.tray_by_id("muse").is_some() {
        return;
    }
    if let Err(e) = tray(app) {
        tracing::error!("the icon by the clock could not be shown: {e}");
    }
}
fn tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Open Muse AI").build(app)?;
    let little = MenuItemBuilder::with_id("little", "Ask Pombo").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
    let menu = MenuBuilder::new(app).items(&[&open, &little]).separator().item(&quit).build()?;
    let mut t = TrayIconBuilder::with_id("muse").tooltip("Muse AI").menu(&menu).show_menu_on_left_click(false);
    if let Some(i) = app.default_window_icon() {
        t = t.icon(i.clone());
    }
    t.on_menu_event(|app, e| match e.id().as_ref() {
        "open" => reveal(app),
        "little" => {
            let app = app.clone();
            std::thread::spawn(move || toggle_little(&app));
        }
        "quit" => app.exit(0),
        _ => {}
    })
    .on_tray_icon_event(|t, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            reveal(t.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

pub fn window_event(w: &Window, e: &WindowEvent) {
    match (w.label(), e) {
        (LITTLE, WindowEvent::Focused(false)) => {
            if w.is_visible().unwrap_or(false) {
                w.app_handle().state::<Keys>().0.lock().left = Some(Instant::now());
            }
            let _ = w.hide();
        }
        ("main", WindowEvent::CloseRequested { api, .. }) => {
            let app = w.app_handle();
            let stays = app.try_state::<Arc<Muse>>().is_some_and(|m| m.settings.read().stay) && app.tray_by_id("muse").is_some();
            api.prevent_close();
            if stays {
                let _ = w.hide();
            } else {
                app.exit(0);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_need_a_modifier_unless_they_are_function_keys() {
        for good in ["Ctrl+Shift+Space", "Alt+KeyM", "F9", "Ctrl+Digit1"] {
            assert!(parse(good).is_ok(), "{good}");
        }
        for bad in ["KeyA", "Space", "Ctrl", "", "Ctrl+Nothing"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn typed_text_never_presses_enter_or_tab() {
        assert_eq!(typed(" one\ntwo\r\n\tthree\u{1b} "), "one two three");
        assert_eq!(typed(&"a".repeat(9000)).len(), LONGEST);
    }
}
