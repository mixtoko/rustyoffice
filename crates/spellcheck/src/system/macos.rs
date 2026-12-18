//! macOS: `NSSpellChecker`, with the languages the user has in System Settings. Reached through
//! the Objective-C runtime, as the app's platform module does: no new crates. AppKit is only
//! safe on the main thread, so every call checks it is there and does nothing elsewhere.
use super::Native;
use std::ffi::{c_char, c_void, CStr};

type Id = *mut c_void;
type Sel = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct NSRange {
    location: usize,
    length: usize,
}
/// `NSNotFound`.
const NOT_FOUND: usize = isize::MAX as usize;
const UTF8: usize = 4;
const UTF16LE: usize = 0x9400_0100;

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}
#[link(name = "AppKit", kind = "framework")]
extern "C" {}
extern "C" {
    fn pthread_main_np() -> i32;
}

fn sel(n: &CStr) -> Sel {
    // SAFETY: the name is a valid C string.
    unsafe { sel_registerName(n.as_ptr()) }
}
/// `objc_msgSend` with the real signature of each message, as Apple requires on arm64.
macro_rules! message {
    ($o:expr, $s:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $r = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($o, sel($s) $(, $a)*)
    }};
}

pub fn usable_here() -> bool {
    // SAFETY: no preconditions.
    unsafe { pthread_main_np() != 0 }
}

/// Runs `f` inside an autorelease pool, so nothing AppKit returns piles up.
fn pool<R>(f: impl FnOnce() -> R) -> R {
    // SAFETY: push and pop are paired on this thread.
    unsafe {
        let p = objc_autoreleasePoolPush();
        let r = f();
        objc_autoreleasePoolPop(p);
        r
    }
}
/// The shared checker (autoreleased-free: it lives for the whole process).
///
/// SAFETY: main thread only.
unsafe fn shared() -> Id {
    let c = objc_getClass(c"NSSpellChecker".as_ptr());
    if c.is_null() {
        return std::ptr::null_mut();
    }
    message!(c, c"sharedSpellChecker"; Id)
}
/// A retained NSString from UTF-16; release it with `release`.
///
/// SAFETY: main thread only.
unsafe fn ns_string_utf16(t: &[u16]) -> Id {
    let s = message!(objc_getClass(c"NSString".as_ptr()), c"alloc"; Id);
    message!(s, c"initWithBytes:length:encoding:", t.as_ptr().cast::<u8>() => *const u8, t.len() * 2 => usize, UTF16LE => usize; Id)
}
unsafe fn ns_string(t: &str) -> Id {
    let s = message!(objc_getClass(c"NSString".as_ptr()), c"alloc"; Id);
    message!(s, c"initWithBytes:length:encoding:", t.as_ptr() => *const u8, t.len() => usize, UTF8 => usize; Id)
}
unsafe fn release(o: Id) {
    if !o.is_null() {
        message!(o, c"release"; ());
    }
}
unsafe fn rust_string(s: Id) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let c = message!(s, c"UTF8String"; *const c_char);
    (!c.is_null()).then(|| CStr::from_ptr(c).to_string_lossy().into_owned())
}
/// The strings of an NSArray, at most `max`.
unsafe fn array(a: Id, max: usize) -> Vec<String> {
    if a.is_null() {
        return vec![];
    }
    let n = message!(a, c"count"; usize);
    (0..n.min(max)).filter_map(|i| rust_string(message!(a, c"objectAtIndex:", i => usize; Id))).collect()
}

/// Languages the user has (`en`, `en_GB`, `es`…).
pub fn languages() -> Vec<String> {
    if !usable_here() {
        return vec![];
    }
    // SAFETY: on the main thread, inside a pool; messages with their documented signatures.
    pool(|| unsafe {
        let c = shared();
        if c.is_null() {
            return vec![];
        }
        array(message!(c, c"availableLanguages"; Id), 300)
    })
}

struct Mac {
    lang: String,
}
pub fn open(tag: &str) -> Result<Box<dyn Native + Send + Sync + std::panic::RefUnwindSafe>, String> {
    Ok(Box::new(Mac { lang: tag.to_string() }))
}

impl Native for Mac {
    fn misspelled(&self, words: &[&str]) -> Vec<bool> {
        let mut bad = vec![false; words.len()];
        if !usable_here() || words.is_empty() {
            return bad;
        }
        let (text, starts) = super::joined(words);
        // SAFETY: main thread, inside a pool; the strings made here are released here. Each call
        // finds the next misspelled range after `from`; at most one call per word plus one.
        pool(|| unsafe {
            let c = shared();
            if c.is_null() {
                return;
            }
            let (s, l) = (ns_string_utf16(&text), ns_string(&self.lang));
            let mut from = 0usize;
            for _ in 0..=words.len() {
                let r = message!(c, c"checkSpellingOfString:startingAt:language:wrap:inSpellDocumentWithTag:wordCount:",
                    s => Id, from as isize => isize, l => Id, 0i8 => i8, 0isize => isize, std::ptr::null_mut::<isize>() => *mut isize; NSRange);
                if r.location == NOT_FOUND || r.length == 0 || r.location < from {
                    break;
                }
                if let Some(i) = super::word_at(&starts, words, r.location, r.length) {
                    bad[i] = true;
                }
                from = r.location + r.length;
                if from >= text.len() {
                    break;
                }
            }
            release(s);
            release(l);
        });
        bad
    }
    fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        if !usable_here() || word.is_empty() {
            return vec![];
        }
        let n = word.encode_utf16().count();
        // SAFETY: as above.
        pool(|| unsafe {
            let c = shared();
            if c.is_null() {
                return vec![];
            }
            let (s, l) = (ns_string(word), ns_string(&self.lang));
            let a = message!(c, c"guessesForWordRange:inString:language:inSpellDocumentWithTag:",
                NSRange { location: 0, length: n } => NSRange, s => Id, l => Id, 0isize => isize; Id);
            let v = array(a, max);
            release(s);
            release(l);
            v
        })
    }
}
