//! Drop caps: Word keeps the big letter in a frame paragraph (`w:framePr w:dropCap`) before the
//! paragraph it belongs to. The frame takes no room of its own: the first lines of the next
//! paragraph are pushed right by the width of the letter, which is drawn beside them with its
//! baseline on that of the last line it spans.
use super::Motor;
use crate::{Sale, TextoPag, Tras};
use dibujo::{Forma, Orden};
use documento::{Cont, Parrafo};
use std::sync::Arc;

/// Height of capital letters, in ems: close enough for the usual fonts.
const CAP: f32 = 0.7;

/// A drop cap waiting for the paragraph it goes with.
#[derive(Clone)]
pub(crate) struct Pending {
    forma: Arc<Forma>,
    tam: f32,
    color: u32,
    /// What the first lines move to the right (letter and gap).
    indent: f32,
    lines: usize,
    margin: bool,
    distance: f32,
    /// Estimated height of a line of the paragraph.
    line: f32,
    sale: Sale,
}

impl Motor<'_> {
    /// If `p` is the frame of a drop cap for `next`, keeps the letter for it and returns `true`:
    /// the frame itself is not laid out.
    pub(crate) fn prepare_drop_cap(&mut self, p: &Parrafo, next: &Parrafo) -> bool {
        let Some(d) = p.prop.drop_cap else { return false };
        let text: String = p.texto().trim().chars().filter(|c| !c.is_control()).take(12).collect();
        if text.is_empty() || next.prop.drop_cap.is_some() {
            return false;
        }
        let prop = p.trozos.iter().find(|t| matches!(&t.cont, Cont::Texto(s) if !s.trim().is_empty())).map_or(&p.fin, |t| &t.prop).clone();
        let cara = self.cara_de(&prop);
        let line = self.alto_vacio(next);
        let body = next.trozos.iter().find(|t| matches!(t.cont, Cont::Texto(_))).map_or(next.fin.tam, |t| t.prop.tam);
        let lines = d.lines.max(1) as usize;
        // The capitals span from the top of the capitals of the first line to the last baseline.
        let tam = ((lines - 1) as f32 * line / CAP + body).clamp(4., 600.);
        let forma = self.f.formar(&cara, &text);
        let w = forma.ancho * tam;
        let indent = if d.margin { 0. } else { w + d.distance };
        let color = prop.color.unwrap_or(0);
        self.drop = Some(Pending { forma, tam, color, indent, lines, margin: d.margin, distance: d.distance, line, sale: Sale { p: p.id, ini: 0, fijo: false, idioma: prop.idioma } });
        true
    }

    /// Left limit (relative to the column) of line `n` of the paragraph that has a drop cap.
    pub(crate) fn drop_cap_left(&self, p: &Parrafo, n: usize) -> f32 {
        match &self.drop {
            Some(d) if n < d.lines && d.indent > 0. => p.prop.izq.max(0.) + d.indent,
            _ => 0.,
        }
    }

    /// Draws the pending letter beside the lines just placed (top and baseline of each, on the
    /// page) at column position `x`, and returns how far down it reaches.
    pub(crate) fn place_drop_cap(&mut self, p: &Parrafo, x: f32, lines: &[(f32, f32)]) -> Option<f32> {
        let d = self.drop.take()?;
        let first = lines.first()?;
        let base = match lines.get(d.lines - 1) {
            Some(l) => l.1,
            None => first.1 + (d.lines - 1) as f32 * d.line,
        };
        let w = d.forma.ancho * d.tam;
        let left = x + p.prop.izq.max(0.) + p.prop.primera.min(0.);
        let lx = if d.margin { left - w - d.distance } else { left };
        let g = self.pags.last_mut()?;
        g.cuerpo.ord.push(Orden::Texto { x: lx, y: base, tam: d.tam, color: d.color, forma: d.forma.clone(), giro: 0. });
        let top = base - d.tam * CAP;
        g.cuerpo.textos.push(TextoPag { x: lx, y: top, w, h: d.tam * CAP, tam: d.tam, forma: d.forma, tras: Tras::Parrafo, sale: d.sale });
        Some(base + d.tam * 0.05)
    }
}
