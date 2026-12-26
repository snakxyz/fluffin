// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use super::{code, instead, is_careful, tidy, Act, Item, Look};
use super::watch::{Busy, TAG};
use crate::error::*;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::{
    core::{BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::*,
        System::{Com::*, Threading::*},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};

const READ: Duration = Duration::from_secs(5);
const MOST: i32 = 1500;
const GLIDE: u32 = 24;

fn title(w: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(w, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn owner(w: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(w, Some(&mut p)) };
    p
}
fn program(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        if r.is_err() { return String::new() }
        Path::new(&String::from_utf16_lossy(&b[..n as usize])).file_stem().map(|s| s.to_string_lossy().into()).unwrap_or_default()
    }
}
fn ours(w: HWND) -> bool {
    owner(w) == std::process::id()
}
fn open_windows() -> Vec<HWND> {
    unsafe extern "system" fn each(w: HWND, all: LPARAM) -> BOOL {
        let all = &mut *(all.0 as *mut Vec<HWND>);
        let tool = GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        if IsWindowVisible(w).as_bool() && !tool && !ours(w) && !matches!(title(w).as_str(), "" | "Program Manager" | "Windows Input Experience") {
            all.push(w);
        }
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)) };
    v
}

pub fn look(picture: bool) -> Result<Look> {
    let w = unsafe { GetForegroundWindow() };
    if !w.is_invalid() && ours(w) {
        return Err(Error::Invalid("Fluffin itself is in front. Open a program or switch to another window.".into()));
    }
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTOPRIMARY), &mut m) }.as_bool() {
        return Err(Error::Runtime("The screen cannot be seen right now. Is it locked?".into()));
    }
    let r = m.rcMonitor;
    let area = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    let mut items = if w.is_invalid() { vec![] } else { controls(w) };
    let shot = capture(area)?;
    if items.iter().filter(|i| i.name.trim().len() > 1).count() < 12 {
        match crate::ocr::places(&shot) {
            Ok(lines) => {
                let mut b = RECT::default();
                let known = unsafe { GetWindowRect(w, &mut b) }.is_ok();
                items.extend(lines.into_iter().map(|(name, x, y, w, h)| Item { kind: "text".into(), name, x: x + r.left, y: y + r.top, w, h }).filter(|i| !known || (i.x >= b.left && i.y >= b.top && i.x < b.right && i.y < b.bottom)));
            }
            Err(e) => tracing::warn!("the screen text was not read: {e}"),
        }
    }
    let picture = if picture { crate::ocr::jpeg(&shot, 1280).map(|j| crate::util::base64(&j)).map_err(|e| tracing::warn!("no picture of the screen: {e}")).ok() } else { None };
    Ok(Look { title: title(w), program: program(owner(w)), area, items: tidy(items, area), windows: open_windows().into_iter().map(title).collect(), picture })
}

fn capture((x, y, w, h): (i32, i32, i32, i32)) -> Result<Vec<u8>> {
    let lost = || Error::Runtime("The screen cannot be seen right now. Is it locked?".into());
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let map = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, map.into());
        let copied = BitBlt(memory, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
        SelectObject(memory, old);
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; w as usize * h as usize * 4];
        let rows = GetDIBits(memory, map, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(map.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if copied.is_err() || rows == 0 {
            return Err(lost());
        }
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        let mut out = Vec::with_capacity(px.len() + 54);
        out.extend(b"BM");
        out.extend((px.len() as u32 + 54).to_le_bytes());
        out.extend([0; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(w.to_le_bytes());
        out.extend(h.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend([0; 24]);
        out.extend(px);
        Ok(out)
    }
}

fn controls(w: HWND) -> Vec<Item> {
    let (tx, rx) = mpsc::channel();
    let w = w.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let r = read_controls(HWND(w as *mut _));
            CoUninitialize();
            let _ = tx.send(r);
        }
    });
    match rx.recv_timeout(READ) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            tracing::warn!("the controls of the window were not read: {e}");
            vec![]
        }
        Err(_) => vec![],
    }
}
unsafe fn read_controls(w: HWND) -> windows::core::Result<Vec<Item>> {
    let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
    let c = a.CreateCacheRequest()?;
    for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId, UIA_IsPasswordPropertyId, UIA_AutomationIdPropertyId] {
        c.AddProperty(p)?;
    }
    let all = a.ElementFromHandle(w)?.FindAllBuildCache(TreeScope_Descendants, &a.ControlViewCondition()?, &c)?;
    let mut out = vec![];
    for n in 0..all.Length()?.min(MOST) {
        let e = all.GetElement(n)?;
        if e.CachedIsOffscreen()?.as_bool() {
            continue;
        }
        #[allow(non_upper_case_globals)]
        let kind = match e.CachedControlType()? {
            UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
            UIA_EditControlTypeId | UIA_DocumentControlTypeId => "field",
            UIA_CheckBoxControlTypeId => "checkbox",
            UIA_RadioButtonControlTypeId => "option",
            UIA_ComboBoxControlTypeId => "list box",
            UIA_HyperlinkControlTypeId => "link",
            UIA_MenuItemControlTypeId => "menu",
            UIA_TabItemControlTypeId => "tab",
            UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId => "item",
            UIA_TextControlTypeId => "text",
            _ => continue,
        };
        let r = e.CachedBoundingRectangle()?;
        let mut name = e.CachedName()?.to_string();
        if kind == "field" {
            name = if e.CachedIsPassword()?.as_bool() { "password".into() } else {
                let has = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|v| v.CurrentValue()).map(|v| v.to_string()).unwrap_or_default();
                let has: String = has.chars().take(200).collect();
                if name.trim().is_empty() { name = e.CachedAutomationId()?.to_string() }
                if name.trim().is_empty() { name = "without a name".into() }
                if has.trim().is_empty() { format!("{name}, empty") } else { format!("{name}, has: {has}") }
            };
        }
        out.push(Item { kind: kind.into(), name, x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top });
    }
    Ok(out)
}

pub fn act(a: &Act, stopped: &dyn Fn() -> bool) -> Result<()> {
    let blocked = || Error::Invalid("Fluffin's own window is in the way, and it is not clicked or typed into. Switch to another window.".into());
    if matches!(a, Act::Type(_) | Act::Keys(_) | Act::Scroll(_)) && ours(unsafe { GetForegroundWindow() }) {
        return Err(blocked());
    }
    let _busy = matches!(a, Act::Click { .. } | Act::Type(_) | Act::Keys(_) | Act::Scroll(_)).then(Busy::new);
    match a {
        Act::Look => Ok(()),
        Act::Click { x, y, right, double } => {
            if ours(unsafe { GetAncestor(WindowFromPoint(POINT { x: *x, y: *y }), GA_ROOT) }) {
                return Err(blocked());
            }
            let mut from = POINT::default();
            let _ = unsafe { GetCursorPos(&mut from) };
            for n in 1..=GLIDE {
                if stopped() {
                    return Err(Error::Cancelled);
                }
                let part = n as f64 / GLIDE as f64;
                let part = part * part * (3.0 - 2.0 * part);
                let at = |a: i32, b: i32| a + ((b - a) as f64 * part).round() as i32;
                move_to(at(from.x, *x), at(from.y, *y))?;
                std::thread::sleep(Duration::from_millis(12));
            }
            std::thread::sleep(Duration::from_millis(60));
            let (down, up) = if *right { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
            for _ in 0..if *double { 2 } else { 1 } {
                send(&[mouse(0, 0, 0, down), mouse(0, 0, 0, up)])?;
                std::thread::sleep(Duration::from_millis(40));
            }
            Ok(())
        }
        Act::Type(t) => {
            for c in t.chars() {
                if stopped() {
                    return Err(Error::Cancelled);
                }
                if ours(unsafe { GetForegroundWindow() }) {
                    return Err(blocked());
                }
                match c {
                    '\n' => tap(&[0x0D])?,
                    '\t' => tap(&[0x09])?,
                    c => {
                        let mut b = [0u16; 2];
                        let v: Vec<INPUT> = c.encode_utf16(&mut b).iter().flat_map(|u| [key(0, *u, KEYEVENTF_UNICODE), key(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]).collect();
                        send(&v)?;
                    }
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            Ok(())
        }
        Act::Keys(k) => tap(&k.iter().filter_map(|k| code(k)).collect::<Vec<_>>()),
        Act::Scroll(n) => {
            let w = unsafe { GetForegroundWindow() };
            let mut r = RECT::default();
            let mut p = POINT::default();
            unsafe {
                let _ = GetWindowRect(w, &mut r);
                let _ = GetCursorPos(&mut p);
                if !PtInRect(&r, p).as_bool() {
                    move_to((r.left + r.right) / 2, (r.top + r.bottom) / 2)?;
                }
            }
            send(&[mouse(0, 0, n * WHEEL_DELTA as i32, MOUSEEVENTF_WHEEL)])
        }
        Act::Switch(t) => {
            let t = t.to_lowercase();
            let w = open_windows().into_iter().find(|w| title(*w).to_lowercase().contains(&t)).ok_or_else(|| Error::NotFound("No open window has this in its title.".into()))?;
            front(w)
        }
        Act::Open(what) => open(what, stopped),
        Act::Tab(new) => tab(*new, stopped),
    }
}
fn move_to(x: i32, y: i32) -> Result<()> {
    let (l, t, w, h) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
    let on = |p: i32, from: i32, size: i32| (((p - from) as i64 * 65536 + 32768) / size.max(1) as i64) as i32;
    send(&[mouse(on(x, l, w), on(y, t, h), 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)])
}
fn front(w: HWND) -> Result<()> {
    unsafe {
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        for _ in 0..25 {
            if GetForegroundWindow() == w {
                return Ok(());
            }
            tap(&[0xE8])?;
            let _ = SetForegroundWindow(w);
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    Err(Error::Runtime("Windows did not bring this window to the front.".into()))
}
const BROWSERS: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi"];
fn tab(new: bool, stopped: &dyn Fn() -> bool) -> Result<()> {
    let browser = open_windows().into_iter().find(|w| is_browser(*w));
    match browser {
        Some(w) => {
            front(w)?;
            if stopped() {
                return Err(Error::Cancelled);
            }
            let start = Instant::now();
            while (title(w).is_empty() || title(w).starts_with("Untitled")) && start.elapsed() < Duration::from_secs(8) {
                if stopped() {
                    return Err(Error::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            front(w)?;
            let before = title(w);
            tap(&[0x11, if new { b'T' } else { b'W' } as u16])?;
            let start = Instant::now();
            while new && title(w) == before {
                if start.elapsed() > Duration::from_secs(4) {
                    if before.to_lowercase().contains("tab") {
                        break;
                    }
                    return Err(Error::Runtime("I pressed the keys for a new tab, but the browser did not show one.".into()));
                }
                if stopped() {
                    return Err(Error::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Ok(())
        }
        None if new => open("https://www.google.com/", stopped),
        None => Err(Error::NotFound("No browser window is open.".into())),
    }
}
fn open(what: &str, stopped: &dyn Fn() -> bool) -> Result<()> {
    let target = if what.starts_with("http") || Path::new(what).is_absolute() { what.to_string() } else { find_program(what).or_else(|e| instead(what).ok_or(e))? };
    if !target.starts_with("http") && !Path::new(&target).exists() && Path::new(&target).is_absolute() {
        return Err(Error::NotFound("There is nothing at this path.".into()));
    }
    let before = unsafe { GetForegroundWindow() };
    let old = open_windows();
    let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(&target), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize <= 32 {
        return Err(Error::Runtime(format!("Windows could not open {what}.")));
    }
    let start = Instant::now();
    let page = target.starts_with("http");
    while start.elapsed() < Duration::from_secs(if page { 4 } else { 8 }) {
        if stopped() {
            return Err(Error::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(150));
        if let Some(w) = open_windows().into_iter().find(|w| !old.contains(w)) {
            std::thread::sleep(Duration::from_millis(500));
            return front(w).or(Ok(()));
        }
        let now = unsafe { GetForegroundWindow() };
        if now != before && !now.is_invalid() && !ours(now) && start.elapsed() > Duration::from_secs(2) {
            return Ok(());
        }
    }
    match open_windows().into_iter().find(|w| page && is_browser(*w)) {
        Some(w) => front(w).or(Ok(())),
        None => Ok(()),
    }
}
fn is_browser(w: HWND) -> bool {
    BROWSERS.contains(&program(owner(w)).to_lowercase().as_str())
}
fn find_program(name: &str) -> Result<String> {
    let low = name.to_lowercase();
    let low = low.trim_end_matches(".exe").trim();
    let built_in = match low {
        "notepad" | "editor" => Some("notepad.exe"),
        "calculator" | "calc" => Some("calc.exe"),
        "paint" | "mspaint" => Some("mspaint.exe"),
        "explorer" | "file explorer" | "files" => Some("explorer.exe"),
        "task manager" => Some("taskmgr.exe"),
        "settings" | "windows settings" => Some("ms-settings:"),
        "command prompt" | "cmd" => Some("cmd.exe"),
        "powershell" | "windows powershell" => Some("powershell.exe"),
        "terminal" | "windows terminal" => Some("wt.exe"),
        "edge" | "microsoft edge" => Some("msedge.exe"),
        _ => None,
    };
    if let Some(b) = built_in {
        return Ok(b.into());
    }
    let mut found: Vec<(usize, PathBuf)> = vec![];
    for base in ["PROGRAMDATA", "APPDATA"].iter().filter_map(std::env::var_os) {
        links(&PathBuf::from(base).join("Microsoft\\Windows\\Start Menu\\Programs"), low, 0, &mut found);
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).find(|p| !is_careful(&p.file_stem().unwrap_or_default().to_string_lossy()) || is_careful(name)).map(|p| p.to_string_lossy().into()).ok_or_else(|| Error::NotFound(format!("No program called {name} is in the Start menu.")))
}
fn links(dir: &Path, name: &str, depth: u8, out: &mut Vec<(usize, PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 3 {
                links(&p, name, depth + 1, out);
            }
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            let n = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            let whole = n.match_indices(name).any(|(at, _)| at == 0 || !n[..at].ends_with(char::is_alphanumeric));
            if whole && !n.contains("uninstall") {
                out.push((n.len() - name.len(), p));
            }
        }
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, dwExtraInfo: TAG, ..Default::default() } } }
}
fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let extended = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B);
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: if extended { flags | KEYEVENTF_EXTENDEDKEY } else { flags }, dwExtraInfo: TAG, ..Default::default() } } }
}
fn tap(k: &[u16]) -> Result<()> {
    let down = k.iter().map(|k| key(*k, 0, KEYBD_EVENT_FLAGS(0)));
    let up = k.iter().rev().map(|k| key(*k, 0, KEYEVENTF_KEYUP));
    send(&down.chain(up).collect::<Vec<_>>())
}
fn send(v: &[INPUT]) -> Result<()> {
    if unsafe { SendInput(v, size_of::<INPUT>() as i32) } as usize == v.len() { Ok(()) } else { Err(Error::Runtime("Windows blocked this. Programs that run as administrator, and the lock screen, cannot be used.".into())) }
}
