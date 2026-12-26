// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::error::*;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::WindowsAndMessaging::*,
};

pub const TAG: usize = 0x05F1_FF1E;
const FAR: i32 = 30;
type Stop = Arc<dyn Fn() + Send + Sync>;

static STOP: Mutex<Option<Stop>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static MOVED: AtomicI32 = AtomicI32::new(0);
static AT: (AtomicI32, AtomicI32) = (AtomicI32::new(0), AtomicI32::new(0));
static KNOWN: AtomicBool = AtomicBool::new(false);

fn stop() {
    let s = STOP.lock().unwrap_or_else(|p| p.into_inner()).take();
    if let Some(s) = s {
        std::thread::spawn(move || s());
    }
}

unsafe extern "system" fn keys(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != TAG && (matches!(k.vkCode, 0x1B | 0x78) || BUSY.load(SeqCst)) {
            stop();
        }
    }
    CallNextHookEx(None, code, w, l)
}
unsafe extern "system" fn pointer(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let m = &*(l.0 as *const MSLLHOOKSTRUCT);
        let (x, y) = (AT.0.swap(m.pt.x, SeqCst), AT.1.swap(m.pt.y, SeqCst));
        let known = KNOWN.swap(true, SeqCst);
        if m.dwExtraInfo != TAG && BUSY.load(SeqCst) {
            match w.0 as u32 {
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL => stop(),
                WM_MOUSEMOVE if known => {
                    let far = (m.pt.x - x).abs() + (m.pt.y - y).abs();
                    if MOVED.fetch_add(far, SeqCst) + far > FAR {
                        stop();
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

pub struct Busy;
impl Busy {
    pub fn new() -> Self {
        MOVED.store(0, SeqCst);
        BUSY.store(true, SeqCst);
        Self
    }
}
impl Default for Busy {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, SeqCst);
    }
}

static THREAD: AtomicU32 = AtomicU32::new(0);

pub fn start(on_stop: Stop) -> Result<()> {
    end();
    let (tx, rx) = mpsc::channel();
    KNOWN.store(false, SeqCst);
    *STOP.lock().unwrap_or_else(|p| p.into_inner()) = Some(on_stop);
    std::thread::spawn(move || unsafe {
        let module = GetModuleHandleW(None).ok().map(|m| m.into());
        let hooks = [SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), module, 0), SetWindowsHookExW(WH_MOUSE_LL, Some(pointer), module, 0)];
        let good = hooks.iter().all(|h| h.is_ok());
        let _ = tx.send(good.then(|| GetCurrentThreadId()));
        if good {
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if m.message != WM_QUIT {
                stop();
            }
        }
        for h in hooks.into_iter().flatten() {
            let _ = UnhookWindowsHookEx(h);
        }
    });
    match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Some(t)) => {
            THREAD.store(t, SeqCst);
            Ok(())
        }
        _ => {
            end();
            Err(Error::Runtime("Windows did not let Fluffin watch for your stop key, so Pombo did not touch anything.".into()))
        }
    }
}
pub fn end() {
    *STOP.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let t = THREAD.swap(0, SeqCst);
    if t != 0 {
        let _ = unsafe { PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}
