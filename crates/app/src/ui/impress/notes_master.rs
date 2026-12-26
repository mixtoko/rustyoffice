//! The notes master: how the pages with notes are printed.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::*;
use presentation::edit::FooterDate;
use presentation::{Edges, NotesPage};

const FONT: u8 = 10;
const LETTERS: u8 = 11;
const SLIDE: u8 = 12;
const HEADER: u8 = 13;
const FOOTER: u8 = 14;
const DATE: u8 = 15;
const NUMBER: u8 = 16;
const SAME: u8 = 17;

/// Width of the slide over that of the page, for each choice.
const SIZES: [(&str, f32); 4] = [("Pequeña", 0.45), ("Mediana", 0.63), ("Grande", 0.8), ("A todo el ancho", 0.92)];

/// The page with the slide `k` times as wide, and the notes in the room left under it.
fn with_slide(x: &NotesPage, k: f32, (sw, sh): (f32, f32)) -> NotesPage {
    let (w, h) = x.size;
    let top = h * 0.08;
    let wide = w * k;
    let high = (wide * sh / sw.max(1.)).min(h * 0.6);
    let y = top + high + h * 0.04;
    NotesPage { slide: [(w - wide) / 2., top, wide, high], body: [w * 0.1, y, w * 0.8, h * 0.92 - y], ..x.clone() }
}

impl App {
    pub(super) fn open_notes_master(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let slide = v.sizes();
        let page = v.notes_page();
        let fields = vec![(FONT, page.font.clone().unwrap_or_default()), (LETTERS, page.letters.to_string()), (HEADER, page.header.clone()), (FOOTER, page.footer.clone())];
        self.open_dialog(Box::new(NotesMaster { page, slide, size: 0 }), fields, FONT);
    }
    pub(super) fn open_handout_master(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let page = v.notes_page();
        let own = page.of_handouts().edges();
        let fields = vec![(HEADER, own.header.clone()), (FOOTER, own.footer.clone())];
        self.open_dialog(Box::new(HandoutMaster { same: page.handout.is_none(), own, page }), fields, SAME);
    }
}

/// How several slides in a page are printed: with what the notes have, or with their own.
struct HandoutMaster {
    page: NotesPage,
    same: bool,
    own: Edges,
}
impl Content for HandoutMaster {
    fn title(&self) -> String {
        "Patrón de documentos".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Checkbox { id: SAME, text: "Lo mismo que en las páginas de notas".into(), on: self.same }]];
        if !self.same {
            v.extend([
                vec![Control::Label("Encabezado".into()), Control::TextField { id: HEADER, width: 330. }],
                vec![Control::Label("Pie de página".into()), Control::TextField { id: FOOTER, width: 330. }],
                vec![Control::Checkbox { id: DATE, text: "Fecha".into(), on: self.own.date.is_some() }, Control::Checkbox { id: NUMBER, text: "Número de página".into(), on: self.own.number }],
            ]);
        }
        v.push(vec![Control::Muted("Se ve al imprimir varias diapositivas en cada hoja.".into())]);
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(SAME) => self.same = !self.same,
            Act::Toggle(DATE) => self.own.date = if self.own.date.is_some() { None } else { Some(FooterDate::Auto(1)) },
            Act::Toggle(NUMBER) => self.own.number = !self.own.number,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let line = |id| d.text(id).trim().chars().take(1000).collect::<String>();
        let own = Edges { header: line(HEADER), footer: line(FOOTER), ..self.own.clone() };
        let handout = (!self.same && own != self.page.edges()).then(|| Box::new(own));
        let x = NotesPage { handout, ..self.page.clone() };
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_notes_page(&x)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

struct NotesMaster {
    page: NotesPage,
    slide: (f32, f32),
    /// 0 leaves the boxes as they are.
    size: usize,
}
impl Content for NotesMaster {
    fn title(&self) -> String {
        "Patrón de notas".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut options = vec!["Como está".to_string()];
        options.extend(SIZES.iter().map(|s| s.0.to_string()));
        vec![
            vec![Control::Label("Fuente".into()), Control::TextField { id: FONT, width: 200. }, Control::Label("Tamaño".into()), Control::TextField { id: LETTERS, width: 60. }],
            vec![Control::Label("Diapositiva".into()), Control::Dropdown { id: SLIDE, width: 220., options, selected: self.size }],
            vec![Control::Label("Encabezado".into()), Control::TextField { id: HEADER, width: 330. }],
            vec![Control::Label("Pie de página".into()), Control::TextField { id: FOOTER, width: 330. }],
            vec![Control::Checkbox { id: DATE, text: "Fecha".into(), on: self.page.date.is_some() }, Control::Checkbox { id: NUMBER, text: "Número de página".into(), on: self.page.number }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(SLIDE, k) if k as usize <= SIZES.len() => self.size = k as usize,
            Act::Toggle(DATE) => self.page.date = if self.page.date.is_some() { None } else { Some(FooterDate::Auto(1)) },
            Act::Toggle(NUMBER) => self.page.number = !self.page.number,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let letters = number(d.text(LETTERS)).filter(|n| (4. ..=96.).contains(n)).ok_or("escribe un tamaño entre 4 y 96")? as f32;
        let mut x = match self.size.checked_sub(1).and_then(|k| SIZES.get(k)) {
            Some(s) => with_slide(&self.page, s.1, self.slide),
            None => self.page.clone(),
        };
        let line = |id| d.text(id).trim().chars().take(1000).collect::<String>();
        x.letters = letters;
        x.font = Some(line(FONT)).filter(|f| !f.is_empty());
        (x.header, x.footer) = (line(HEADER), line(FOOTER));
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_notes_page(&x)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn the_dialog() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.open_notes_master();
        b.paint();
        let d = b.app.dialog.as_mut().unwrap();
        d.set(HEADER, "Course");
        d.set(LETTERS, "20");
        b.app.dialog_action(Act::Toggle(NUMBER));
        b.app.dialog_action(Act::Choose(SLIDE, 1));
        b.paint();
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.dialog.is_none());
        let p = b.app.slides().unwrap().notes_page();
        assert_eq!((p.header.as_str(), p.letters, p.number, &p.date), ("Course", 20., true, &None));
        assert!((p.slide[2] - p.size.0 * 0.45).abs() < 0.5 && p.body[1] > p.slide[1] + p.slide[3]);
        b.app.make(Action::Undo);
        assert_eq!(b.app.slides().unwrap().notes_page().header, "");
    }

    #[test]
    fn the_handouts_have_their_own() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.open_handout_master();
        b.paint();
        b.app.dialog_action(Act::Toggle(SAME));
        b.app.dialog.as_mut().unwrap().set(HEADER, "For you");
        b.app.dialog_action(Act::Toggle(NUMBER));
        b.paint();
        b.app.key(Key::Enter, Mods::default(), None);
        let p = b.app.slides().unwrap().notes_page();
        assert_eq!((p.header.as_str(), p.of_handouts().header.as_str(), p.of_handouts().number, p.number), ("", "For you", true, false));
        b.app.open_handout_master();
        b.app.dialog_action(Act::Toggle(SAME));
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.slides().unwrap().notes_page().handout.is_none());
    }
}
