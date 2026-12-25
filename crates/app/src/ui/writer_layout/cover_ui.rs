//! «Portada…»: what the first page says and how it is laid out, as it will be seen.
use super::tools::Tool;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog as Window};
use crate::ui::shared::image_map::Board;
use crate::word_view::WordView;
use document::edit::{CoverText, COVERS};
use std::cell::RefCell;
use std::rc::Rc;

const LOOK: u8 = 1;
/// The first of its four texts.
const TEXTS: u8 = 2;
const NAMES: [&str; 4] = ["Título", "Subtítulo", "Autor", "Fecha"];
/// Room for the page, and the pixels it has.
const ROOM: (f32, f32) = (230., 280.);
const PIXELS: f32 = 560.;

struct Cover {
    chosen: usize,
    board: Rc<RefCell<Board>>,
    /// Those of the document, for the page that is shown.
    colors: document::edit::ColorsAndFonts,
    shown: Option<(usize, CoverText)>,
}

impl App {
    pub(super) fn cover_options(&self) -> Vec<bar::Choice> {
        let tool = |t: Tool| Action::WriterLayout(Am::Tool(t));
        let Some(View::Word(v)) = self.view() else { return vec![] };
        let mut o = vec![op("Página en blanco", "", tool(Tool::BlankPage)), op("Portada…", "", tool(Tool::Cover))];
        if v.with_editor(|e| e.has_cover()) == Some(true) {
            o.push(op("Quitar la portada", "", tool(Tool::RemoveCover)));
        }
        o
    }
    pub(super) fn open_cover(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some((old, data, colors)) = self.vw_layout().and_then(|v| v.with_editor_mut(|e| (e.cover_text(), e.doc.field_data.clone(), e.colors_and_fonts()))) else { return };
        let text = old.unwrap_or_else(|| {
            let or = |s: &str, d: String| if s.trim().is_empty() { d } else { s.to_string() };
            [or(&data.title, String::new()), data.subject.clone(), or(&data.author, crate::settings::user_name()), crate::templates::texts::long_date(&ooxml::text_language())]
        });
        let board = Rc::new(RefCell::new(Board::to_see(vec![], (595., 842.), ROOM)));
        let mut c = Cover { chosen: 0, board, colors, shown: None };
        c.show(self, &text);
        let fields = text.into_iter().zip(TEXTS..).map(|(t, id)| (id, t)).collect();
        self.open_dialog(Box::new(c), fields, TEXTS);
    }
}
impl Cover {
    fn said(d: &Window) -> CoverText {
        std::array::from_fn(|k| d.text(TEXTS + k as u8).trim().to_string())
    }
    /// The page as it will be, with a word in the place of the title until there is one.
    fn show(&mut self, app: &mut App, text: &CoverText) {
        let now = (self.chosen, text.clone());
        if self.shown.as_ref() == Some(&now) {
            return;
        }
        let mut said = text.clone();
        if said[0].trim().is_empty() {
            said[0] = crate::lang::tr(NAMES[0]).to_string();
        }
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        let (colors, heading, body) = &self.colors;
        if e.set_colors_and_fonts(s, "x", *colors, heading, body).and_then(|s| e.put_cover(s, self.chosen, &said)).is_err() {
            return;
        }
        let mut v = WordView::fresh(vec![]);
        v.set_editor(e, &mut app.fonts);
        let Some(p) = v.pages.first() else { return };
        let k = PIXELS / p.width.max(p.height).max(1.);
        let (w, h) = (((p.width * k) as usize).max(1), ((p.height * k) as usize).max(1));
        let m = crate::ui::impress::Map::from_page(p, w, h, 0xFFFFFF, &mut app.painter);
        let rgb: Vec<u8> = m.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]).collect();
        if let Some(b) = render::image_write::png(&rgb, w as u32, h as u32, image::ExtendedColorType::Rgb8) {
            self.board.replace(Board::to_see(b, (w as f32, h as f32), ROOM));
            self.shown = Some(now);
        }
    }
}
impl Content for Cover {
    fn title(&self) -> String {
        "Portada".into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn rows(&self, _: &Window) -> Vec<Vec<Control>> {
        let options = COVERS.iter().map(|c| crate::lang::tr(c).to_string()).collect();
        let mut v = vec![vec![Control::Label("Diseño".into())], vec![Control::Dropdown { id: LOOK, width: 260., options, selected: self.chosen }]];
        for (n, id) in NAMES.iter().zip(TEXTS..) {
            v.extend([vec![Control::Label((*n).into())], vec![Control::TextField { id, width: 260. }]]);
        }
        vec![vec![Control::Column(290., v), Control::Board(self.board.clone())]]
    }
    fn touch(&mut self, app: &mut App, d: &mut Window, a: Act) {
        if let Act::Choose(LOOK, k) = a {
            self.chosen = (k as usize).min(COVERS.len() - 1);
        }
        self.show(app, &Self::said(d));
    }
    fn on_typed(&mut self, app: &mut App, d: &mut Window, _: u8) {
        self.show(app, &Self::said(d));
    }
    fn accept(&mut self, app: &mut App, d: &mut Window) -> Result<(), String> {
        let (k, t) = (self.chosen, Self::said(d));
        if t[0].is_empty() {
            return Err("escribe al menos el título".into());
        }
        app.edit_word(|e, s| e.put_cover(s, k, &t));
        // What is written goes on where it was, but what is new is there to be seen.
        if let Some(v) = app.vw_layout() {
            v.go_to_page(0);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "cover_tests.rs"]
mod tests;
