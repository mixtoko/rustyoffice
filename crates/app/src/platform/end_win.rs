//! The end of the session on Windows: the user logs off, the computer goes off, or an installer closes the
//! program. winit says nothing of it, and the process may be ended as soon as its windows have answered: one of
//! our own, that nobody sees, does not answer until what is not saved has been copied.
//!
//! It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use super::clip_win::{wide, CreateWindowExW, DefWindowProcW, GetModuleHandleW, Handle, RegisterClassW, WndClassW};
use std::sync::OnceLock;
use std::time::Duration;

#[repr(C)]
struct Msg {
    window: Handle,
    message: u32,
    wp: usize,
    lp: isize,
    time: u32,
    at: [i32; 2],
}
#[cfg_attr(windows, link(name = "user32"))]
extern "system" {
    fn GetMessageW(m: *mut Msg, window: Handle, from: u32, to: u32) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    fn ShutdownBlockReasonCreate(window: Handle, why: *const u16) -> i32;
}
const WM_ENDSESSION: u32 = 0x16;
const WS_POPUP: u32 = 0x8000_0000;
const CLASS: &str = "RustyOfficeEnd";
/// The program ends by itself long before. In the tests nobody ends it.
const PATIENCE: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(20) };

static THEN: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Calls `then` when the session ends for good, so that the program leaves copies of what is not saved and ends.
pub fn told_to_end(then: impl Fn() + Send + Sync + 'static) {
    if THEN.set(Box::new(then)).is_err() {
        return;
    }
    // In a thread of its own: that of the windows goes on, and does the copies.
    let _ = std::thread::Builder::new().name("fin".into()).stack_size(256 << 10).spawn(|| {
        let class = wide(CLASS);
        // SAFETY: a class with our window procedure, whose name outlives the calls that read it, and a window
        // of this thread, which attends its messages. It is not a message-only one: those are not told.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let nil = std::ptr::null_mut();
            RegisterClassW(&WndClassW { style: 0, proc_: Some(proc_), cls_extra: 0, wnd_extra: 0, instance, icon: nil, cursor: nil, background: nil, menu_name: std::ptr::null(), class_name: class.as_ptr() });
            if CreateWindowExW(0, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, nil, nil, instance, nil).is_null() {
                return;
            }
            let mut m: Msg = std::mem::zeroed();
            while GetMessageW(&mut m, nil, 0, 0) > 0 {
                DispatchMessageW(&m);
            }
        }
    });
}

unsafe extern "system" fn proc_(w: Handle, msg: u32, wp: usize, lp: isize) -> isize {
    // With zero, another program did not let the session end.
    if msg != WM_ENDSESSION || wp == 0 {
        return DefWindowProcW(w, msg, wp, lp);
    }
    // Without a reason, a program with nothing in view is given less time.
    ShutdownBlockReasonCreate(w, wide(crate::lang::tr("Guardando…")).as_ptr());
    if let Some(then) = THEN.get() {
        then();
        std::thread::sleep(PATIENCE);
    }
    0
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, name: *const u16) -> Handle;
        fn SendMessageW(w: Handle, msg: u32, wp: usize, lp: isize) -> isize;
    }

    #[test]
    fn the_session_ends() {
        static TOLD: AtomicU32 = AtomicU32::new(0);
        told_to_end(|| _ = TOLD.fetch_add(1, SeqCst));
        let t = std::time::Instant::now();
        let w = loop {
            // SAFETY: a name that lives until it returns.
            let w = unsafe { FindWindowW(wide(CLASS).as_ptr(), std::ptr::null()) };
            if !w.is_null() {
                break w;
            }
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        };
        // SAFETY: a window of this process, and messages without pointers. 0x11 = WM_QUERYENDSESSION.
        let send = |msg, wp| unsafe { SendMessageW(w, msg, wp, 0) };
        // It lets it end, and does nothing until it does.
        assert_eq!(send(0x11, 0), 1);
        send(WM_ENDSESSION, 0);
        assert_eq!(TOLD.load(SeqCst), 0);
        send(WM_ENDSESSION, 1);
        assert_eq!(TOLD.load(SeqCst), 1);
    }
}
