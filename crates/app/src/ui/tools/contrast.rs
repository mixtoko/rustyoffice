//! High contrast themes, light and dark (Tools > Preferences > High contrast): black on white
//! or white on black, strong lines and an accent that keeps at least 4.5:1 with the text on it
//! and 3:1 with the background it marks.
use crate::Theme;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

pub(crate) const HIGH_CONTRAST_LIGHT: Theme = Theme {
    background: 0xFFFFFF,
    bar: 0xFFFFFF,
    field: 0xFFFFFF,
    over: 0xFFF0A0,
    line: 0x000000,
    text: 0x000000,
    muted: 0x262626,
    accent: 0x0037B3,
    button: 0x0037B3,
    workspace: 0xD9D9D9,
    sheet_border: 0x000000,
    active_header: 0xB9CCFF,
    handle: 0x3A3A3A,
    warning: 0xFFE066,
};
pub(crate) const HIGH_CONTRAST_DARK: Theme = Theme {
    background: 0x000000,
    bar: 0x000000,
    field: 0x000000,
    over: 0x3D3300,
    line: 0xFFFFFF,
    text: 0xFFFFFF,
    muted: 0xE6E6E6,
    accent: 0x1F6FF0,
    button: 0x1F6FF0,
    workspace: 0x262626,
    sheet_border: 0xFFFFFF,
    active_header: 0x003C8F,
    handle: 0xC8C8C8,
    warning: 0x5C4800,
};

pub(crate) const KEY: &str = "contraste";
/// 0 not read yet, 1 normal, 2 high: read once from the settings, already in memory at startup.
static HEIGHT: AtomicU8 = AtomicU8::new(0);
#[cfg(test)]
thread_local! {
    /// Tests run in parallel threads: each keeps its own.
    static IN_TEST: std::cell::Cell<u8> = const { std::cell::Cell::new(1) };
}
fn state() -> u8 {
    #[cfg(test)]
    return IN_TEST.get();
    #[cfg(not(test))]
    HEIGHT.load(Relaxed)
}
pub(crate) fn set(on: bool) {
    #[cfg(test)]
    IN_TEST.set(1 + on as u8);
    HEIGHT.store(1 + on as u8, Relaxed);
}
pub(crate) fn height() -> bool {
    match state() {
        0 => {
            let on = crate::settings::current().value(KEY) == Some("alto");
            HEIGHT.store(1 + on as u8, Relaxed);
            on
        }
        v => v == 2,
    }
}
/// The theme to paint with.
pub(crate) fn theme(dark: bool) -> &'static Theme {
    match (height(), dark) {
        (true, false) => &HIGH_CONTRAST_LIGHT,
        (true, true) => &HIGH_CONTRAST_DARK,
        (false, false) => &crate::LIGHT,
        (false, true) => &crate::DARK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(c: u32) -> f64 {
        let f = |v: u32| {
            let v = v as f64 / 255.;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c >> 16 & 255) + 0.7152 * f(c >> 8 & 255) + 0.0722 * f(c & 255)
    }
    fn contrast(a: u32, b: u32) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn are_readable() {
        for t in [&HIGH_CONTRAST_LIGHT, &HIGH_CONTRAST_DARK] {
            for background in [t.background, t.bar, t.field, t.over, t.active_header, t.warning] {
                assert!(contrast(t.text, background) >= 7., "{:06X} on {background:06X}", t.text);
                assert!(contrast(t.muted, background) >= 4.5);
            }
            assert!(contrast(t.line, t.bar) >= 3.);
            assert!(contrast(t.accent, t.field) >= 3., "focus rings show");
            assert!(contrast(0xFFFFFF, t.button) >= 4.5, "white text on the main buttons");
        }
    }
    /// WCAG AA: 4.5:1 what is read and 3:1 what is pressed, or shows where one is.
    #[test]
    fn the_usual_ones_too() {
        for (name, t) in [("light", &crate::LIGHT), ("dark", &crate::DARK)] {
            let mut bad = vec![];
            let mut check = |what: &str, a: u32, b: u32, least: f64| {
                let k = contrast(a, b);
                if k < least {
                    bad.push(format!("{name}, {what}: {a:06X} on {b:06X}, {k:.2}"));
                }
            };
            for b in [t.background, t.bar, t.field, t.over, t.workspace, t.active_header] {
                check("text", t.text, b, 4.5);
                check("muted", t.muted, b, 4.5);
            }
            check("warning", t.text, t.warning, 4.5);
            check("main button", 0xFFFFFF, t.button, 4.5);
            for b in [t.bar, t.field] {
                check("text with the accent", t.accent, b, 4.5);
                check("focus", t.accent, b, 3.);
                check("main button around", t.button, b, 3.);
                check("edge of a field", t.handle, b, 3.);
            }
            assert!(bad.is_empty(), "{bad:#?}");
        }
    }
}
