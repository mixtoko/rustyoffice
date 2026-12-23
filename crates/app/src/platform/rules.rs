//! What each system expects, decided without asking it anything: keys on a Mac, how shortcuts
//! are written there, names Windows cannot have, `file://` addresses. It is compiled on every
//! system so that its tests run on all of them.
// No system uses all of it.
#![allow(dead_code)]
use crate::ui::{Key, Mods};
use std::borrow::Cow;

/// The modifier keys as they are on the keyboard, before Command stands for Control.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Held {
    pub shift: bool,
    pub control: bool,
    pub option: bool,
    pub command: bool,
}

/// What a key means on a Mac, in the terms the rest of the program uses (those of a PC).
/// In a spreadsheet Command and Option with the arrows keep jumping between blocks of data.
pub fn mac_key(k: Key, h: Held, sheet: bool) -> (Key, Mods) {
    let m = Mods { ctrl: h.control || h.command, shift: h.shift, alt: h.option };
    let plain = Mods { ctrl: false, alt: false, ..m };
    let ctrl = Mods { ctrl: true, alt: false, ..m };
    match k {
        // Option is how `@`, `#`, `[` or `~` are typed: it is not Alt.
        Key::Char(_) if h.option && !m.ctrl => (k, plain),
        // By lines and to the ends of the document.
        Key::Left if h.command && !sheet => (Key::Home, plain),
        Key::Right if h.command && !sheet => (Key::End, plain),
        Key::Up if h.command && !sheet => (Key::Home, ctrl),
        Key::Down if h.command && !sheet => (Key::End, ctrl),
        // By words and paragraphs.
        Key::Left | Key::Right | Key::Up | Key::Down if h.option && !m.ctrl && !sheet => (k, ctrl),
        Key::Backspace | Key::Delete if h.option && !m.ctrl => (k, ctrl),
        _ => (k, m),
    }
}

/// A shortcut of the tables (`Ctrl+Mayús+S`) as Mac menus write it: `⇧⌘S`. `name` gives the
/// key's name in the interface language. Empty if it cannot be typed there.
pub fn mac_shortcut<'a>(s: &'a str, name: impl Fn(&'a str) -> &'a str) -> String {
    // The last one can be `+` itself.
    let cut = s.char_indices().next_back().and_then(|(i, _)| s[..i].rfind('+')).map_or(0, |i| i + 1);
    let key = &s[cut..];
    let has = |p: &str| s[..cut].split('+').any(|x| x == p);
    let (ctrl, alt, shift) = (has("Ctrl"), has("Alt"), has("Mayús"));
    if alt && !ctrl && key.chars().count() == 1 {
        return String::new();
    }
    // Command does something else with these on every Mac; the real Control key still works.
    let own = ctrl && (matches!(key, "Tab" | "F5" | "Espacio") || !alt && !shift && matches!(key, "H" | "M"));
    let mut o = String::new();
    for (on, c) in [(own, '⌃'), (alt, '⌥'), (shift, '⇧'), (ctrl && !own, '⌘')] {
        o.extend(on.then_some(c));
    }
    o + name(key)
}
/// The same in the middle of a sentence («Pulsa Ctrl+O»), where the word is clearer.
pub fn mac_sentence(s: &str) -> Cow<'_, str> {
    let mut o = Cow::Borrowed(s);
    for (from, to) in [("Ctrl+", "Cmd+"), ("Strg+", "Cmd+")] {
        if o.contains(from) {
            o = Cow::Owned(o.replace(from, to));
        }
    }
    o
}

/// Device names: opening or creating `CON` or `aux.docx` talks to a device, not to a file.
fn is_device(stem: &str) -> bool {
    let s = stem.trim_end_matches([' ', '.']).to_ascii_uppercase();
    let numbered = |p: &str| s.strip_prefix(p).is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    matches!(s.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT")
}
/// A file name to propose, without what the system does not admit. The rest stays as it is.
pub fn file_name(name: &str, windows: bool) -> String {
    let bad = |c: char| c == '/' || c.is_control() || windows && matches!(c, '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*');
    let mut s: String = name.chars().map(|c| if bad(c) { '-' } else { c }).collect();
    if windows {
        s.truncate(s.trim_end_matches([' ', '.']).len());
        if is_device(s.split('.').next().unwrap_or("")) {
            s.insert(0, '_');
        }
    }
    // 255 bytes is the most that common file systems take; the extension is kept.
    if s.len() > 240 {
        let ext = s.rfind('.').filter(|i| s.len() - i <= 12).map(|i| s[i..].to_string()).unwrap_or_default();
        let end = (0..=240 - ext.len()).rev().find(|i| s.is_char_boundary(*i)).unwrap_or(0);
        s.truncate(end);
        s += &ext;
    }
    if s.trim().is_empty() { "-".into() } else { s }
}

/// A Windows path as people write it, without the `\\?\` that long ones carry.
pub fn plain_path(p: &str) -> Cow<'_, str> {
    match p.strip_prefix(r"\\?\UNC\") {
        Some(r) => Cow::Owned(format!(r"\\{r}")),
        None => Cow::Borrowed(p.strip_prefix(r"\\?\").unwrap_or(p)),
    }
}
/// `file:` address of an absolute Windows path: `file:///C:/a.docx`, `file://server/share/a.docx`.
pub fn windows_url(p: &str) -> String {
    let t = plain_path(p);
    let (mut s, t) = match t.strip_prefix(r"\\") {
        Some(r) => (String::from("file://"), r),
        None => (String::from("file:///"), &*t),
    };
    for b in t.bytes() {
        match b {
            b'\\' => s.push('/'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => s.push(b as char),
            _ => s += &format!("%{b:02X}"),
        }
    }
    s
}

/// A window (left, top, width and height) moved, and made smaller if need be, so that all of it is
/// in what the screen leaves free of bars.
pub fn inside(w: [f64; 4], free: [f64; 4]) -> [f64; 4] {
    if free[2] < 1. || free[3] < 1. {
        return w;
    }
    let along = |at: f64, size: f64, from: f64, room: f64| {
        let size = size.min(room);
        (at.min(from + room - size).max(from), size)
    };
    let ((x, w1), (y, h1)) = (along(w[0], w[2], free[0], free[2]), along(w[1], w[3], free[1], free[3]));
    [x, y, w1, h1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_window_is_seen() {
        // 1920x1080 at 150 %, with the taskbar: the usual laptop.
        let laptop = [0., 0., 1920., 1008.];
        assert_eq!(inside([78., 78., 1794., 1256.], laptop), [78., 0., 1794., 1008.]);
        assert_eq!(inside([900., 500., 1194., 839.], laptop), [726., 169., 1194., 839.], "only moved");
        assert_eq!(inside([100., 50., 700., 500.], laptop), [100., 50., 700., 500.]);
        // A screen on the left, and one that says nothing.
        assert_eq!(inside([-3000., 10., 700., 500.], [-1920., 0., 1920., 1080.]), [-1920., 10., 700., 500.]);
        assert_eq!(inside([1., 2., 3., 4.], [0.; 4]), [1., 2., 3., 4.]);
    }

    const CMD: Held = Held { shift: false, control: false, option: false, command: true };
    const OPTION: Held = Held { shift: false, control: false, option: true, command: false };

    #[test]
    fn mac_keys() {
        let ctrl = Mods { ctrl: true, ..Default::default() };
        let none = Mods::default();
        assert_eq!(mac_key(Key::Char('s'), CMD, false), (Key::Char('s'), ctrl));
        assert_eq!(mac_key(Key::Char('s'), Held { control: true, ..Default::default() }, false), (Key::Char('s'), ctrl));
        assert_eq!(mac_key(Key::Char('@'), OPTION, false), (Key::Char('@'), none), "Option types");
        assert_eq!(mac_key(Key::Char('k'), Held { option: true, ..CMD }, false), (Key::Char('k'), Mods { ctrl: true, alt: true, shift: false }));
        for (k, h, r, m) in [
            (Key::Left, CMD, Key::Home, none),
            (Key::Right, CMD, Key::End, none),
            (Key::Up, CMD, Key::Home, ctrl),
            (Key::Down, CMD, Key::End, ctrl),
            (Key::Left, OPTION, Key::Left, ctrl),
            (Key::Backspace, OPTION, Key::Backspace, ctrl),
        ] {
            assert_eq!(mac_key(k, h, false), (r, m), "{k:?} {h:?}");
            // Shift extends the selection in all of them.
            assert_eq!(mac_key(k, Held { shift: true, ..h }, false), (r, Mods { shift: true, ..m }));
        }
        // In a sheet, to the edge of the data.
        assert_eq!(mac_key(Key::Left, CMD, true), (Key::Left, ctrl));
        assert_eq!(mac_key(Key::Right, Held { shift: true, ..OPTION }, true), (Key::Right, Mods { alt: true, shift: true, ctrl: false }), "it groups columns");
        assert_eq!(mac_key(Key::F5, Held::default(), false), (Key::F5, none));
    }
    #[test]
    fn mac_shortcuts() {
        for (s, r) in [
            ("Ctrl+S", "⌘S"),
            ("Ctrl+Mayús+S", "⇧⌘S"),
            ("Ctrl+Alt+K", "⌥⌘K"),
            ("Ctrl++", "⌘+"),
            ("Ctrl+Mayús++", "⇧⌘+"),
            ("Ctrl+-", "⌘-"),
            ("Ctrl+M", "⌃M"),
            ("Ctrl+Mayús+Tab", "⌃⇧Tab"),
            ("Mayús+F3", "⇧F3"),
            ("F5", "F5"),
            ("Alt+=", ""),
            ("", ""),
        ] {
            assert_eq!(mac_shortcut(s, |k| k), r, "{s}");
        }
        assert_eq!(mac_shortcut("Ctrl+Espacio", |k| if k == "Espacio" { "Space" } else { k }), "⌃Space");
        assert_eq!(mac_sentence("Pulsa Ctrl+O o arrastra"), "Pulsa Cmd+O o arrastra");
        assert!(matches!(mac_sentence("Abrir"), Cow::Borrowed("Abrir")));
    }
    #[test]
    fn names_a_system_admits() {
        assert_eq!(file_name("Informe: ¿final?.docx", true), "Informe- ¿final-.docx");
        assert_eq!(file_name("Informe: ¿final?.docx", false), "Informe: ¿final?.docx");
        assert_eq!(file_name("a/b\n.pdf", false), "a-b-.pdf");
        for (s, r) in [("con.docx", "_con.docx"), ("AUX", "_AUX"), ("Lpt1.tar.gz", "_Lpt1.tar.gz"), ("com¹.txt", "_com¹.txt"), ("nul .txt", "_nul .txt"), ("console.docx", "console.docx"), ("com10.docx", "com10.docx"), ("fin. . ", "fin")] {
            assert_eq!(file_name(s, true), r);
        }
        let long = file_name(&format!("{}.docx", "ñ".repeat(300)), true);
        assert!(long.len() <= 240 && long.ends_with("ñ.docx"));
        assert_eq!(file_name(" ", false), "-");
        assert_eq!(file_name("...", true), "-");
    }
    #[test]
    fn windows_addresses() {
        assert_eq!(windows_url(r"C:\a b\ñ.docx"), "file:///C:/a%20b/%C3%B1.docx");
        assert_eq!(windows_url(r"\\?\C:\x\y.pdf"), "file:///C:/x/y.pdf");
        assert_eq!(windows_url(r"\\nas\docs\a#1.pdf"), "file://nas/docs/a%231.pdf");
        assert_eq!(windows_url(r"\\?\UNC\nas\docs\a.pdf"), "file://nas/docs/a.pdf");
        assert_eq!(plain_path(r"\\?\UNC\nas\x"), r"\\nas\x");
    }
}
