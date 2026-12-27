//! The Windows clipboard with every format and delayed rendering: copying only says which formats
//! there are (Unicode text, "HTML Format", "PNG", a DIB and RustyOffice shapes); each is made when
//! a program first asks for it (`WM_RENDERFORMAT`), and all of them before the program ends
//! (`WM_RENDERALLFORMATS`), so what was copied outlives the window. The owner is a message-only
//! window of the window's thread, whose message loop (winit's) delivers those requests.
//! Pasting reads text, "HTML Format", "PNG" or a DIB (CF_DIBV5 or CF_DIB, which Windows makes from
//! any bitmap) converted to PNG.
//!
//! Only std and raw user32 calls, so it also builds (unlinked) on other systems with
//! `RUSTFLAGS="--cfg clip_check" cargo check`, which is how it is type-checked off Windows.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::clip::{self, Offer};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(super) type Handle = *mut c_void;
pub(super) type WndProc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
pub(super) struct WndClassW {
    pub(super) style: u32,
    pub(super) proc_: Option<WndProc>,
    pub(super) cls_extra: i32,
    pub(super) wnd_extra: i32,
    pub(super) instance: Handle,
    pub(super) icon: Handle,
    pub(super) cursor: Handle,
    pub(super) background: Handle,
    pub(super) menu_name: *const u16,
    pub(super) class_name: *const u16,
}

#[cfg_attr(windows, link(name = "user32"))]
extern "system" {
    fn OpenClipboard(window: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, h: Handle) -> Handle;
    fn GetClipboardData(format: u32) -> Handle;
    fn GetClipboardOwner() -> Handle;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
    pub(super) fn RegisterClassW(c: *const WndClassW) -> u16;
    pub(super) fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, instance: Handle, param: *mut c_void) -> Handle;
    pub(super) fn DefWindowProcW(w: Handle, msg: u32, wp: usize, lp: isize) -> isize;
}
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    pub(super) fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(h: Handle) -> *mut c_void;
    fn GlobalUnlock(h: Handle) -> i32;
    fn GlobalFree(h: Handle) -> Handle;
    fn GlobalSize(h: Handle) -> usize;
}

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_DIBV5: u32 = 17;
const WM_RENDERFORMAT: u32 = 0x0305;
const WM_RENDERALLFORMATS: u32 = 0x0306;
const WM_DESTROYCLIPBOARD: u32 = 0x0307;
/// Parent of windows that only receive messages.
const HWND_MESSAGE: isize = -3;

pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Formats registered by name, asked once.
struct Names {
    html: u32,
    rtf: u32,
    png: u32,
    shapes: u32,
}
/// What was copied here, while the clipboard is ours.
struct Owned {
    offer: Arc<Offer>,
    formats: Vec<u32>,
}
static OWNED: Mutex<Option<Owned>> = Mutex::new(None);
static NAMES: std::sync::OnceLock<Names> = std::sync::OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn names() -> &'static Names {
    NAMES.get_or_init(|| {
        // SAFETY: NUL-terminated names.
        unsafe { Names { html: RegisterClipboardFormatW(wide("HTML Format").as_ptr()), rtf: RegisterClipboardFormatW(wide("Rich Text Format").as_ptr()), png: RegisterClipboardFormatW(wide("PNG").as_ptr()), shapes: RegisterClipboardFormatW(wide(clip::SHAPES).as_ptr()) } }
    })
}

/// The data of one format of what we copied, as the clipboard holds it.
fn render(o: &Offer, f: u32) -> Option<Vec<u8>> {
    let n = names();
    if f == CF_UNICODETEXT {
        let t: Vec<u16> = o.text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
        return Some(t.iter().flat_map(|c| c.to_le_bytes()).collect());
    }
    if f == n.html {
        let h = o.get(clip::HTML)?;
        return Some(clip::cf_html(&String::from_utf8_lossy(&h)));
    }
    if f == n.rtf {
        return o.get(clip::RTF).map(|v| v.to_vec());
    }
    if f == n.png {
        return o.get(clip::PNG).map(|v| v.to_vec());
    }
    if f == CF_DIB {
        return clip::image_to_dib(&o.get(clip::PNG)?);
    }
    if f == n.shapes {
        return o.get(clip::SHAPES).map(|v| v.to_vec());
    }
    None
}
/// Hands bytes to the clipboard, which owns them from then on.
///
/// # Safety
/// Called while the clipboard is open by this thread or from `WM_RENDERFORMAT`.
unsafe fn put(f: u32, b: &[u8]) {
    // 2 = GMEM_MOVEABLE, as the clipboard requires.
    let h = GlobalAlloc(2, b.len().max(1));
    if h.is_null() {
        return;
    }
    let p = GlobalLock(h);
    if p.is_null() {
        GlobalFree(h);
        return;
    }
    std::ptr::copy_nonoverlapping(b.as_ptr(), p.cast(), b.len());
    GlobalUnlock(h);
    if SetClipboardData(f, h).is_null() {
        GlobalFree(h);
    }
}

unsafe extern "system" fn proc_(w: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_RENDERFORMAT => {
            let o = lock(&OWNED).as_ref().map(|o| o.offer.clone());
            if let Some(b) = o.and_then(|o| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render(&o, wp as u32))).ok().flatten()) {
                put(wp as u32, &b);
            }
            0
        }
        WM_RENDERALLFORMATS => {
            render_all(w);
            0
        }
        WM_DESTROYCLIPBOARD => {
            *lock(&OWNED) = None;
            0
        }
        _ => DefWindowProcW(w, msg, wp, lp),
    }
}
/// Everything promised, before the window goes: what was copied stays on the clipboard.
/// `false` if another program has it open.
unsafe fn render_all(w: Handle) -> bool {
    let Some((o, formats)) = lock(&OWNED).as_ref().map(|o| (o.offer.clone(), o.formats.clone())) else { return true };
    if OpenClipboard(w) == 0 {
        return false;
    }
    if GetClipboardOwner() == w {
        for f in formats {
            if let Some(b) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render(&o, f))).ok().flatten() {
                put(f, &b);
            }
        }
    }
    CloseClipboard();
    true
}

/// The Windows clipboard: its own message-only window owns what is copied.
#[derive(Default)]
pub struct Clipboard(usize);
impl Clipboard {
    pub fn connect(&mut self, _: &winit::event_loop::ActiveEventLoop, _: &winit::window::Window, _: crate::ui::EventSender) {
        let class = wide("RustyOfficeClipboard");
        // SAFETY: a class with our window procedure, and a window of the current (winit's) thread.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let c = WndClassW {
                style: 0,
                proc_: Some(proc_),
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: class.as_ptr(),
            };
            RegisterClassW(&c);
            let w = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE as Handle, std::ptr::null_mut(), instance, std::ptr::null_mut());
            self.0 = w as usize;
        }
    }
    fn open(&self) -> bool {
        // Another program may be holding it for a moment.
        for _ in 0..10 {
            // SAFETY: the handle is our window's, or null.
            if unsafe { OpenClipboard(self.0 as Handle) } != 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
    /// Takes the clipboard saying which formats there are; none is made yet.
    pub fn copy(&mut self, o: Arc<Offer>) {
        let n = names();
        let mut formats = vec![];
        if o.has_text() {
            formats.push(CF_UNICODETEXT);
        }
        if o.has(clip::HTML) {
            formats.push(n.html);
        }
        if o.has(clip::RTF) {
            formats.push(n.rtf);
        }
        if o.has(clip::PNG) {
            formats.extend([n.png, CF_DIB]);
        }
        if o.has(clip::SHAPES) {
            formats.push(n.shapes);
        }
        if self.0 == 0 || !self.open() {
            return;
        }
        // SAFETY: the clipboard is open by this thread; null data promises it for later.
        unsafe {
            // Tells the previous owner (perhaps ourselves) that it is no longer.
            EmptyClipboard();
            for f in &formats {
                SetClipboardData(*f, std::ptr::null_mut());
            }
            *lock(&OWNED) = Some(Owned { offer: o, formats });
            CloseClipboard();
        }
    }
    /// Before the window closes: what was copied stays on the clipboard.
    pub fn release(&mut self) {
        if self.0 != 0 {
            // Half a second at most: another program may be reading what was just copied, and it
            // keeps the clipboard open until we answer it.
            for _ in 0..50 {
                // SAFETY: our window.
                if unsafe { render_all(self.0 as Handle) } {
                    break;
                }
                super::typed_win::answer_waiting();
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    /// What we copied, while it is still on the clipboard.
    fn own(&self) -> Option<Arc<Offer>> {
        // SAFETY: no arguments.
        let mine = self.0 != 0 && unsafe { GetClipboardOwner() } as usize == self.0;
        mine.then(|| lock(&OWNED).as_ref().map(|o| o.offer.clone())).flatten()
    }
    fn available(&self, f: u32) -> bool {
        // SAFETY: no pointers.
        unsafe { IsClipboardFormatAvailable(f) != 0 }
    }
    /// The bytes of a format of another program.
    fn get(&self, f: u32) -> Option<Vec<u8>> {
        if !self.available(f) || !self.open() {
            return None;
        }
        // SAFETY: the clipboard owns the memory; it is only read while locked and open.
        unsafe {
            let h = GetClipboardData(f);
            let p = if h.is_null() { std::ptr::null_mut() } else { GlobalLock(h) as *const u8 };
            // More than that is refused, not cut: a cut picture or table is a broken one.
            let n = if p.is_null() { 0 } else { GlobalSize(h) };
            let r = (!p.is_null() && n <= clip::MAX_READ).then(|| std::slice::from_raw_parts(p, n).to_vec());
            if !p.is_null() {
                GlobalUnlock(h);
            }
            CloseClipboard();
            r
        }
    }
    // No PRIMARY selection on Windows.
    pub fn selection_changed(&mut self, _: bool) {}
    pub fn owns_primary(&self) -> bool {
        false
    }
    pub fn read_primary(&mut self) -> Option<String> {
        None
    }
    pub fn has_primary(&self) -> bool {
        false
    }
}

/// Text from the bytes of CF_UNICODETEXT.
fn utf16(b: &[u8]) -> String {
    let v: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let n = v.iter().position(|c| *c == 0).unwrap_or(v.len());
    String::from_utf16_lossy(&v[..n]).replace("\r\n", "\n")
}

impl clip::Source for Clipboard {
    fn text(&mut self) -> Option<String> {
        if let Some(o) = self.own() {
            return o.has_text().then(|| o.text.clone());
        }
        let s = utf16(&self.get(CF_UNICODETEXT)?);
        (!s.is_empty()).then_some(s)
    }
    fn has(&mut self, mime: &str) -> bool {
        if let Some(o) = self.own() {
            return o.has(mime);
        }
        let n = names();
        match mime {
            clip::HTML => self.available(n.html),
            clip::RTF => self.available(n.rtf),
            clip::PNG => self.available(n.png) || self.available(CF_DIBV5) || self.available(CF_DIB),
            clip::SHAPES => self.available(n.shapes),
            _ => false,
        }
    }
    fn read(&mut self, mime: &str) -> Option<Vec<u8>> {
        if let Some(o) = self.own() {
            return o.get(mime).map(|v| v.to_vec());
        }
        let n = names();
        match mime {
            clip::HTML => {
                let h = self.get(n.html)?;
                clip::guarded(|| clip::from_cf_html(&h)).map(String::into_bytes)
            }
            clip::PNG => self.get(n.png).filter(|b| b.starts_with(b"\x89PNG")).or_else(|| {
                let d = self.get(CF_DIBV5).or_else(|| self.get(CF_DIB))?;
                clip::guarded(|| clip::dib_to_png(&d))
            }),
            clip::RTF => self.get(n.rtf),
            clip::SHAPES => self.get(n.shapes),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_goes_with_windows_line_ends_and_comes_back_without() {
        let o = Offer::text("a\nb\r\nc");
        // Without the system: the conversion alone.
        let t: Vec<u16> = o.text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
        let b: Vec<u8> = t.iter().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(utf16(&b), "a\nb\nc");
        assert_eq!(utf16(&[0x41, 0, 0, 0, 0x42, 0]), "A", "up to the first NUL");
        assert_eq!(utf16(&[0x41]), "", "an odd byte is not a character");
    }
}
