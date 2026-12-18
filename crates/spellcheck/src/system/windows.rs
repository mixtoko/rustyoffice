//! Windows 8 and later: the Spell Checking API (`ISpellCheckerFactory`, `ISpellChecker`), with
//! the languages the user has installed. Raw COM through vtables, as the app's platform module
//! does with Win32: no new crates. Everything here runs on the checker's own thread.
use super::Native;
use std::ffi::c_void;

type Ptr = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const CLSID_SPELL_CHECKER_FACTORY: Guid = Guid(0x7AB3_6653, 0x1796, 0x484B, [0xBD, 0xFA, 0xE7, 0x4F, 0x1D, 0xB7, 0xC1, 0xDC]);
const IID_ISPELL_CHECKER_FACTORY: Guid = Guid(0x8E01_8A9D, 0x2415, 0x4677, [0xBF, 0x08, 0x79, 0x4E, 0xA6, 0x1F, 0x94, 0xBB]);
const CLSCTX_INPROC_SERVER: u32 = 1;
const COINIT_MULTITHREADED: u32 = 0;
const S_OK: i32 = 0;
/// `CORRECTIVE_ACTION_DELETE`: a repeated word, not a spelling mistake.
const ACTION_DELETE: i32 = 3;

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: Ptr, mode: u32) -> i32;
    fn CoCreateInstance(clsid: *const Guid, outer: Ptr, ctx: u32, iid: *const Guid, out: *mut Ptr) -> i32;
    fn CoTaskMemFree(p: Ptr);
    fn CoUninitialize();
}

/// The `i`-th function of a COM object's vtable.
///
/// SAFETY: `o` must be a live COM interface pointer whose vtable has more than `i` entries.
unsafe fn method(o: Ptr, i: usize) -> *const c_void {
    let vtable = *(o as *const *const *const c_void);
    *vtable.add(i)
}
/// An owned interface pointer, released when dropped.
struct Com(Ptr);
impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: IUnknown::Release is entry 2 of every vtable; we own one reference.
            unsafe {
                let f: unsafe extern "system" fn(Ptr) -> u32 = std::mem::transmute(method(self.0, 2));
                f(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// Reads and frees a string COM allocated.
///
/// SAFETY: `p` is null or a NUL-terminated UTF-16 string from CoTaskMemAlloc.
unsafe fn take_string(p: *mut u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut n = 0;
    while *p.add(n) != 0 && n < 4096 {
        n += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
    CoTaskMemFree(p.cast());
    Some(s)
}
/// Every string of an `IEnumString`, at most `max`.
///
/// SAFETY: `e` is a live IEnumString.
unsafe fn strings(e: &Com, max: usize) -> Vec<String> {
    let next: unsafe extern "system" fn(Ptr, u32, *mut *mut u16, *mut u32) -> i32 = std::mem::transmute(method(e.0, 3));
    let mut v = vec![];
    while v.len() < max {
        let (mut s, mut got) = (std::ptr::null_mut(), 0u32);
        if next(e.0, 1, &mut s, &mut got) != S_OK || got != 1 {
            break;
        }
        v.extend(take_string(s));
    }
    v
}

/// COM initialised on this thread by us: undone when dropped, after every object made with it.
struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: pairs the successful CoInitializeEx of this same thread.
            unsafe { CoUninitialize() };
        }
    }
}
/// The factory and the apartment it lives in. Fields drop in order: the object, then COM.
struct Factory {
    com: Com,
    _apartment: Apartment,
}

fn factory() -> Option<Factory> {
    // SAFETY: plain COM calls; the out pointer is checked before use. Initialising COM on this
    // thread may fail if it already is in another apartment: the factory works either way, and
    // only a successful call (S_OK or S_FALSE) is paired with CoUninitialize.
    unsafe {
        let apartment = Apartment(CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) >= 0);
        let mut f: Ptr = std::ptr::null_mut();
        let r = CoCreateInstance(&CLSID_SPELL_CHECKER_FACTORY, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISPELL_CHECKER_FACTORY, &mut f);
        (r == S_OK && !f.is_null()).then_some(Factory { com: Com(f), _apartment: apartment })
    }
}

/// Languages with a checker (`en-US`, `es-ES`…). Before Windows 8 there is no factory: none.
pub fn languages() -> Vec<String> {
    // COM is initialised per thread: a short thread of its own leaves the caller untouched.
    std::thread::spawn(|| {
        let Some(f) = factory() else { return vec![] };
        // SAFETY: ISpellCheckerFactory::get_SupportedLanguages is entry 3.
        unsafe {
            let get: unsafe extern "system" fn(Ptr, *mut Ptr) -> i32 = std::mem::transmute(method(f.com.0, 3));
            let mut e: Ptr = std::ptr::null_mut();
            if get(f.com.0, &mut e) != S_OK || e.is_null() {
                return vec![];
            }
            strings(&Com(e), 300)
        }
    })
    .join()
    .unwrap_or_default()
}
pub fn usable_here() -> bool {
    true
}

/// The checker is released before the factory and COM (field order).
struct Windows {
    checker: Com,
    _factory: Factory,
}

/// Runs on the checker's own thread, which keeps it until the dictionary is dropped.
pub fn open(tag: &str) -> Result<Box<dyn Native>, String> {
    let f = factory().ok_or("Windows no tiene corrector ortográfico")?;
    let t = wide(tag);
    // SAFETY: ISpellCheckerFactory::CreateSpellChecker is entry 5; the tag outlives the call.
    unsafe {
        let create: unsafe extern "system" fn(Ptr, *const u16, *mut Ptr) -> i32 = std::mem::transmute(method(f.com.0, 5));
        let mut c: Ptr = std::ptr::null_mut();
        if create(f.com.0, t.as_ptr(), &mut c) != S_OK || c.is_null() {
            return Err(format!("Windows no tiene corrector para {tag}"));
        }
        Ok(Box::new(Windows { checker: Com(c), _factory: f }))
    }
}

impl Native for Windows {
    fn misspelled(&self, words: &[&str]) -> Vec<bool> {
        let mut bad = vec![false; words.len()];
        let (mut text, starts) = super::joined(words);
        text.push(0);
        // SAFETY: ISpellChecker::Check is entry 4 and returns an IEnumSpellingError, whose Next
        // is entry 3; ISpellingError has StartIndex, Length and CorrectiveAction at 3, 4 and 5.
        unsafe {
            let check: unsafe extern "system" fn(Ptr, *const u16, *mut Ptr) -> i32 = std::mem::transmute(method(self.checker.0, 4));
            let mut e: Ptr = std::ptr::null_mut();
            if check(self.checker.0, text.as_ptr(), &mut e) != S_OK || e.is_null() {
                return bad;
            }
            let errors = Com(e);
            let next: unsafe extern "system" fn(Ptr, *mut Ptr) -> i32 = std::mem::transmute(method(errors.0, 3));
            for _ in 0..=words.len() * 2 {
                let mut x: Ptr = std::ptr::null_mut();
                if next(errors.0, &mut x) != S_OK || x.is_null() {
                    break;
                }
                let x = Com(x);
                let start: unsafe extern "system" fn(Ptr, *mut u32) -> i32 = std::mem::transmute(method(x.0, 3));
                let length: unsafe extern "system" fn(Ptr, *mut u32) -> i32 = std::mem::transmute(method(x.0, 4));
                let action: unsafe extern "system" fn(Ptr, *mut i32) -> i32 = std::mem::transmute(method(x.0, 5));
                let (mut a, mut n, mut k) = (0u32, 0u32, 0i32);
                if start(x.0, &mut a) != S_OK || length(x.0, &mut n) != S_OK || action(x.0, &mut k) != S_OK || k == ACTION_DELETE {
                    continue;
                }
                if let Some(i) = super::word_at(&starts, words, a as usize, n as usize) {
                    bad[i] = true;
                }
            }
        }
        bad
    }
    fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        let w = wide(word);
        // SAFETY: ISpellChecker::Suggest is entry 5 and returns an IEnumString (S_FALSE when the
        // word is right, which still comes with an enumerator).
        unsafe {
            let suggest: unsafe extern "system" fn(Ptr, *const u16, *mut Ptr) -> i32 = std::mem::transmute(method(self.checker.0, 5));
            let mut e: Ptr = std::ptr::null_mut();
            let r = suggest(self.checker.0, w.as_ptr(), &mut e);
            if r < 0 || e.is_null() {
                return vec![];
            }
            let mut v = strings(&Com(e), max + 1);
            v.retain(|s| s != word);
            v.truncate(max);
            v
        }
    }
}
