//! What is typed without a key that says it: the accent of a dead key pressed twice, the emoji
//! panel, dictation and other programs that write; and the shortcuts on keyboards without Latin
//! letters.
use super::*;
use winit::keyboard::PhysicalKey;

/// The letter a shortcut goes by. With Control on a Greek, Cyrillic, Arabic or Hebrew keyboard it
/// is the Latin one of the same key, as in any other program. Latin ones have theirs already.
pub(super) fn shortcut(c: char, at: &PhysicalKey, ctrl: bool) -> char {
    if !ctrl || (c as u32) < 0x370 || !c.is_alphabetic() {
        return c;
    }
    let PhysicalKey::Code(k) = at else { return c };
    // KeyA to KeyZ.
    let name = format!("{k:?}");
    match name.strip_prefix("Key").map(str::as_bytes) {
        Some([l]) => l.to_ascii_lowercase() as char,
        _ => c,
    }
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
    fn text_without_a_key() {
        assert_eq!(from_text(Some("´´"), false), Some(Key::Char('´')));
        assert_eq!(from_text(Some("É"), false), Some(Key::Char('é')));
        assert_eq!([from_text(None, false), from_text(Some("\u{13}"), false), from_text(Some("s"), true)], [None; 3]);
        let v = as_keys("É😀\r\n\t\u{1b}");
        assert_eq!(v, [(Key::Char('é'), Some("É".into())), (Key::Char('😀'), Some("😀".into())), (Key::Enter, None), (Key::Tab, None)]);
    }
}
