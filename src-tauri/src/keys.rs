// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard};
use muse_core::{app::Muse, error::*, settings::Settings};
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    plugin::TauriPlugin,
    window::Color,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent, Wry,
};
use tauri_plugin_global_shortcut::{Builder, Code, GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

pub const LITTLE: &str = "pombo";
pub const EAR: &str = "ear";
pub const HAND: &str = "hand";
const STAGE: (f64, f64) = (620.0, 300.0);
const MARK: f64 = 160.0;
const BROWSER: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --disable-background-timer-throttling --disable-renderer-backgrounding";
const WIDTH: f64 = 600.0;
const BLINK: Duration = Duration::from_millis(400);
const PERMIT: Duration = Duration::from_secs(120);
const LONGEST: usize = 8000;
const MARKED: usize = 12000;
const REPLACE: Duration = Duration::from_secs(1800);

#[derive(Default)]
pub struct Keys(Mutex<State>);
#[derive(Default)]
struct State {
    little: Option<Shortcut>,
    talk: Option<Shortcut>,
    mark: Option<Shortcut>,
    marked: Option<Marked>,
    origin: Option<(isize, Instant)>,
    clipboard: Option<Clipboard>,
    held: bool,
    permit: Option<Instant>,
    problems: Vec<String>,
    left: Option<Instant>,
    stop: Option<Arc<dyn Fn() + Send + Sync>>,
    sign: Option<String>,
    shape: Option<[f64; 4]>,
    watching: bool,
    away: bool,
}

#[derive(Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Marked {
    text: String,
    problem: Option<String>,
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
    if s.stop.is_some() {
        return;
    }
    if s.little.as_ref() == Some(key) {
        drop(s);
        if down {
            let app = app.clone();
            std::thread::spawn(move || toggle_little(&app));
        }
    } else if s.mark.as_ref() == Some(key) {
        drop(s);
        if down {
            let app = app.clone();
            std::thread::spawn(move || open_marked(&app));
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
    let new = [read(&s.pombo_key)?, read(&s.talk_key)?, read(&s.text_key)?];
    if new.iter().enumerate().any(|(i, k)| k.is_some() && new[..i].contains(k)) {
        return Err(Error::Invalid("Each of Pombo's keys needs its own combination.".into()));
    }
    let keys = app.state::<Keys>();
    let was = { let k = keys.0.lock(); [k.little, k.talk, k.mark] };
    if was == new {
        return Ok(());
    }
    let g = app.global_shortcut();
    let old: Vec<_> = was.into_iter().flatten().collect();
    for k in &old {
        let _ = g.unregister(*k);
    }
    let mut done = vec![];
    for (k, name) in new.into_iter().zip([&s.pombo_key, &s.talk_key, &s.text_key]) {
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
    [k.little, k.talk, k.mark] = new;
    k.held = false;
    k.problems.clear();
    Ok(())
}

pub fn start(app: &AppHandle, s: &Settings) {
    let (mut good, mut problems) = (Settings { pombo_key: None, talk_key: None, text_key: None, ..s.clone() }, vec![]);
    for next in [|g: &mut Settings, s: &Settings| g.pombo_key = s.pombo_key.clone(), |g: &mut Settings, s: &Settings| g.talk_key = s.talk_key.clone(), |g: &mut Settings, s: &Settings| g.text_key = s.text_key.clone()] {
        let mut one = good.clone();
        next(&mut one, s);
        match apply(app, &one) {
            Ok(()) => good = one,
            Err(e) => problems.push(e.to_string()),
        }
    }
    app.state::<Keys>().0.lock().problems = problems;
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
    let (hidden, light) = app.try_state::<Arc<Muse>>().map(|m| m.settings.read().clone()).map_or((false, false), |s| (s.hide_from_capture, s.theme == "light"));
    let back = if light { Color(255, 255, 255, 255) } else { Color(38, 38, 36, 255) };
    let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("index.html#{label}").into()))
        .title("Pombo")
        .inner_size(width, height)
        .resizable(false)
        .decorations(false)
        .shadow(false)
        .background_color(back)
        .additional_browser_args(BROWSER)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(takes_focus)
        .focusable(takes_focus)
        .visible(false)
        .content_protected(hidden)
        .build()?;
    round(&w);
    Ok(w)
}
fn glass(app: &AppHandle, label: &str, width: f64, height: f64) -> tauri::Result<(WebviewWindow, bool)> {
    if let Some(w) = app.get_webview_window(label) {
        return Ok((w, false));
    }
    let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("index.html#{label}").into()))
        .title("Pombo")
        .inner_size(width, height)
        .resizable(false)
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .additional_browser_args(BROWSER)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .content_protected(secret(app))
        .build()?;
    Ok((w, true))
}
fn secret(app: &AppHandle) -> bool {
    app.try_state::<Arc<Muse>>().is_some_and(|m| m.settings.read().hide_from_capture)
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
    show_little(app);
}
pub fn show_little(app: &AppHandle) {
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

pub fn stop_pc(app: &AppHandle) {
    let stop = app.state::<Keys>().0.lock().stop.clone();
    if let Some(stop) = stop {
        stop();
    }
}
#[cfg(windows)]
pub struct Hands(pub AppHandle, pub std::sync::atomic::AtomicBool);
#[cfg(windows)]
impl muse_core::pc::Desk for Hands {
    fn begin(&self, stop: Arc<dyn Fn() + Send + Sync>) -> Result<()> {
        muse_core::pc::watch::start(stop.clone())?;
        self.1.store(false, std::sync::atomic::Ordering::SeqCst);
        self.0.state::<Keys>().0.lock().stop = Some(stop);
        ear(&self.0, Some("using".into()));
        Ok(())
    }
    fn step_aside(&self) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        hide_little(&self.0);
        let Some(w) = self.0.get_webview_window("main") else { return true };
        if !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false) {
            return true;
        }
        if self.1.swap(true, SeqCst) {
            return false;
        }
        let _ = w.minimize();
        std::thread::sleep(Duration::from_millis(450));
        true
    }
    fn end(&self, end: muse_core::pc::End) {
        muse_core::pc::watch::end();
        self.0.state::<Keys>().0.lock().stop = None;
        match end {
            muse_core::pc::End::Looked => {
                ear(&self.0, None);
                reveal(&self.0);
            }
            muse_core::pc::End::Done => ear(&self.0, Some("done".into())),
            muse_core::pc::End::Stopped => ear(&self.0, Some("stopped".into())),
        }
    }
    fn look(&self, picture: bool) -> Result<muse_core::pc::Look> {
        if !picture {
            return muse_core::pc::windows::look(false);
        }
        let mine: Vec<_> = [EAR, HAND].iter().filter_map(|l| self.0.get_webview_window(l)).collect();
        mine.iter().for_each(|w| drop(w.set_content_protected(true)));
        std::thread::sleep(Duration::from_millis(80));
        let r = muse_core::pc::windows::look(true);
        let hidden = secret(&self.0);
        mine.iter().for_each(|w| drop(w.set_content_protected(hidden)));
        r
    }
    fn act(&self, a: &muse_core::pc::Act, stopped: &dyn Fn() -> bool) -> Result<()> {
        let aimed = if let muse_core::pc::Act::Click { x, y, .. } = a { aim(&self.0, *x, *y) } else { false };
        let r = muse_core::pc::windows::act(a, stopped);
        if aimed {
            let _ = self.0.emit_to(HAND, "hand", if r.is_ok() { "hit" } else { "off" });
            let app = self.0.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(650));
                if let Some(w) = app.get_webview_window(HAND) {
                    let _ = w.hide();
                }
            });
        }
        r
    }
}

pub fn ear_state(app: &AppHandle) -> Option<String> {
    app.state::<Keys>().0.lock().sign.clone()
}
pub fn ear(app: &AppHandle, state: Option<String>) {
    app.state::<Keys>().0.lock().sign = state.clone();
    let Some(s) = state else {
        let _ = app.emit_to(EAR, "ear:state", "");
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(420));
            if app.state::<Keys>().0.lock().sign.is_none() {
                if let Some(w) = app.get_webview_window(EAR) {
                    let _ = w.hide();
                }
            }
        });
        return;
    };
    match glass(app, EAR, STAGE.0, STAGE.1) {
        Ok((w, _)) => {
            if !w.is_visible().unwrap_or(false) {
                sit(&w);
                let _ = w.show();
                let _ = w.set_ignore_cursor_events(true);
            }
            let _ = w.emit_to(EAR, "ear:state", s);
            watch_pointer(app);
        }
        Err(e) => tracing::error!("Pombo's bar did not open: {e}"),
    }
}
pub fn ear_shape(app: &AppHandle, shape: [f64; 4]) {
    if shape.iter().all(|v| v.is_finite()) {
        app.state::<Keys>().0.lock().shape = Some(shape);
    }
}
fn watch_pointer(app: &AppHandle) {
    if std::mem::replace(&mut app.state::<Keys>().0.lock().watching, true) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut passes = true;
        loop {
            std::thread::sleep(Duration::from_millis(30));
            let shape = {
                let keys = app.state::<Keys>();
                let mut s = keys.0.lock();
                if s.sign.is_none() {
                    s.watching = false;
                    break;
                }
                s.shape
            };
            let Some(w) = app.get_webview_window(EAR) else { continue };
            let (Some([x, y, width, height]), Ok(p), Ok(at), Ok(scale)) = (shape, w.cursor_position(), w.outer_position(), w.scale_factor()) else { continue };
            let (px, py) = ((p.x - at.x as f64) / scale, (p.y - at.y as f64) / scale);
            let over = px >= x && py >= y && px < x + width && py < y + height;
            if over == passes && w.set_ignore_cursor_events(!over).is_ok() {
                passes = !over;
            }
        }
        if let Some(w) = app.get_webview_window(EAR) {
            let _ = w.set_ignore_cursor_events(true);
        }
    });
}
fn sit(w: &WebviewWindow) {
    let screen = w.cursor_position().ok().and_then(|p| w.monitor_from_point(p.x, p.y).ok().flatten());
    if let Some(m) = screen.or_else(|| w.primary_monitor().ok().flatten()) {
        let (area, scale) = (m.work_area(), m.scale_factor());
        let x = area.position.x + ((area.size.width as f64 - STAGE.0 * scale) / 2.0) as i32;
        let y = area.position.y + (area.size.height as f64 - STAGE.1 * scale) as i32;
        let _ = w.set_position(PhysicalPosition::new(x, y));
        let _ = w.set_size(LogicalSize::new(STAGE.0, STAGE.1));
    }
}
#[cfg(windows)]
fn aim(app: &AppHandle, x: i32, y: i32) -> bool {
    match glass(app, HAND, MARK, MARK) {
        Ok((w, new)) => {
            let scale = w.monitor_from_point(x as f64, y as f64).ok().flatten().map_or(1.0, |m| m.scale_factor());
            let half = (MARK * scale / 2.0) as i32;
            let _ = w.set_position(PhysicalPosition::new(x - half, y - half));
            let _ = w.set_size(LogicalSize::new(MARK, MARK));
            let _ = w.show();
            let _ = w.set_ignore_cursor_events(true);
            if new {
                std::thread::sleep(Duration::from_millis(500));
            }
            let _ = w.emit_to(HAND, "hand", "aim");
            true
        }
        Err(e) => {
            tracing::warn!("the mark for his click did not open: {e}");
            false
        }
    }
}
fn tell_away(w: &Window) {
    let away = w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(true);
    let app = w.app_handle();
    if std::mem::replace(&mut app.state::<Keys>().0.lock().away, away) != away {
        let _ = app.emit_to("main", "main:away", away);
    }
}

#[cfg(windows)]
fn round(w: &WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    if let Ok(h) = w.hwnd() {
        let v = DWMWCP_ROUND;
        unsafe { DwmSetWindowAttribute(h.0 as _, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&v as *const i32).cast(), 4) };
    }
}
#[cfg(not(windows))]
fn round(_: &WebviewWindow) {}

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

fn open_marked(app: &AppHandle) {
    if app.get_webview_window(LITTLE).is_some_and(|w| w.is_visible().unwrap_or(false)) {
        return hide_little(app);
    }
    let_go();
    let origin = front();
    let got = with_clipboard(app, |c| {
        if !cfg!(windows) {
            let _ = c.clear();
        }
        for _ in 0..3 {
            let before = clipboard_changes();
            press_with_control('c')?;
            for _ in 0..25 {
                std::thread::sleep(Duration::from_millis(20));
                if clipboard_changes() == before && cfg!(windows) {
                    continue;
                }
                if let Some(t) = c.get_text().ok().filter(|t| !t.trim().is_empty()) {
                    return Ok(t);
                }
            }
        }
        Err(Error::Invalid("No text is marked. Mark some text first, then press the keys again.".into()))
    });
    {
        let keys = app.state::<Keys>();
        let mut s = keys.0.lock();
        s.origin = got.is_ok().then(|| (origin, Instant::now()));
        s.marked = Some(match got {
            Ok(t) if t.chars().count() > MARKED => Marked { problem: Some(format!("That is too much text at once. Mark at most {MARKED} letters.")), ..Default::default() },
            Ok(text) => Marked { text, problem: None },
            Err(e) => Marked { problem: Some(e.to_string()), ..Default::default() },
        });
        s.left = None;
    }
    show_little(app);
}
pub fn take_marked(app: &AppHandle) -> Option<Marked> {
    app.state::<Keys>().0.lock().marked.take()
}
pub fn replace_marked(app: &AppHandle, text: &str) -> Result<()> {
    let origin = app.state::<Keys>().0.lock().origin.take().filter(|o| o.1.elapsed() < REPLACE);
    let Some((window, _)) = origin else { return Err(Error::Invalid("The marked text is too long ago. Copy the answer instead.".into())) };
    let text: String = text.trim().chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).take(4 * MARKED).collect();
    if text.is_empty() {
        return Ok(());
    }
    let text = if cfg!(windows) { text.replace('\n', "\r\n") } else { text };
    hide_little(app);
    if !bring_back(window) {
        return Err(Error::Invalid("The program with the marked text is no longer there. Copy the answer instead.".into()));
    }
    let_go();
    with_clipboard(app, |c| {
        patiently(|| put_text(c, text.clone()))?.ok_or_else(|| Error::Runtime("The text could not be put there.".into()))?;
        std::thread::sleep(Duration::from_millis(150));
        press_with_control('v')?;
        std::thread::sleep(Duration::from_millis(500));
        Ok(())
    })
}

fn with_clipboard<T>(app: &AppHandle, work: impl FnOnce(&mut Clipboard) -> Result<T>) -> Result<T> {
    let bad = |e: arboard::Error| Error::Runtime(format!("The clipboard cannot be used right now: {e}"));
    let kept = app.state::<Keys>().0.lock().clipboard.take();
    let mut c = match kept { Some(c) => c, None => Clipboard::new().map_err(bad)? };
    let files = patiently(|| c.get().file_list())?.filter(|f| !f.is_empty());
    let (text, html, image) = if files.is_some() { (None, None, None) } else { (patiently(|| c.get_text())?, patiently(|| c.get().html())?, patiently(|| c.get_image())?) };
    let before = clipboard_changes();
    let r = work(&mut c);
    if clipboard_changes() != before || !cfg!(windows) {
        let back = patiently(|| match (&files, &image, &html, &text) {
            (Some(f), ..) => c.set().file_list(f),
            (_, Some(i), _, None) => c.set_image(i.clone()),
            (_, _, Some(h), t) => c.set_html(h.clone(), t.clone()),
            (_, _, _, Some(t)) => put_text(&mut c, t.clone()),
            _ => c.clear(),
        });
        if !matches!(back, Ok(Some(()))) {
            tracing::warn!("the clipboard was not put back");
        }
    }
    app.state::<Keys>().0.lock().clipboard = Some(c);
    r
}
fn patiently<T>(mut work: impl FnMut() -> std::result::Result<T, arboard::Error>) -> Result<Option<T>> {
    for _ in 0..25 {
        match work() {
            Ok(v) => return Ok(Some(v)),
            Err(arboard::Error::ClipboardOccupied) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return Ok(None),
        }
    }
    Err(Error::Runtime("Another program is using the clipboard. Try again in a moment.".into()))
}
#[cfg(windows)]
fn put_text(c: &mut Clipboard, text: String) -> std::result::Result<(), arboard::Error> {
    use arboard::SetExtWindows;
    c.set().exclude_from_history().text(text)
}
#[cfg(not(windows))]
fn put_text(c: &mut Clipboard, text: String) -> std::result::Result<(), arboard::Error> {
    c.set_text(text)
}

fn press_with_control(letter: char) -> Result<()> {
    let bad = |e: String| Error::Runtime(format!("Windows did not accept the keys: {e}"));
    #[cfg(windows)]
    let key = if letter == 'c' { Key::C } else { Key::V };
    #[cfg(not(windows))]
    let key = Key::Unicode(letter);
    let mut k = Enigo::new(&enigo::Settings::default()).map_err(|e| bad(e.to_string()))?;
    k.key(Key::Control, Direction::Press).map_err(|e| bad(e.to_string()))?;
    let r = k.key(key, Direction::Click);
    std::thread::sleep(Duration::from_millis(30));
    k.key(Key::Control, Direction::Release).map_err(|e| bad(e.to_string()))?;
    #[cfg(not(windows))]
    std::thread::sleep(Duration::from_millis(200));
    r.map_err(|e| bad(e.to_string()))
}
#[cfg(windows)]
fn clipboard_changes() -> u32 {
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}
#[cfg(not(windows))]
fn clipboard_changes() -> u32 {
    0
}
#[cfg(windows)]
fn front() -> isize {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
}
#[cfg(windows)]
fn bring_back(window: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow, SetForegroundWindow};
    let w = window as windows_sys::Win32::Foundation::HWND;
    if window == 0 || unsafe { IsWindow(w) } == 0 {
        return false;
    }
    for _ in 0..25 {
        if unsafe { GetForegroundWindow() } == w {
            std::thread::sleep(Duration::from_millis(80));
            return true;
        }
        unsafe { SetForegroundWindow(w) };
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}
#[cfg(not(windows))]
fn front() -> isize {
    0
}
#[cfg(not(windows))]
fn bring_back(_: isize) -> bool {
    std::thread::sleep(Duration::from_millis(400));
    true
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
    let open = MenuItemBuilder::with_id("open", "Open Fluffin").build(app)?;
    let little = MenuItemBuilder::with_id("little", "Ask Pombo").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
    let menu = MenuBuilder::new(app).items(&[&open, &little]).separator().item(&quit).build()?;
    let mut t = TrayIconBuilder::with_id("muse").tooltip("Fluffin").menu(&menu).show_menu_on_left_click(false);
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
        ("main", WindowEvent::Resized(_) | WindowEvent::Focused(_)) => tell_away(w),
        ("main", WindowEvent::CloseRequested { api, .. }) => {
            let app = w.app_handle();
            let stays = app.try_state::<Arc<Muse>>().is_some_and(|m| m.settings.read().stay) && app.tray_by_id("muse").is_some();
            api.prevent_close();
            if stays {
                let _ = w.hide();
                tell_away(w);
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
