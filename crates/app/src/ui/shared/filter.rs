//! «Efectos de la imagen…»: one over the pixels of the chosen picture, seen as it is chosen.
use super::image_map::Board;
use super::points::Points;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use render::filters::{self, Filter};
use std::cell::RefCell;
use std::rc::Rc;

const WHICH: u8 = 1;
const MUCH: u8 = 2;
const EFFECTS: [(&str, Filter); 9] = [
    ("Desenfocar", Filter::Blur),
    ("Enfocar", Filter::Sharpen),
    ("Quitar ruido", Filter::Clean),
    ("Sepia", Filter::Sepia),
    ("Negativo", Filter::Negative),
    ("Pocos colores", Filter::Poster),
    ("Mosaico", Filter::Mosaic),
    ("Lápiz", Filter::Pencil),
    ("Relieve", Filter::Relief),
];

struct Effects {
    points: Points,
    chosen: usize,
    board: Rc<RefCell<Board>>,
    shown: (usize, u8),
}

impl App {
    pub(in crate::ui) fn filter_choice() -> bar::Choice {
        op("Efectos de la imagen…", "", Action::Shared(Cmd::Filter))
    }
    pub(super) fn open_effects(&mut self) {
        let Some(points) = self.picture_points() else { return };
        let board = Rc::new(RefCell::new(Board::to_pick(points.data.clone(), points.clip, points.size)));
        self.shared.board = Some(board.clone());
        let mut e = Effects { points, chosen: 0, board, shown: (usize::MAX, 0) };
        e.show(50);
        self.open_dialog(Box::new(e), vec![(MUCH, "50".into())], MUCH);
    }
}
impl Effects {
    fn much(d: &Dialog) -> Option<u8> {
        d.text(MUCH).trim().trim_end_matches('%').trim().parse::<u8>().ok().filter(|t| (1..=100).contains(t))
    }
    fn show(&mut self, much: u8) {
        if self.shown == (self.chosen, much) {
            return;
        }
        let mut im = self.points.small.clone();
        filters::apply(&mut im, EFFECTS[self.chosen].1, much as f32 / 100.);
        if let Some(b) = render::image_write::fast_png(&im, im.width(), im.height()) {
            self.board.borrow_mut().data = Arc::new(b);
            self.shown = (self.chosen, much);
        }
    }
}
impl Content for Effects {
    fn limits(&self, _: u8) -> Option<(f64, f64)> {
        Some((0., 100.))
    }
    fn title(&self) -> String {
        "Efectos de la imagen".into()
    }
    fn width(&self) -> f32 {
        552.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = EFFECTS.iter().map(|e| crate::lang::tr(e.0).to_string()).collect();
        vec![
            vec![Control::Board(self.board.clone())],
            vec![Control::Label("Efecto".into()), Control::Dropdown { id: WHICH, width: 180., options, selected: self.chosen }, Control::Label("Intensidad (%)".into()), Control::TextField { id: MUCH, width: 44. }],
        ]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        if let Act::Choose(WHICH, k) = a {
            self.chosen = (k as usize).min(EFFECTS.len() - 1);
        }
        if let Some(m) = Self::much(d) {
            self.show(m);
        }
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        app.shared.board = None;
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let m = Self::much(d).ok_or("La intensidad va de 1 a 100")?;
        let (b, ext) = filters::filtered(&self.points.data, EFFECTS[self.chosen].1, m as f32 / 100.)?;
        app.put_points(&self.points, b, ext);
        app.shared.board = None;
        Ok(())
    }
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;
