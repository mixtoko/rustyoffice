//! Position of a floating frame: against the page, the margin or the text, how far, and the
//! side the text goes on.
use super::dialog::{Dialog, Target, Value};
use super::*;
use document::edit::FramePosition;
use document::{RelativeTo, WrapSide};

const ACROSS: [(&str, RelativeTo); 3] = [("Página", RelativeTo::Page), ("Margen", RelativeTo::Margin), ("Columna", RelativeTo::Text)];
const DOWN: [(&str, RelativeTo); 3] = [("Página", RelativeTo::Page), ("Margen", RelativeTo::Margin), ("Párrafo", RelativeTo::Text)];
const SIDES: [(&str, WrapSide); 4] = [("A ambos lados", WrapSide::Both), ("Solo antes (a la izquierda)", WrapSide::Left), ("Solo después (a la derecha)", WrapSide::Right), ("En el lado más ancho", WrapSide::Largest)];

fn choose<T: PartialEq + Copy>(list: &[(&str, T)], v: T) -> Value {
    Value::Choose(list.iter().position(|x| x.1 == v).unwrap_or(0), list.iter().map(|x| crate::lang::tr(x.0).to_string()).collect())
}

impl App {
    pub(super) fn frame_position_dialog(&mut self) {
        let Some(ov) = self.refreshed_selection() else { return };
        let id = ov.id;
        let Some(f) = self.vw_layout().and_then(|v| v.with_editor(|e| e.frame_position(id))).flatten() else {
            return self.notify(crate::lang::tr("El objeto va en línea con el texto: elige antes otro ajuste"));
        };
        let fields = vec![
            ("Horizontal: desde", choose(&ACROSS, f.h.0)),
            ("Distancia horizontal (cm)", Value::Text(TextField::new(&cm(f.h.1)))),
            ("Vertical: desde", choose(&DOWN, f.v.0)),
            ("Distancia vertical (cm)", Value::Text(TextField::new(&cm(f.v.1)))),
            ("El texto va", choose(&SIDES, f.side)),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Posición", Target::FramePosition(id), fields, tab));
    }

    pub(super) fn accept_frame_position(&mut self, d: &Dialog, id: u32) -> Result<(), String> {
        let dist = |i: usize| number(&d.text(i)).filter(|v| (-70. ..=140.).contains(v)).map(|v| v * CM).ok_or(crate::lang::tr("La distancia va de -70 a 140 cm"));
        let f = FramePosition {
            h: (ACROSS[d.selected(0).min(2)].1, dist(1)?),
            v: (DOWN[d.selected(2).min(2)].1, dist(3)?),
            side: SIDES[d.selected(4).min(3)].1,
        };
        self.edit_word(|e, s| e.set_frame_position(s, id, &f));
        Ok(())
    }
}
