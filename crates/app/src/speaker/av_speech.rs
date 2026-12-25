//! The voices of macOS, through `AVSpeechSynthesizer`. Its framework is loaded when something is
//! read, not when the program starts. It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::*;
use crate::platform::objc::{class, class_addMethod, message, ns_string, objc_allocateClassPair, objc_registerClassPair, rust_string, sel, Id, Sel};
use std::collections::VecDeque;
use std::ffi::{c_int, c_void};
use std::sync::Mutex;

/// `NSRange`, in UTF-16.
#[repr(C)]
#[derive(Clone, Copy)]
struct Range {
    at: usize,
    len: usize,
}
/// What its delegate has heard: the phrase, by its address, and what happens with it. All of it
/// comes through the loop of this same thread.
#[derive(Clone, Copy)]
enum Heard {
    Began,
    Word(usize),
    Ended,
}
static HEARD: Mutex<VecDeque<(usize, Heard)>> = Mutex::new(VecDeque::new());
fn note(u: Id, h: Heard) {
    HEARD.lock().unwrap_or_else(|e| e.into_inner()).push_back((u as usize, h));
}
unsafe extern "C" fn began(_: Id, _: Sel, _: Id, u: Id) {
    note(u, Heard::Began);
}
unsafe extern "C" fn ended(_: Id, _: Sel, _: Id, u: Id) {
    note(u, Heard::Ended);
}
unsafe extern "C" fn word(_: Id, _: Sel, _: Id, r: Range, u: Id) {
    note(u, Heard::Word(r.at));
}

struct Pool(Id);
impl Pool {
    fn new() -> Pool {
        // SAFETY: the class is always there; it is drained by the thread that made it.
        unsafe { Pool(message!(message!(class(c"NSAutoreleasePool"), c"alloc"; Id), c"init"; Id)) }
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        // SAFETY: as above, and only once.
        unsafe { message!(self.0, c"drain"; ()) };
    }
}

pub struct System {
    /// It lives as long as the process.
    synthesizer: Id,
    turn: unsafe extern "C" fn(Id, f64, u8) -> c_int,
    mode: Id,
    /// The phrases it has, each one kept until it ends.
    said: Vec<(Id, Speech)>,
    voices: Vec<Voice>,
}
/// From 0 to 1, where 0.5 is the usual one and the ends are far from it.
fn rate(speed: u32) -> f32 {
    let d = speed as f32 / 100. - 1.;
    (0.5 + if d < 0. { d * 0.3 } else { d * 0.1 }).clamp(0.1, 0.7)
}
impl System {
    /// # Safety
    /// On the main thread of its own process, with a pool.
    unsafe fn start() -> Result<(System, Vec<Voice>), String> {
        for lib in [c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation", c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation"] {
            if libc::dlopen(lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL).is_null() {
                return Err(format!("no library: {}", lib.to_string_lossy()));
            }
        }
        let turn = libc::dlsym(libc::RTLD_DEFAULT, c"CFRunLoopRunInMode".as_ptr());
        let mode = libc::dlsym(libc::RTLD_DEFAULT, c"kCFRunLoopDefaultMode".as_ptr()) as *const Id;
        if turn.is_null() || mode.is_null() || class(c"AVSpeechSynthesizer").is_null() {
            return Err("no synthesizer".into());
        }
        let turn = std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Id, f64, u8) -> c_int>(turn);
        let c = objc_allocateClassPair(class(c"NSObject"), c"RustyOfficeSpeaker".as_ptr(), 0);
        if c.is_null() {
            return Err("no class for its delegate".into());
        }
        // Two objects each; the range is a structure of two numbers without a sign.
        class_addMethod(c, sel(c"speechSynthesizer:didStartSpeechUtterance:"), began as *const c_void, c"v@:@@".as_ptr());
        class_addMethod(c, sel(c"speechSynthesizer:didFinishSpeechUtterance:"), ended as *const c_void, c"v@:@@".as_ptr());
        class_addMethod(c, sel(c"speechSynthesizer:didCancelSpeechUtterance:"), ended as *const c_void, c"v@:@@".as_ptr());
        class_addMethod(c, sel(c"speechSynthesizer:willSpeakRangeOfSpeechString:utterance:"), word as *const c_void, c"v@:@{_NSRange=QQ}@".as_ptr());
        objc_registerClassPair(c);
        let delegate = message!(message!(c, c"alloc"; Id), c"init"; Id);
        let synthesizer = message!(message!(class(c"AVSpeechSynthesizer"), c"alloc"; Id), c"init"; Id);
        if delegate.is_null() || synthesizer.is_null() {
            return Err("no synthesizer".into());
        }
        message!(synthesizer, c"setDelegate:", delegate => Id; ());
        let mut voices = vec![];
        let all = message!(class(c"AVSpeechSynthesisVoice"), c"speechVoices"; Id);
        let n = if all.is_null() { 0 } else { message!(all, c"count"; usize) };
        for i in 0..n.min(MAX_VOICES) {
            let v = message!(all, c"objectAtIndex:", i => usize; Id);
            let of = |t: Id| rust_string(t).unwrap_or_default();
            voices.push(Voice { id: of(message!(v, c"identifier"; Id)), lang: of(message!(v, c"language"; Id)), name: of(message!(v, c"name"; Id)) });
        }
        Ok((System { synthesizer, turn, mode: *mode, said: vec![], voices: voices.clone() }, voices))
    }
}
impl Engine for System {
    fn open() -> Result<(System, Vec<Voice>), String> {
        let _pool = Pool::new();
        // SAFETY: the main thread of the process; every object is checked before it is used, and each
        // message has the types of its header.
        unsafe { System::start() }
    }
    fn say(&mut self, s: &Speech) -> Result<(), String> {
        let _pool = Pool::new();
        // SAFETY: as above. The phrase is ours until it ends; its voice may be null, which is the usual one.
        unsafe {
            let u = message!(message!(class(c"AVSpeechUtterance"), c"alloc"; Id), c"initWithString:", ns_string(&s.text) => Id; Id);
            if u.is_null() {
                return Err("no phrase".into());
            }
            let kind = class(c"AVSpeechSynthesisVoice");
            let mut v: Id = std::ptr::null_mut();
            if !s.voice.is_empty() {
                v = message!(kind, c"voiceWithIdentifier:", ns_string(&s.voice) => Id; Id);
            }
            if v.is_null() && !s.lang.is_empty() {
                // The one that the user has for it; one of another country, by its name.
                v = message!(kind, c"voiceWithLanguage:", ns_string(&s.lang) => Id; Id);
            }
            if let Some(x) = for_language(self.voices.iter(), &s.lang).filter(|_| v.is_null()) {
                v = message!(kind, c"voiceWithIdentifier:", ns_string(&x.id) => Id; Id);
            }
            if !v.is_null() {
                message!(u, c"setVoice:", v => Id; ());
            }
            message!(u, c"setRate:", rate(s.speed) => f32; ());
            message!(self.synthesizer, c"speakUtterance:", u => Id; ());
            self.said.push((u, s.clone()));
        }
        Ok(())
    }
    fn stop(&mut self) -> Result<(), String> {
        const AT_ONCE: isize = 0;
        let _pool = Pool::new();
        // SAFETY: as above. Each phrase is released once, and the synthesizer keeps what it still needs.
        unsafe {
            message!(self.synthesizer, c"stopSpeakingAtBoundary:", AT_ONCE => isize; i8);
            for (u, _) in self.said.drain(..) {
                message!(u, c"autorelease"; Id);
            }
        }
        HEARD.lock().unwrap_or_else(|e| e.into_inner()).clear();
        Ok(())
    }
    fn next(&mut self, wait: Duration) -> Result<Next, String> {
        let until = Instant::now() + wait;
        loop {
            let h = HEARD.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
            if let Some((u, h)) = h {
                let Some(i) = self.said.iter().position(|x| x.0 as usize == u) else { continue };
                let n = self.said[i].1.n;
                return Ok(match h {
                    Heard::Began => Next::Began(n),
                    Heard::Word(at) => Next::Word(n, from_utf16(&self.said[i].1.text, at)),
                    Heard::Ended => {
                        // SAFETY: ours, and released once.
                        unsafe { message!(self.said.remove(i).0, c"release"; ()) };
                        Next::Ended(n)
                    }
                });
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(Next::Nothing);
            }
            let _pool = Pool::new();
            let begun = Instant::now();
            // SAFETY: the mode is a constant of the system. It comes back when something happens.
            unsafe { (self.turn)(self.mode, left.as_secs_f64(), 1) };
            // With nothing to wait for it does not wait.
            if begun.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(left.min(Duration::from_millis(3)));
            }
        }
    }
}
