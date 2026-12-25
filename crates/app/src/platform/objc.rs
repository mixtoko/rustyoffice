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
    pub fn class_getInstanceMethod(class: Id, sel: Sel) -> Id;
    pub fn method_getImplementation(method: Id) -> *const c_void;
    pub fn method_setImplementation(method: Id, imp: *const c_void) -> *const c_void;
    pub fn objc_msgSend();
    /// For what is returned in memory, which on Intel goes another way.
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
}
/// NSRect: from the bottom left corner of the main screen.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
/// A message without arguments that answers with a rectangle.
///
/// # Safety
/// `o` is an object, not null, with that method.
pub unsafe fn rect(o: Id, s: &CStr) -> Rect {
    #[cfg(target_arch = "x86_64")]
    let send = objc_msgSend_stret as unsafe extern "C" fn();
    #[cfg(not(target_arch = "x86_64"))]
    let send = objc_msgSend as unsafe extern "C" fn();
    std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Sel) -> Rect>(send)(o, sel(s))
}
/// A message without arguments that answers with something bigger than 16 bytes.
///
/// # Safety
/// `o` is an object, not null, with that method, which answers with a `T`.
pub unsafe fn large<T>(o: Id, s: &CStr) -> T {
    const { assert!(std::mem::size_of::<T>() > 16) };
    #[cfg(target_arch = "x86_64")]
    let send = objc_msgSend_stret as unsafe extern "C" fn();
    #[cfg(not(target_arch = "x86_64"))]
    let send = objc_msgSend as unsafe extern "C" fn();
    std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Sel) -> T>(send)(o, sel(s))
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
pub(crate) use message;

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
