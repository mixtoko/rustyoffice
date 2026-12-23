//! Text that comes without a key on a Mac: «Emoji & Symbols», dictation and the services that
//! write. AppKit hands it to the view with `insertText:replacementRange:`, and winit's view only
//! takes it there after a composition; its method is wrapped to send the rest.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::objc::*;
use crate::ui::Event;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;

/// NSRange.
#[repr(C)]
#[derive(Clone, Copy)]
struct Range {
    at: usize,
    length: usize,
}
type Insert = unsafe extern "C" fn(Id, Sel, Id, Range);
type KeyDown = unsafe extern "C" fn(Id, Sel, Id);
static INSERT: OnceLock<Insert> = OnceLock::new();
static KEY_DOWN: OnceLock<KeyDown> = OnceLock::new();
/// A key is being dealt with: what it types comes as a key too.
static IN_KEY: AtomicBool = AtomicBool::new(false);

/// `-keyDown:`.
unsafe extern "C" fn key_down(view: Id, s: Sel, event: Id) {
    let Some(f) = KEY_DOWN.get() else { return };
    IN_KEY.store(true, Relaxed);
    f(view, s, event);
    IN_KEY.store(false, Relaxed);
}
/// `-insertText:replacementRange:`.
unsafe extern "C" fn insert(view: Id, s: Sel, text: Id, range: Range) {
    let Some(f) = INSERT.get() else { return };
    let alone = !IN_KEY.load(Relaxed) && message!(view, c"hasMarkedText"; i8) == 0;
    f(view, s, text, range);
    if !alone || text.is_null() {
        return;
    }
    // An NSString, or an NSAttributedString that has one.
    let plain = message!(text, c"isKindOfClass:", class(c"NSAttributedString") => Id; i8) == 0;
    let text = if plain { text } else { message!(text, c"string"; Id) };
    if let Some(t) = rust_string(text).filter(|t| !t.is_empty()) {
        super::app_mac::send(Event::Typed(t));
    }
}
/// Wraps the two methods of winit's view, once. The class exists since the first window does.
pub fn listen() {
    // SAFETY: the types of both methods are those AppKit documents, and the functions they had
    // are kept before anything can call the new ones: all of it happens on the main thread.
    unsafe {
        let c = objc_getClass(c"WinitView".as_ptr());
        if c.is_null() || INSERT.get().is_some() {
            return;
        }
        let (i, k) = (class_getInstanceMethod(c, sel(c"insertText:replacementRange:")), class_getInstanceMethod(c, sel(c"keyDown:")));
        if i.is_null() || k.is_null() {
            return;
        }
        let _ = INSERT.set(std::mem::transmute::<*const c_void, Insert>(method_getImplementation(i)));
        let _ = KEY_DOWN.set(std::mem::transmute::<*const c_void, KeyDown>(method_getImplementation(k)));
        method_setImplementation(k, key_down as *const c_void);
        method_setImplementation(i, insert as *const c_void);
    }
}
