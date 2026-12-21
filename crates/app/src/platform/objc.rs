//! The little of the Objective-C runtime the Mac code uses, which winit already links: classes,
//! messages and strings. It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use std::ffi::{c_char, c_void, CStr};

pub type Id = *mut c_void;
pub type Sel = *const c_void;
#[cfg_attr(target_os = "macos", link(name = "objc"))]
extern "C" {
    pub fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
    pub fn objc_registerClassPair(class: Id);
    pub fn class_addMethod(class: Id, sel: Sel, imp: *const c_void, kinds: *const c_char) -> i8;
    pub fn objc_msgSend();
}
pub fn sel(n: &CStr) -> Sel {
    // SAFETY: the name is a valid C string.
    unsafe { sel_registerName(n.as_ptr()) }
}
pub fn class(n: &CStr) -> Id {
    // SAFETY: as above.
    unsafe { objc_getClass(n.as_ptr()) }
}
/// `objc_msgSend` with the real signature of each message, as Apple requires on arm64.
macro_rules! message {
    ($o:expr, $s:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        let f: unsafe extern "C" fn($crate::platform::objc::Id, $crate::platform::objc::Sel $(, $t)*) -> $r =
            std::mem::transmute($crate::platform::objc::objc_msgSend as unsafe extern "C" fn());
        f($o, $crate::platform::objc::sel($s) $(, $a)*)
    }};
}
pub(super) use message;

/// An autoreleased NSString.
///
/// # Safety
/// On a thread with an autorelease pool (the main thread, inside the event loop).
pub unsafe fn ns_string(s: &str) -> Id {
    let t = message!(class(c"NSString"), c"alloc"; Id);
    // 4 = NSUTF8StringEncoding.
    let t = message!(t, c"initWithBytes:length:encoding:", s.as_ptr() => *const u8, s.len() => usize, 4usize => usize; Id);
    if !t.is_null() {
        message!(t, c"autorelease"; Id);
    }
    t
}
/// The text of an NSString.
///
/// # Safety
/// `t` is null or an NSString.
pub unsafe fn rust_string(t: Id) -> Option<String> {
    if t.is_null() {
        return None;
    }
    let c = message!(t, c"UTF8String"; *const c_char);
    (!c.is_null()).then(|| CStr::from_ptr(c).to_string_lossy().into_owned())
}
