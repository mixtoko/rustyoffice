//! Automatic hyphenation in the line breaker: the word that does not fit at the end of a line
//! is split at the last hyphenation point that leaves room for the hyphen.
//!
//! Only the word that overflows each line is looked at, and only in the paragraphs being laid
//! out again; the points of each word are cached by `ortografia::hyphen`.
use crate::paginas::Motor;
use crate::parrafo::{espaciar, Atomo, Tipo};
use crate::Sale;
use std::sync::Arc;

/// Language code of a text (`es-ES`): its own, or the default one.
pub(crate) fn language(idioma: u16) -> Arc<str> {
    documento::idioma::nombre(idioma).unwrap_or_else(ortografia::hyphen::default_language)
}

impl Motor<'_> {
    /// Splits a text atom into the part that fits in `room` points with its hyphen, the hyphen
    /// and the rest. `None` if the word has no hyphenation point that fits.
    pub(crate) fn hyphenate_atom(&mut self, a: &Atomo, room: f32) -> Option<[Atomo; 3]> {
        let Tipo::Texto(f) = &a.tipo else { return None };
        if a.sale.fijo || a.prop.idioma == documento::idioma::SIN_REVISION || room <= 0. {
            return None;
        }
        let text = f.texto.to_string();
        let points = ortografia::hyphen::hyphenate(&language(a.prop.idioma), &text);
        if points.is_empty() {
            return None;
        }
        let hyphen = self.f.formar(&a.cara, "-");
        let hw = hyphen.ancho * a.tam;
        let b = points.iter().rev().map(|p| *p as usize).find(|&b| b < text.len() && text.is_char_boundary(b) && f.x_de(b) * a.tam + hw <= room)?;
        let part = |m: &mut Self, s: &str, from: usize| {
            let f = m.f.formar(&a.cara, s);
            let f = espaciar(&f, a.prop.espaciado / a.tam);
            Atomo { ancho: f.ancho * a.tam, tipo: Tipo::Texto(f), sale: Sale { ini: a.sale.ini + from as u32, ..a.sale }, ..a.clone() }
        };
        let mut first = part(self, &text[..b], 0);
        first.corte = false;
        let mut rest = part(self, &text[b..], b);
        rest.nota = None;
        let mark = Atomo { ancho: hw, tipo: Tipo::Guion(hyphen), corte: true, nota: None, sale: Sale { ini: a.sale.ini + b as u32, ..a.sale }, ..a.clone() };
        Some([first, mark, rest])
    }
}
