//! Tools > Hyphenation Options, and the keys for soft hyphens (Ctrl+-), non-breaking hyphens
//! (Ctrl+Shift+-) and non-breaking spaces (Ctrl+Shift+Space).
use super::dialog::{Dialog, Target, Value};
use super::*;
use document::typography::HyphenOptions;

impl App {
    pub(super) fn hyphen_options_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let o = v.document().map(|d| d.hyphen_options).unwrap_or_default();
        let fields = vec![
            ("Zona de separación (cm)", Value::Text(TextField::new(&cm(o.zone)))),
            ("Guiones seguidos como máximo (0: sin límite)", Value::Text(TextField::new(&o.limit.to_string()))),
            ("No separar palabras en MAYÚSCULAS", Value::Check(o.no_caps)),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Opciones de separación silábica", Target::HyphenOptions, fields, tab));
    }

    pub(super) fn accept_hyphen_options(&mut self, d: &Dialog) -> Result<(), String> {
        let zone = number(&d.text(0)).filter(|z| (0. ..=5.).contains(z)).ok_or(crate::lang::tr("La zona va de 0 a 5 cm"))? * CM;
        let limit = d.text(1).trim().parse::<u8>().ok().filter(|n| *n <= 99).ok_or(crate::lang::tr("Los guiones seguidos van de 0 a 99"))?;
        let o = HyphenOptions { zone, limit, no_caps: d.is_checked(2) };
        self.edit_in_background(|e, s| e.set_hyphen_options(s, o));
        Ok(())
    }

    /// The character a key combination types in the text, if it is one of these.
    pub(super) fn special_character_key(&mut self, k: Key, m: Mods) -> bool {
        if !m.ctrl || m.alt || self.focus.is_some() || !self.is_word_layout() {
            return false;
        }
        let c = match k {
            Key::Char('-') if !m.shift => "\u{AD}",
            Key::Char('-' | '_') if m.shift => "\u{2011}",
            Key::Char(' ') if m.shift => "\u{A0}",
            _ => return false,
        };
        self.in_word(|v, f| v.write(f, c));
        true
    }
}
