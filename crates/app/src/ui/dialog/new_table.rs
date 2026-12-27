//! A new table of the size that is typed, for texts, slides and drawings.
use super::super::impress::placing::Fit;
use super::super::writer_layout::table_look::{kind_name, looks};
use super::*;
use document::edit::{LookKind, NewLook, TableLook};

const ROWS: u8 = 1;
const COLUMNS: u8 = 2;
const STYLE: u8 = 3;
const HEADER: u8 = 4;
/// The place in the list of the one without lines.
const BARE: usize = 1;

struct NewTable {
    /// Rows and columns that can be asked for here.
    most: (usize, usize),
    text: Option<Text>,
}
/// What only the tables of a text have.
struct Text {
    header: bool,
    /// Identifiers and names: those are after the plain grid and the one without lines.
    styles: Vec<String>,
    names: Vec<String>,
    at: usize,
    sample: Vec<Vec<CellLook>>,
}
impl Text {
    fn look(&self) -> NewLook {
        match self.at.checked_sub(BARE + 1).and_then(|i| self.styles.get(i)) {
            Some(s) => NewLook::Style(TableLook { style: s.clone(), parts: [true, false, false, false, true, false] }),
            None if self.at == BARE => NewLook::Bare,
            None => NewLook::Grid,
        }
    }
    fn draw(&mut self, app: &mut App) {
        let look = self.look();
        let t = if let NewLook::Style(l) = &look { app.with_word_editor(|e| e.sample_table(l, 7, 5)).flatten() } else { None };
        let line = matches!(look, NewLook::Grid).then_some((0.5, 0x808080));
        self.sample = t.map_or_else(|| vec![vec![CellLook { borders: [line; 4], ..Default::default() }; 5]; 7], |t| looks(&t));
    }
}
fn number(d: &Dialog, id: u8, most: usize, what: &'static str) -> Result<usize, String> {
    d.text(id).trim().parse().ok().filter(|n| (1..=most).contains(n)).ok_or_else(|| trf!("{}: escribe un número entre 1 y {}", crate::lang::tr(what), most))
}
impl Content for NewTable {
    fn title(&self) -> String {
        "Insertar tabla".into()
    }
    fn width(&self) -> f32 {
        if self.text.is_some() { 580. } else { 320. }
    }
    fn button(&self) -> Option<&'static str> {
        Some("Insertar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let field = |id: u8, name: &str| vec![Control::Column(110., vec![vec![Control::Label(name.into())]]), Control::TextField { id, width: 80. }];
        let mut v = vec![field(ROWS, "Filas"), field(COLUMNS, crate::lang::trc("menú", "Columnas"))];
        if let Some(t) = &self.text {
            v.push(vec![Control::Checkbox { id: HEADER, text: "Repetir la primera fila en cada página".into(), on: t.header }]);
            v.push(vec![Control::List { id: STYLE, width: 270., rows: 9, options: t.names.clone(), selected: t.at }, Control::TableSample(t.sample.clone())]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        let Some(t) = &mut self.text else { return };
        match a {
            Act::Toggle(HEADER) => t.header = !t.header,
            Act::Choose(STYLE, i) => {
                t.at = (i as usize).min(BARE + t.styles.len());
                t.draw(app);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (rows, cols) = (number(d, ROWS, self.most.0, "Filas")?, number(d, COLUMNS, self.most.1, crate::lang::trc("menú", "Columnas"))?);
        match &self.text {
            Some(t) => {
                let (look, header) = (t.look(), t.header);
                app.edit_word(|e, s| e.insert_table_as(s, rows, cols, header, &look));
            }
            None => app.table_on_slide(rows, cols),
        }
        // Said here, where the numbers can still be changed.
        match app.tabs.get_mut(app.current).and_then(|p| p.note.take()) {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

impl App {
    fn with_word_editor<T>(&mut self, f: impl FnOnce(&mut document::edit::Editor) -> T) -> Option<T> {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => v.with_editor_mut(f),
            _ => None,
        }
    }
    /// A table on the slide, ready to type in it.
    pub(in crate::ui) fn table_on_slide(&mut self, rows: usize, cols: usize) {
        let high = presentation::edit::ROW_HEIGHT * rows as f32;
        if let Some(id) = self.with_slides(|v, f| v.insert_object(f, Fit::Width(high), |e, i, _| e.insert_table(i, rows, cols))) {
            self.type_in(id);
        }
    }
    pub(in crate::ui) fn open_table_size(&mut self) {
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = None;
        }
        let (most, text) = match self.view() {
            Some(View::Word(_)) => {
                if let Err(e) = self.prepare_word() {
                    return self.notify(e);
                }
                let list = self.with_word_editor(|e| e.table_looks("")).unwrap_or_default();
                // A plain grid is the first one, without any style.
                let list: Vec<_> = list.into_iter().filter(|l| l.in_document || !matches!(l.own, Some((LookKind::Plain, _)))).collect();
                let names = ["Cuadrícula", "Sin bordes"].iter().map(|n| crate::lang::tr(n).to_string()).chain(list.iter().map(|x| x.own.map_or_else(|| x.name.clone(), |(k, c)| kind_name(k, c)))).collect();
                let mut t = Text { header: true, styles: list.into_iter().map(|x| x.style).collect(), names, at: 0, sample: vec![] };
                t.draw(self);
                (document::edit::MAX_TABLE, Some(t))
            }
            Some(View::Slides(_)) => {
                if let Err(e) = self.prepare_slides() {
                    return self.notify(e);
                }
                (presentation::edit::MAX_TABLE, None)
            }
            _ => return,
        };
        self.open_dialog(Box::new(NewTable { most, text }), vec![(ROWS, "3".into()), (COLUMNS, "3".into())], ROWS);
        if let Some(c) = self.dialog.as_mut().and_then(|d| d.fields.get_mut(&COLUMNS)) {
            c.all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn act(b: &mut Bench, a: Act) {
        b.paint();
        b.action(Action::Dialog(a));
    }
    fn size(b: &mut Bench, rows: &str, cols: &str) {
        let d = b.app.dialog.as_mut().expect("dialog");
        d.set(ROWS, rows);
        d.set(COLUMNS, cols);
    }
    fn in_text(b: &Bench) -> Option<(usize, usize, bool)> {
        let Some(View::Word(v)) = b.app.view() else { panic!("not a text") };
        let d = v.document()?;
        let t = d.sections[0].blocks.iter().find_map(|x| if let document::Block::Table(t) = x { Some(t) } else { None })?;
        Some((t.rows.len(), t.rows[0].cells.len(), t.rows[0].cells[0].background.is_some()))
    }

    #[test]
    fn typed_size_heading_and_style_in_a_text() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        // From the grid, with the keyboard: under its last row there is «More…».
        b.action(Action::TableMenu);
        b.key(Key::Up, false);
        b.key(Key::Enter, false);
        assert!(b.app.menu.is_none() && b.app.dialog.is_some());
        size(&mut b, "0", "4");
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.as_ref().unwrap().note.as_ref().unwrap().contains("1000"));
        // After the grid and the one without lines, the first with a filled heading.
        act(&mut b, Act::Choose(STYLE, 2));
        size(&mut b, "40", "10");
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none());
        assert_eq!(in_text(&b), Some((40, 10, true)));
        b.paint();
        b.key(Key::Char('z'), true);
        assert_eq!(in_text(&b), None);
        b.key(Key::Char('y'), true);
        assert_eq!(in_text(&b), Some((40, 10, true)));
        // Too many cells: it is said, and the dialog stays.
        act(&mut b, Act::Open(Open::NewTable));
        size(&mut b, "1000", "63");
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    }
    #[test]
    fn a_table_without_lines() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        act(&mut b, Act::Open(Open::NewTable));
        act(&mut b, Act::Choose(STYLE, BARE as u16));
        act(&mut b, Act::Accept);
        assert_eq!(in_text(&b), Some((3, 3, false)));
        let Some(View::Word(v)) = b.app.view() else { panic!("not a text") };
        let blocks = &v.document().unwrap().sections[0].blocks;
        let Some(t) = blocks.iter().find_map(|x| if let document::Block::Table(t) = x { Some(t) } else { None }) else { panic!("no table") };
        assert!(t.rows.iter().flat_map(|r| &r.cells).all(|c| c.borders.iter().all(Option::is_none)));
    }
    #[test]
    fn typed_size_on_a_slide_and_a_drawing() {
        for make in [App::new_presentation as fn(&mut App), App::new_drawing] {
            let mut b = Bench::new();
            make(&mut b.app);
            b.paint();
            // «More…» of the grid.
            b.action(Action::TableMenu);
            act(&mut b, Act::Open(Open::NewTable));
            size(&mut b, "12", "9");
            b.key(Key::Enter, false);
            assert!(b.app.dialog.is_none());
            let cells = b.app.slides().unwrap().shapes().iter().map(|s| s.cells.len()).max();
            assert_eq!(cells, Some(108));
            b.key(Key::Esc, false);
            b.app.make(Action::Undo);
            b.paint();
            assert_eq!(b.app.slides().unwrap().shapes().iter().map(|s| s.cells.len()).max().unwrap_or(0), 0);
        }
    }
    /// Without the mouse, wherever the last click was: under its button, or over the document, on its first cell.
    #[test]
    fn the_grid_opens_in_its_place_with_the_keyboard() {
        for make in [App::new_document as fn(&mut App), App::new_presentation, App::new_drawing] {
            let mut b = Bench::new();
            make(&mut b.app);
            b.paint();
            b.app.menu_pos = (0., 0.);
            b.app.by_key = true;
            let button = b.app.areas.iter().find(|z| z.1 == Action::TableMenu).map(|z| z.0);
            b.action(Action::TableMenu);
            let m = b.app.menu.as_ref().unwrap();
            assert!(m.y > 40. && button.is_none_or(|c| (m.x, m.y) == (c[0], c[1] + c[3] + 1.)), "{:?} {button:?}", (m.x, m.y));
        }
    }
    #[test]
    fn the_grid_with_the_keyboard() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        b.action(Action::TableMenu);
        for k in [Key::Down, Key::Down, Key::Right, Key::Right, Key::Right, Key::Left, Key::Enter] {
            b.key(k, false);
            b.paint();
        }
        assert_eq!(in_text(&b), Some((2, 3, false)));
        assert!(b.app.menu.is_none());
    }
}
