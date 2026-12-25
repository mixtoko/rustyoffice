//! What is typed without a key that says it: the accent of a dead key pressed twice, the emoji
//! panel, dictation and other programs that write; and the shortcuts on keyboards without Latin
//! letters.
use super::*;
use winit::keyboard::PhysicalKey;

/// The keys that were already down when the window came to the front. They are not for it: the
/// Enter that closes the system's dialog to save would replace what is selected, before it is
/// saved. winit tells them as pressed (synthetic) on Windows and X11, and then their repetitions.
#[derive(Default)]
pub(super) struct Down(Vec<PhysicalKey>);
impl Down {
    /// Whether a key that is pressed or let go of is to be typed.
    pub(super) fn types(&mut self, k: PhysicalKey, state: ElementState, synthetic: bool, repeat: bool) -> bool {
        self.decide(k, state, synthetic, repeat, cfg!(all(unix, not(target_os = "macos"))))
    }
    /// `unmarked`: the first repetition does not say that it is one (X11), so only letting go
    /// of the key ends it. Otherwise one that is no repetition is a new one: it was let go of
    /// where it was not seen.
    fn decide(&mut self, k: PhysicalKey, state: ElementState, synthetic: bool, repeat: bool, unmarked: bool) -> bool {
        let known = self.0.contains(&k);
        if state == ElementState::Pressed && synthetic {
            if !known {
                self.0.push(k);
            }
            return false;
        }
        let same = state == ElementState::Pressed && (repeat || unmarked);
        if known && !same {
            self.0.retain(|x| *x != k);
        }
        state == ElementState::Pressed && !(known && same)
    }
    /// The window is no longer in front.
    pub(super) fn forget(&mut self) {
        self.0.clear();
    }
}

/// The letter of the key itself in a shortcut with Control and Alt. For Windows both are AltGr: on a
/// Spanish keyboard they give the euro sign with E, and the shortcut would never be found. The real AltGr
/// comes without them, so what it writes is not touched.
#[cfg(windows)]
pub(super) fn plain(c: char, e: &winit::event::KeyEvent, m: Mods) -> char {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
    match e.key_without_modifiers() {
        winit::keyboard::Key::Character(s) if m.ctrl && m.alt => s.chars().next().unwrap_or(c),
        _ => c,
    }
}
#[cfg(not(windows))]
pub(super) fn plain(c: char, _: &winit::event::KeyEvent, _: Mods) -> char {
    c
}
/// The letter a shortcut goes by. With Control on a Greek, Cyrillic, Arabic or Hebrew keyboard it
/// is the Latin one of the same key, as in any other program. Latin ones have theirs already.
pub(super) fn shortcut(c: char, at: &PhysicalKey, ctrl: bool) -> char {
    if !ctrl || (c as u32) < 0x370 || !c.is_alphabetic() {
        return c;
    }
    let PhysicalKey::Code(k) = at else { return c };
    // KeyA to KeyZ.
    let name = format!("{k:?}");
    match name.as_bytes() {
        [b'K', b'e', b'y', l] => l.to_ascii_lowercase() as char,
        _ => c,
    }
}
/// The letter that does with Control what a key with a name of its own does: some keyboards have
/// one for each, and others send them from the mouse.
pub(super) fn named(n: &winit::keyboard::NamedKey) -> Option<char> {
    use winit::keyboard::NamedKey::*;
    Some(match n {
        Copy => 'c',
        Cut => 'x',
        Paste => 'v',
        Undo => 'z',
        Redo => 'y',
        Open => 'o',
        Print => 'p',
        Close => 'w',
        Find => 'f',
        _ => return None,
    })
}
/// The key of an event that has none of its own but types something: two accents, a character
/// from another program.
pub(super) fn from_text(text: Option<&str>, ctrl: bool) -> Option<Key> {
    let c = text?.chars().next().filter(|c| !ctrl && !c.is_control())?;
    Some(Key::Char(c.to_lowercase().next().unwrap_or(c)))
}
/// A text written by the system, as the keyboard would send it.
fn as_keys(s: &str) -> Vec<(Key, Option<String>)> {
    s.replace("\r\n", "\n").chars().filter_map(|c| match c {
        '\n' | '\r' => Some((Key::Enter, None)),
        '\t' => Some((Key::Tab, None)),
        '\u{8}' => Some((Key::Backspace, None)),
        c => from_text(Some(c.encode_utf8(&mut [0; 4])), false).map(|k| (k, Some(c.to_string()))),
    }).collect()
}

impl<P: Screen> Frame<P> {
    /// `Event::Typed`.
    pub(super) fn write(&mut self, e: &ActiveEventLoop, s: &str) {
        for (k, t) in as_keys(s) {
            let o = self.app.key(k, Mods::default(), t.as_deref());
            self.run_request(e, o);
        }
        self.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::KeyCode;

    #[test]
    fn shortcuts_without_latin_letters() {
        let at = |c, k| shortcut(c, &PhysicalKey::Code(k), true);
        assert_eq!([at('ы', KeyCode::KeyS), at('σ', KeyCode::KeyS), at('ש', KeyCode::KeyA), at('ز', KeyCode::KeyZ)], ['s', 's', 'a', 'z']);
        // Latin keyboards say it themselves: `é` is where W is in some, and that would close the tab.
        assert_eq!([at('é', KeyCode::KeyW), at('a', KeyCode::KeyQ), at('ñ', KeyCode::Semicolon)], ['é', 'a', 'ñ']);
        assert_eq!([at('ж', KeyCode::Semicolon), at('€', KeyCode::KeyE)], ['ж', '€'], "not a letter");
        assert_eq!(shortcut('ы', &PhysicalKey::Code(KeyCode::KeyS), false), 'ы');
    }
    #[test]
    fn keys_that_were_already_down() {
        use ElementState::{Pressed, Released};
        let (enter, a) = (PhysicalKey::Code(KeyCode::Enter), PhysicalKey::Code(KeyCode::KeyA));
        for x11 in [false, true] {
            let mut d = Down::default();
            let mut go = |k, state, synthetic, repeat| d.decide(k, state, synthetic, repeat, x11);
            // The usual: pressed, held and let go of.
            assert_eq!([go(a, Pressed, false, false), go(a, Pressed, false, true), go(a, Released, false, false)], [true, true, false]);
            // Down before: neither it nor what it repeats, the first time without saying so in X11.
            assert!(!go(enter, Pressed, true, false));
            assert!(!go(enter, Pressed, false, !x11));
            assert!(!go(enter, Pressed, false, true));
            // Another one meanwhile is typed, and repeats.
            assert!(go(a, Pressed, false, false) && go(a, Pressed, false, true));
            assert!(!go(enter, Pressed, false, true));
            // Let go of and pressed again.
            assert!(!go(enter, Released, false, false));
            assert!(go(enter, Pressed, false, false) && go(enter, Pressed, false, true));
            assert!(!go(enter, Released, false, false));
            // Two of them, and one is let go of.
            assert!(!go(enter, Pressed, true, false) && !go(a, Pressed, true, false));
            assert!(!go(a, Released, false, false));
            assert!(go(a, Pressed, false, false) && !go(enter, Pressed, false, true));
            // The window goes to the back: winit lets go of them, or it is forgotten.
            assert!(!go(enter, Released, true, false));
            assert!(go(enter, Pressed, false, true));
            assert!(!go(enter, Pressed, true, false));
            d.forget();
            assert!(d.decide(enter, Pressed, false, true, x11));
        }
        // Let go of where it was not seen: only where a repetition always says that it is one.
        for (x11, typed) in [(false, true), (true, false)] {
            let mut d = Down::default();
            d.decide(enter, Pressed, true, false, x11);
            assert_eq!(d.decide(enter, Pressed, false, false, x11), typed);
            assert_eq!(d.decide(enter, Pressed, false, true, x11), typed);
        }
    }
    #[test]
    fn text_without_a_key() {
        assert_eq!(from_text(Some("´´"), false), Some(Key::Char('´')));
        assert_eq!(from_text(Some("É"), false), Some(Key::Char('é')));
        assert_eq!([from_text(None, false), from_text(Some("\u{13}"), false), from_text(Some("s"), true)], [None; 3]);
        let v = as_keys("É😀\r\n\t\u{1b}");
        assert_eq!(v, [(Key::Char('é'), Some("É".into())), (Key::Char('😀'), Some("😀".into())), (Key::Enter, None), (Key::Tab, None)]);
    }
}
