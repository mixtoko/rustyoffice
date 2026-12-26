//! Windows 8 and later: the Spell Checking API (`ISpellCheckerFactory`, `ISpellChecker`), with
//! the languages the user has installed. Raw COM through vtables, as the app's platform module
//! does with Win32: no new crates. Everything here runs on the checker's own thread.
//!
//! COM is per thread and the order matters. Each thread enters the multithreaded apartment
//! (`Apartment`), makes and releases its objects there, and leaves it last, only if entering
//! succeeded. Objects borrow their apartment, so the compiler rejects one that would outlive it:
//! a `Release` after `CoUninitialize` calls into a DLL that COM may have unloaded, which crashed
//! the process once (an enumerator kept as a temporary until after the apartment was left).
//! The process also keeps one use of the apartment until it ends, so the last thread to leave
//! never shuts COM down and unloads the checker while the program may be exiting elsewhere.
//!
//! Only std and raw ole32 calls, so it also type-checks (unlinked) on other systems with
//! `RUSTFLAGS="--cfg com_check" cargo check -p spellcheck`.
#![cfg_attr(not(windows), allow(dead_code))]
use super::Native;
use std::ffi::c_void;
use std::marker::PhantomData;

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

#[cfg_attr(windows, link(name = "ole32"))]
extern "system" {
    fn CoInitializeEx(reserved: Ptr, mode: u32) -> i32;
    fn CoIncrementMTAUsage(cookie: *mut Ptr) -> i32;
    fn CoCreateInstance(clsid: *const Guid, outer: Ptr, ctx: u32, iid: *const Guid, out: *mut Ptr) -> i32;
    fn CoTaskMemFree(p: Ptr);
    fn CoUninitialize();
}

/// This thread's place in COM's multithreaded apartment. Not `Send`: it is left on the thread
/// that entered it, after every object made in it (they borrow it), and only if entering
/// succeeded (S_OK or S_FALSE; a thread already in another apartment is not ours to leave).
struct Apartment {
    entered: bool,
    _thread: PhantomData<*const ()>,
}
impl Apartment {
    fn enter() -> Apartment {
        keep_apartment();
        // SAFETY: no pointers; it fails harmlessly if the thread is in another apartment.
        let entered = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) } >= 0;
        Apartment { entered, _thread: PhantomData }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: pairs this thread's successful CoInitializeEx; the objects made in the
            // apartment borrowed it, so none is left.
            unsafe { CoUninitialize() };
        }
    }
}
/// The multithreaded apartment lives until the process ends (the cookie is never given back):
/// threads leaving it never tear COM down, which could race with the process exiting.
fn keep_apartment() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut cookie: Ptr = std::ptr::null_mut();
        // SAFETY: writes the cookie to a local. Windows 8 and later, like the checker.
        unsafe { CoIncrementMTAUsage(&mut cookie) };
    });
}

/// The `i`-th function of a COM object's vtable.
///
/// SAFETY: `o` must be a live COM interface pointer whose vtable has more than `i` entries.
unsafe fn method(o: Ptr, i: usize) -> *const c_void {
    let vtable = *(o as *const *const *const c_void);
    *vtable.add(i)
}
/// SAFETY: `o` is a live interface pointer and we own one of its references.
unsafe fn release(o: Ptr) {
    // IUnknown::Release is entry 2 of every vtable.
    let f: unsafe extern "system" fn(Ptr) -> u32 = std::mem::transmute(method(o, 2));
    f(o);
}
/// An owned interface pointer made in apartment `'a`, released when dropped (before the
/// apartment, which it borrows).
struct Com<'a>(Ptr, PhantomData<&'a Apartment>);
impl<'a> Com<'a> {
    /// SAFETY: `p` is null or a live interface pointer made in `_in`, whose reference we own.
    unsafe fn new(_in: &'a Apartment, p: Ptr) -> Option<Com<'a>> {
        // Only made when there is one: dropping it uses it.
        (!p.is_null()).then(|| Com(p, PhantomData))
    }
    /// Keeps the reference beyond the borrow: whoever takes it releases it before leaving.
    fn into_raw(self) -> Ptr {
        let p = self.0;
        std::mem::forget(self);
        p
    }
}
impl Drop for Com<'_> {
    fn drop(&mut self) {
        // SAFETY: made non-null by `new`; we own one reference.
        unsafe { release(self.0) };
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

/// The factory, or none before Windows 8.
fn factory(a: &Apartment) -> Option<Com<'_>> {
    let mut f: Ptr = std::ptr::null_mut();
    // SAFETY: plain COM call; the out pointer is checked before use.
    unsafe {
        let r = CoCreateInstance(&CLSID_SPELL_CHECKER_FACTORY, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISPELL_CHECKER_FACTORY, &mut f);
        if r != S_OK {
            return None;
        }
        Com::new(a, f)
    }
}

/// Languages with a checker (`en-US`, `es-ES`…). Before Windows 8 there is no factory: none.
pub fn languages() -> Vec<String> {
    // COM is initialised per thread: a short thread of its own leaves the caller untouched.
    std::thread::spawn(|| {
        let apartment = Apartment::enter();
        let v = supported(&apartment);
        drop(apartment);
        v
    })
    .join()
    .unwrap_or_default()
}
fn supported(a: &Apartment) -> Vec<String> {
    let Some(f) = factory(a) else { return vec![] };
    // SAFETY: ISpellCheckerFactory::get_SupportedLanguages is entry 3.
    unsafe {
        let get: unsafe extern "system" fn(Ptr, *mut Ptr) -> i32 = std::mem::transmute(method(f.0, 3));
        let mut e: Ptr = std::ptr::null_mut();
        if get(f.0, &mut e) != S_OK {
            return vec![];
        }
        let Some(e) = Com::new(a, e) else { return vec![] };
        strings(&e, 300)
    }
}
pub fn usable_here() -> bool {
    true
}

/// A checker and the apartment it was made in, which is left after the checker is released:
/// `drop` runs before the fields are dropped.
struct Windows {
    checker: Ptr,
    apartment: Apartment,
}
impl Drop for Windows {
    fn drop(&mut self) {
        // SAFETY: made in `apartment`, still entered; we own one reference.
        unsafe { release(self.checker) };
    }
}

/// Runs on the checker's own thread, which keeps it until the dictionary is dropped.
pub fn open(tag: &str) -> Result<Box<dyn Native>, String> {
    let apartment = Apartment::enter();
    let f = factory(&apartment).ok_or("Windows no tiene corrector ortográfico")?;
    let t = wide(tag);
    // SAFETY: ISpellCheckerFactory::CreateSpellChecker is entry 5; the tag outlives the call.
    let c = unsafe {
        let create: unsafe extern "system" fn(Ptr, *const u16, *mut Ptr) -> i32 = std::mem::transmute(method(f.0, 5));
        let mut c: Ptr = std::ptr::null_mut();
        if create(f.0, t.as_ptr(), &mut c) != S_OK {
            return Err(format!("Windows no tiene corrector para {tag}"));
        }
        Com::new(&apartment, c).ok_or_else(|| format!("Windows no tiene corrector para {tag}"))?
    };
    // The checker keeps what it needs of the factory.
    drop(f);
    Ok(Box::new(Windows { checker: c.into_raw(), apartment }))
}

impl Native for Windows {
    fn misspelled(&self, words: &[&str]) -> Vec<bool> {
        let mut bad = vec![false; words.len()];
        let (mut text, starts) = super::joined(words);
        text.push(0);
        // SAFETY: ISpellChecker::Check is entry 4 and returns an IEnumSpellingError, whose Next
        // is entry 3; ISpellingError has StartIndex, Length and CorrectiveAction at 3, 4 and 5.
        unsafe {
            let check: unsafe extern "system" fn(Ptr, *const u16, *mut Ptr) -> i32 = std::mem::transmute(method(self.checker, 4));
            let mut e: Ptr = std::ptr::null_mut();
            if check(self.checker, text.as_ptr(), &mut e) != S_OK {
                return bad;
            }
            let Some(errors) = Com::new(&self.apartment, e) else { return bad };
            let next: unsafe extern "system" fn(Ptr, *mut Ptr) -> i32 = std::mem::transmute(method(errors.0, 3));
            for _ in 0..=words.len() * 2 {
                let mut x: Ptr = std::ptr::null_mut();
                if next(errors.0, &mut x) != S_OK {
                    break;
                }
                let Some(x) = Com::new(&self.apartment, x) else { break };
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
            let suggest: unsafe extern "system" fn(Ptr, *const u16, *mut Ptr) -> i32 = std::mem::transmute(method(self.checker, 5));
            let mut e: Ptr = std::ptr::null_mut();
            if suggest(self.checker, w.as_ptr(), &mut e) < 0 {
                return vec![];
            }
            let Some(e) = Com::new(&self.apartment, e) else { return vec![] };
            let mut v = strings(&e, max + 1);
            v.retain(|s| s != word);
            v.truncate(max);
            v
        }
    }
}
