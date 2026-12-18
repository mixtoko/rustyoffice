//! The macOS pasteboard with every format, made when asked: copying declares the types (plain
//! text, public.html, public.png and RustyOffice shapes) with an owner object that AppKit asks
//! for each one the first time a program pastes it (`pasteboard:provideDataForType:`); before the
//! program ends, `release` provides whatever is still promised. Pasting reads text, public.html,
//! and PNG, TIFF (screenshots, Preview), JPEG, GIF or BMP, converted to PNG where needed.
//!
//! Only the Objective-C runtime that winit already links, so no new crates; and it also builds
//! (unlinked) on other systems with `RUSTFLAGS="--cfg clip_check" cargo check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use crate::clip::{self, Offer};
use std::ffi::{c_char, c_void, CStr};
use std::sync::{Arc, Mutex};

type Id = *mut c_void;
type Sel = *const c_void;
#[cfg_attr(target_os = "macos", link(name = "objc"))]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(class: Id, sel: Sel, imp: *const c_void, kinds: *const c_char) -> i8;
    fn objc_msgSend();
}
fn sel(n: &CStr) -> Sel {
    // SAFETY: the name is a valid C string.
    unsafe { sel_registerName(n.as_ptr()) }
}
fn class(n: &CStr) -> Id {
    // SAFETY: as above.
    unsafe { objc_getClass(n.as_ptr()) }
}
/// `objc_msgSend` with the real signature of each message, as Apple requires on arm64.
macro_rules! message {
    ($o:expr, $s:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $r = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($o, sel($s) $(, $a)*)
    }};
}

/// Pasteboard types (UTIs) for the formats the app knows.
const TEXT: &str = "public.utf8-plain-text";
const TYPES: [(&str, &str); 7] = [
    (clip::HTML, "public.html"),
    (clip::PNG, "public.png"),
    ("image/tiff", "public.tiff"),
    ("image/jpeg", "public.jpeg"),
    ("image/gif", "com.compuserve.gif"),
    ("image/bmp", "com.microsoft.bmp"),
    (clip::SHAPES, "org.rustyoffice.shapes"),
];
fn uti(mime: &str) -> Option<&'static str> {
    TYPES.iter().find(|t| t.0 == mime).map(|t| t.1)
}

/// What was copied here and the pasteboard's change count when it was.
struct Owned {
    offer: Arc<Offer>,
    count: isize,
    types: Vec<&'static str>,
}
static OWNED: Mutex<Option<Owned>> = Mutex::new(None);
/// The object AppKit asks for promised data, made once.
static OWNER: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// An autoreleased NSString.
///
/// # Safety
/// On a thread with an autorelease pool (the main thread, inside the event loop).
unsafe fn ns_string(s: &str) -> Id {
    let t = message!(class(c"NSString"), c"alloc"; Id);
    // 4 = NSUTF8StringEncoding.
    let t = message!(t, c"initWithBytes:length:encoding:", s.as_ptr() => *const u8, s.len() => usize, 4usize => usize; Id);
    if !t.is_null() {
        message!(t, c"autorelease"; Id);
    }
    t
}
/// The text of an NSString.
unsafe fn rust_string(t: Id) -> Option<String> {
    if t.is_null() {
        return None;
    }
    let c = message!(t, c"UTF8String"; *const c_char);
    (!c.is_null()).then(|| CStr::from_ptr(c).to_string_lossy().into_owned())
}
fn general() -> Id {
    // SAFETY: a class message with no arguments.
    unsafe { message!(class(c"NSPasteboard"), c"generalPasteboard"; Id) }
}

/// The data of one promised type of what we copied.
fn render(o: &Offer, t: &str) -> Option<Vec<u8>> {
    if t == TEXT {
        return o.has_text().then(|| o.text.clone().into_bytes());
    }
    let mime = TYPES.iter().find(|x| x.1 == t)?.0;
    o.get(mime).map(|v| v.to_vec())
}
/// Puts the data of a type on the pasteboard.
unsafe fn provide(pb: Id, t: Id, b: &[u8]) {
    let d = message!(class(c"NSData"), c"dataWithBytes:length:", b.as_ptr() => *const u8, b.len() => usize; Id);
    if !d.is_null() {
        message!(pb, c"setData:forType:", d => Id, t => Id; i8);
    }
}

/// `-pasteboard:provideDataForType:`, called by AppKit on the main thread.
extern "C" fn provide_data(_: Id, _: Sel, pb: Id, t: Id) {
    // SAFETY: AppKit passes a pasteboard and an NSString type.
    unsafe {
        let Some(ty) = rust_string(t) else { return };
        let o = lock(&OWNED).as_ref().map(|o| o.offer.clone());
        let b = o.and_then(|o| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render(&o, &ty))).ok().flatten());
        if let Some(b) = b {
            provide(pb, t, &b);
        }
    }
}
/// `-pasteboardChangedOwner:`: another program copied something.
extern "C" fn changed_owner(_: Id, _: Sel, _: Id) {
    *lock(&OWNED) = None;
}

fn owner() -> Id {
    *OWNER.get_or_init(|| {
        // SAFETY: a subclass of NSObject with the two pasteboard owner methods, made once.
        unsafe {
            let c = objc_allocateClassPair(class(c"NSObject"), c"RustyOfficePasteboardOwner".as_ptr(), 0);
            if c.is_null() {
                return 0;
            }
            class_addMethod(c, sel(c"pasteboard:provideDataForType:"), provide_data as *const c_void, c"v@:@@".as_ptr());
            class_addMethod(c, sel(c"pasteboardChangedOwner:"), changed_owner as *const c_void, c"v@:@".as_ptr());
            objc_registerClassPair(c);
            let o = message!(c, c"alloc"; Id);
            message!(o, c"init"; Id) as usize
        }
    }) as Id
}

/// The general pasteboard.
#[derive(Default)]
pub struct Clipboard;
impl Clipboard {
    pub fn connect(&mut self, _: &winit::event_loop::ActiveEventLoop, _: &winit::window::Window, _: crate::ui::EventSender) {}
    /// Takes the pasteboard promising each format; none is made yet.
    pub fn copy(&mut self, o: Arc<Offer>) {
        let mut types = vec![];
        if o.has_text() {
            types.push(TEXT);
        }
        types.extend(o.formats().filter_map(uti));
        let (pb, owner) = (general(), owner());
        if pb.is_null() || owner.is_null() {
            return;
        }
        // SAFETY: AppKit messages with their documented signatures, on the main thread.
        unsafe {
            let ids: Vec<Id> = types.iter().map(|t| ns_string(t)).collect();
            if ids.iter().any(|i| i.is_null()) {
                return;
            }
            let a = message!(class(c"NSArray"), c"arrayWithObjects:count:", ids.as_ptr() => *const Id, ids.len() => usize; Id);
            if a.is_null() {
                return;
            }
            // The owner is told about the old content before the new one is recorded.
            let count = message!(pb, c"declareTypes:owner:", a => Id, owner => Id; isize);
            *lock(&OWNED) = Some(Owned { offer: o, count, types });
        }
    }
    /// What we copied, while it is still on the pasteboard.
    fn own(&self) -> Option<Arc<Offer>> {
        let pb = general();
        if pb.is_null() {
            return None;
        }
        // SAFETY: no arguments.
        let count = unsafe { message!(pb, c"changeCount"; isize) };
        lock(&OWNED).as_ref().filter(|o| o.count == count).map(|o| o.offer.clone())
    }
    /// Before the program ends: the promised types are provided, so they outlive it.
    pub fn release(&mut self) {
        let Some(o) = self.own() else { return };
        let types = lock(&OWNED).as_ref().map(|o| o.types.clone()).unwrap_or_default();
        let pb = general();
        // SAFETY: as in `copy`; a pool of its own, since the event loop's is gone by now.
        unsafe {
            let pool = message!(message!(class(c"NSAutoreleasePool"), c"alloc"; Id), c"init"; Id);
            for t in types {
                if let Some(b) = render(&o, t) {
                    provide(pb, ns_string(t), &b);
                }
            }
            if !pool.is_null() {
                message!(pool, c"drain"; ());
            }
        }
    }
    fn data(&self, t: &str) -> Option<Vec<u8>> {
        let pb = general();
        // SAFETY: AppKit messages; the NSData returned is autoreleased by the event loop's pool.
        unsafe {
            let d = message!(pb, c"dataForType:", ns_string(t) => Id; Id);
            if d.is_null() {
                return None;
            }
            let n = message!(d, c"length"; usize);
            let p = message!(d, c"bytes"; *const u8);
            (!p.is_null() && n <= clip::MAX_READ).then(|| std::slice::from_raw_parts(p, n).to_vec())
        }
    }
    fn offered(&self, t: &str) -> bool {
        let pb = general();
        // SAFETY: as above.
        unsafe {
            let ids = [ns_string(t)];
            let a = message!(class(c"NSArray"), c"arrayWithObjects:count:", ids.as_ptr() => *const Id, 1usize => usize; Id);
            !a.is_null() && !message!(pb, c"availableTypeFromArray:", a => Id; Id).is_null()
        }
    }
    // No PRIMARY selection on macOS.
    pub fn selection_changed(&mut self, _: bool) {}
    pub fn owns_primary(&self) -> bool {
        false
    }
    pub fn read_primary(&mut self) -> Option<String> {
        None
    }
    pub fn answer_primary(&mut self, _: Option<String>) {}
    pub fn has_primary(&self) -> bool {
        false
    }
}

impl clip::Source for Clipboard {
    fn text(&mut self) -> Option<String> {
        if let Some(o) = self.own() {
            return o.has_text().then(|| o.text.clone());
        }
        let pb = general();
        if pb.is_null() {
            return None;
        }
        // SAFETY: the string returned is autoreleased by the event loop's pool.
        unsafe { rust_string(message!(pb, c"stringForType:", ns_string(TEXT) => Id; Id)) }.filter(|s| !s.is_empty())
    }
    fn has(&mut self, mime: &str) -> bool {
        if let Some(o) = self.own() {
            return o.has(mime);
        }
        uti(mime).is_some_and(|t| self.offered(t))
    }
    fn read(&mut self, mime: &str) -> Option<Vec<u8>> {
        if let Some(o) = self.own() {
            return o.get(mime).map(|v| v.to_vec());
        }
        self.data(uti(mime)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_has_its_type() {
        for m in [clip::HTML, clip::PNG, clip::SHAPES, "image/tiff"] {
            assert!(uti(m).is_some(), "{m}");
        }
        assert!(clip::IMAGES.iter().filter(|m| uti(m).is_some()).count() >= 5);
        let o = Offer::text("hola");
        assert_eq!(render(&o, TEXT).as_deref(), Some(&b"hola"[..]));
        assert_eq!(render(&o, "public.html"), None);
    }
}
