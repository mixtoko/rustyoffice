//! Characters that come without a key of the keyboard (`VK_PACKET`): the emoji panel (Win+.),
//! voice typing, the touch keyboard and the programs that write abbreviations out. winit says they
//! are an unknown key, and loses those that take two UTF-16 units: they are taken from the queue
//! before it sees them.
//!
//! It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::ui::{Event, EventSender};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::OnceLock;

#[repr(C)]
struct Msg {
    window: *mut c_void,
    message: u32,
    wp: usize,
    lp: isize,
    time: u32,
    at: [i32; 2],
}
#[cfg_attr(windows, link(name = "user32"))]
extern "system" {
    fn TranslateMessage(m: *const Msg) -> i32;
    fn PeekMessageW(m: *mut Msg, window: *mut c_void, from: u32, to: u32, remove: u32) -> i32;
}
const WM_KEYDOWN: u32 = 0x100;
const WM_CHAR: u32 = 0x102;
const VK_PACKET: usize = 0xE7;

static SENDER: OnceLock<EventSender> = OnceLock::new();
thread_local! {
    /// The first half of a character, until the second one comes.
    static HALF: Cell<Option<u16>> = const { Cell::new(None) };
}
/// Whoever writes what comes.
pub fn send_to(em: EventSender) {
    let _ = SENDER.set(em);
}

/// Looks at a message of the queue; `true` if it was one of these and nobody else is to see it.
pub fn take(m: *const c_void) -> bool {
    let m = m.cast::<Msg>();
    // SAFETY: winit passes the MSG that it has just read.
    let (window, packet) = unsafe { ((*m).window, (*m).message == WM_KEYDOWN && (*m).wp & 0xFFFF == VK_PACKET) };
    let Some(em) = SENDER.get().filter(|_| packet) else { return false };
    let mut units = vec![];
    // SAFETY: the message is as it was read; its characters go to the queue, and those of this
    // window are read from there into a MSG of our own. 1 = PM_REMOVE.
    unsafe {
        TranslateMessage(m);
        let mut c: Msg = std::mem::zeroed();
        while units.len() < 64 && PeekMessageW(&mut c, window, WM_CHAR, WM_CHAR, 1) != 0 {
            units.push(c.wp as u16);
        }
    }
    let t = HALF.with(|h| {
        let (t, rest) = join(h.take(), &units);
        h.set(rest);
        t
    });
    if !t.is_empty() {
        em(Event::Typed(t));
    }
    true
}
/// Lets the programs that wait for an answer of the windows of this thread have it. The queue stays
/// as it is.
pub fn answer_waiting() {
    // SAFETY: a MSG of our own. 0 = PM_NOREMOVE.
    unsafe {
        let mut m: Msg = std::mem::zeroed();
        PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, 0);
    }
}
/// The text of some units after what was pending, and what is pending now.
fn join(half: Option<u16>, units: &[u16]) -> (String, Option<u16>) {
    let mut v: Vec<u16> = half.into_iter().chain(units.iter().copied()).collect();
    let rest = v.pop_if(|u| (0xD800..0xDC00).contains(u));
    (char::decode_utf16(v).flatten().collect(), rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn halves_are_joined() {
        assert_eq!(join(None, &[0xE9]), ("é".into(), None));
        let (t, half) = join(None, &[0xD83D]);
        assert_eq!((t.as_str(), half), ("", Some(0xD83D)));
        assert_eq!(join(half, &[0xDE00]), ("😀".into(), None));
        assert_eq!(join(None, &[0x61, 0xD83D, 0xDE00, 0xD83D]), ("a😀".into(), Some(0xD83D)));
        // Half a character that never got the other.
        assert_eq!(join(Some(0xD83D), &[0x61]), ("a".into(), None));
    }
}
