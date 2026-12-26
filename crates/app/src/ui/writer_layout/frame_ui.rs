//! Position of a floating frame: against the page, the margin or the text, how far, and the
//! side the text goes on.
use super::dialog::{length, Dialog, Line, Target, Value};
use super::*;
use document::edit::FramePosition;
use document::{Place, RelativeTo, WrapSide};

pub(super) const ACROSS: [(&str, RelativeTo); 3] = [("Página", RelativeTo::Page), ("Margen", RelativeTo::Margin), ("Columna", RelativeTo::Text)];
pub(super) const DOWN: [(&str, RelativeTo); 3] = [("Página", RelativeTo::Page), ("Margen", RelativeTo::Margin), ("Párrafo", RelativeTo::Text)];
/// Those of an object that floats, that may be in a margin too.
const ACROSS_OBJECT: [(&str, RelativeTo); 7] = [ACROSS[0], ACROSS[1], ACROSS[2], ("Margen izquierdo", RelativeTo::StartMargin), ("Margen derecho", RelativeTo::EndMargin), ("Margen interior", RelativeTo::Inside), ("Margen exterior", RelativeTo::Outside)];
const DOWN_OBJECT: [(&str, RelativeTo); 5] = [DOWN[0], DOWN[1], DOWN[2], ("Margen superior", RelativeTo::StartMargin), ("Margen inferior", RelativeTo::EndMargin)];
const PLACES: [[&str; 4]; 2] = [["A una distancia", "A la izquierda", "Centrado", "A la derecha"], ["A una distancia", "Arriba", "Centrado", "Abajo"]];
const SIDES: [(&str, WrapSide); 4] = [("A ambos lados", WrapSide::Both), ("Solo antes (a la izquierda)", WrapSide::Left), ("Solo después (a la derecha)", WrapSide::Right), ("En el lado más ancho", WrapSide::Largest)];

pub(super) fn choose<T: PartialEq + Copy>(list: &[(&str, T)], v: T) -> Value {
    Value::Choose(list.iter().position(|x| x.1 == v).unwrap_or(0), list.iter().map(|x| crate::lang::tr(x.0).to_string()).collect())
}

/// The place in the list and the distance of what is at `p`.
pub(super) fn place(p: Place) -> (usize, f32) {
    match p {
        Place::Offset(v) => (0, v),
        Place::Aligned(a) => (1 + (a * 2.).round() as usize, 0.),
    }
}

/// Where to put it across (0) or down (1).
pub(super) fn places(k: usize, at: usize) -> Value {
    Value::Choose(at, PLACES[k].iter().map(|x| crate::lang::tr(x).to_string()).collect())
}

impl App {
    pub(super) fn frame_position_dialog(&mut self) {
        let Some(ov) = self.refreshed_selection() else { return };
        let id = ov.id;
        let Some(f) = self.vw_layout().and_then(|v| v.with_editor(|e| e.frame_position(id))).flatten() else {
            return self.notify(crate::lang::tr("El objeto va en línea con el texto: elige antes otro ajuste"));
        };
        let (h, v) = (place(f.h.1), place(f.v.1));
        let fields = vec![
            ("Horizontal: desde", choose(&ACROSS_OBJECT, f.h.0)),
            ("Distancia horizontal (cm)", length(h.1)),
            ("Vertical: desde", choose(&DOWN_OBJECT, match f.v.0 {
                RelativeTo::Inside => RelativeTo::StartMargin,
                RelativeTo::Outside => RelativeTo::EndMargin,
                r => r,
            })),
            ("Distancia vertical (cm)", length(v.1)),
            ("El texto va", choose(&SIDES, f.side)),
            ("Separación por arriba (cm)", length(f.distance[0])),
            ("Separación por abajo (cm)", length(f.distance[2])),
            ("Separación por la izquierda (cm)", length(f.distance[3])),
            ("Separación por la derecha (cm)", length(f.distance[1])),
            ("Colocación horizontal", places(0, h.0)),
            ("Colocación vertical", places(1, v.0)),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Posición y separación", Target::FramePosition(id), fields, tab);
        d.lines = vec![
            Line::Of(&[0]),
            Line::Of(&[9]),
            Line::Of(&[1]),
            Line::Of(&[2]),
            Line::Of(&[10]),
            Line::Of(&[3]),
            Line::Of(&[4]),
            Line::Of(&[5]),
            Line::Of(&[6]),
            Line::Of(&[7]),
            Line::Of(&[8]),
        ];
        self.open_layout_dialog(d);
    }

    /// A distance that is typed is for something at a distance, and a colour that is chosen takes
    /// the place of a gradient.
    pub(super) fn refresh_object_dialog(&mut self) {
        let Some(d) = &mut self.writer_layout.dialog else { return };
        match d.para {
            Target::FramePosition(_) => {
                for (distance, choice) in [(1, 9), (3, 10)] {
                    if d.focus == distance && !d.is_same(distance) {
                        if let Value::Choose(k, _) = &mut d.fields[choice].1 {
                            *k = 0;
                        }
                    }
                }
            }
            Target::TableProps => super::float_table::follow_place(d),
            Target::Size(..) => super::objects::follow_size(d),
            Target::Fill(_) if !d.is_same(0) && d.fields.len() > 1 => d.fields[1].1 = Value::Check(false),
            _ => {}
        }
    }
    pub(super) fn accept_frame_position(&mut self, d: &Dialog, id: u32) -> Result<(), String> {
        let dist = |i: usize| d.length(i, -70. * CM..=140. * CM);
        let gap = |i: usize| d.length(i, 0. ..=17. * CM);
        let place = |choice: usize, distance: usize| -> Result<Place, String> {
            Ok(match d.selected(choice) {
                0 => Place::Offset(dist(distance)?),
                k => Place::Aligned((k.min(3) - 1) as f32 / 2.),
            })
        };
        let f = FramePosition {
            h: (ACROSS_OBJECT[d.selected(0).min(6)].1, place(9, 1)?),
            v: (DOWN_OBJECT[d.selected(2).min(4)].1, place(10, 3)?),
            side: SIDES[d.selected(4).min(3)].1,
            distance: [gap(5)?, gap(8)?, gap(6)?, gap(7)?],
        };
        self.edit_word(|e, s| e.set_frame_position(s, id, &f));
        Ok(())
    }
}
