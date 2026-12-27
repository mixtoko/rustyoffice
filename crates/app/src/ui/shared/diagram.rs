//! Insert > Diagram: a list of texts with levels that is seen as a diagram while it is typed. The chosen
//! one is changed with it, and the text of a box is made one.
use super::image_map::Board;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use ooxml::diagram::{from_lines, to_lines, Diagram, Kind};
use ooxml::theme::Theme;
use std::cell::RefCell;
use std::rc::Rc;

const KIND: u8 = 1;
const TEXTS: u8 = 2;
const DOWN: u8 = 3;
const UP: u8 = 4;
const NAMES: [&str; Kind::ALL.len()] = ["Lista", "Proceso", "Ciclo", "Organigrama", "Pirámide", "Cronología", "Matriz", "diagrama::Venn", "diagrama::Embudo"];
/// Room for the preview.
const ROOM: (f32, f32) = (380., 300.);
/// Letters smaller than this are said.
const SMALL: f32 = 8.;
/// The least a box with text takes when it is made a diagram.
const LEAST: (f32, f32) = (260., 160.);

/// Where it goes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum To {
    /// The slide, the shape whose place it takes and the empty placeholder it fills.
    Slide { i: usize, old: Option<u32>, place: Option<u32> },
    Text(Option<u32>),
    Sheet(Option<usize>),
}
impl To {
    /// The largest letters.
    fn letters(self) -> f32 {
        match self {
            To::Slide { .. } => 32.,
            To::Text(_) => 14.,
            To::Sheet(_) => 16.,
        }
    }
}
/// An error on its own, and not after what could not be done.
fn sentence(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
struct Maker {
    to: To,
    /// In points; in a sheet and in a slide, also where.
    bbox: [f32; 4],
    kind: Kind,
    /// What it was, if it is being changed.
    was: Option<Diagram>,
    theme: Theme,
    /// Where it is drawn to be seen.
    draft: Box<presentation::edit::Editor>,
    drawn: Option<u32>,
    shown: Option<Diagram>,
    /// The size of its letters, or why it cannot be.
    letter: Result<f32, String>,
    board: Rc<RefCell<Board>>,
}

impl App {
    /// The chosen diagram, to change it, or a new one.
    pub(super) fn open_diagram(&mut self) {
        if let Err(e) = self.open_diagram_of(false) {
            self.notify(e);
        }
    }
    /// A diagram with what the chosen box says, in its place.
    pub(super) fn open_to_diagram(&mut self) {
        if let Err(e) = self.open_diagram_of(true) {
            self.notify(e);
        }
    }
    fn open_diagram_of(&mut self, from_text: bool) -> Result<(), String> {
        const NO: &str = "no se puede editar";
        let (to, bbox, theme, was): (To, [f32; 4], Theme, Option<Diagram>) = match self.view() {
            Some(View::Slides(_)) => {
                self.prepare_slides()?;
                let chosen = self.affected();
                let fonts = &mut self.fonts;
                let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return Err(NO.into()) };
                v.ensure(fonts);
                let (i, page) = (v.current, v.sizes());
                let one = if let [id] = chosen[..] { v.shape(id).map(|s| (id, s.bbox)) } else { None };
                let place = v.object_place(None);
                let title = v.shapes().iter().find(|s| s.placeholder.as_deref() == Some("title")).map(|s| s.bbox);
                let e = v.editor.as_mut().ok_or(NO)?;
                let theme = e.chart_theme(i, fonts)?;
                if from_text {
                    let (id, [x, y, w, h]) = one.ok_or("elige un cuadro con texto")?;
                    let items = e.list_of(i, id).ok_or("elige un cuadro con texto")?;
                    let (w, h) = (w.max(LEAST.0).min(page.0), h.max(LEAST.1).min(page.1));
                    let bbox = [x.min(page.0 - w).max(0.), y.min(page.1 - h).max(0.), w, h];
                    (To::Slide { i, old: Some(id), place: None }, bbox, theme, Some(Diagram { items, ..Diagram::default() }))
                } else if let Some((id, bbox, d)) = one.and_then(|(id, bbox)| Some((id, bbox, e.diagram(i, id)?))) {
                    (To::Slide { i, old: Some(id), place: None }, bbox, theme, Some(d))
                } else {
                    let bbox = place.map_or_else(|| {
                        let c = [page.0 * 0.1, page.1 * 0.14, page.0 * 0.8, page.1 * 0.72];
                        // Under the title, and as wide.
                        let top = title.map(|t| t[1] + t[3]).filter(|y| *y < page.1 * 0.45);
                        top.map_or(c, |y| [c[0], y + 6., c[2], page.1 * 0.94 - y - 6.])
                    }, |p| p.1);
                    (To::Slide { i, old: None, place: place.map(|p| p.0) }, bbox, theme, None)
                }
            }
            Some(View::Word(_)) if !from_text => {
                self.prepare_word()?;
                let chosen = self.selected_object_id();
                let size = self.chosen_box();
                let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return Err(NO.into()) };
                let s = v.selection()?;
                let (theme, room, was) = v.with_editor_mut(|e| (e.theme(), e.diagram_room(s), chosen.and_then(|id| Some((id, e.diagram(id)?))))).ok_or(NO)?;
                match was.zip(size) {
                    Some(((id, d), c)) => (To::Text(Some(id)), [0., 0., c[2], c[3]], theme, Some(d)),
                    None => (To::Text(None), [0., 0., room.0, room.1], theme, None),
                }
            }
            Some(View::Sheet(_)) if !from_text => {
                if !self.can_edit() {
                    return Ok(());
                }
                let (_, _, (row, col)) = self.active().ok_or(NO)?;
                let p = self.tabs.get_mut(self.current).ok_or(NO)?;
                let View::Sheet(v) = &mut p.view else { return Err(NO.into()) };
                let (h, e) = (v.sheet().ok_or(NO)?, p.editor.as_mut().ok_or(NO)?);
                let one = if let [::spreadsheet::objects_many::Item::Object(k)] = v.picks()[..] { Some(k) } else { None };
                let was = one.and_then(|k| Some((k, e.diagram(&v.workbook, v.idx, k)?)));
                let theme = v.workbook.styles.theme.clone();
                let points = |b: [f64; 4]| b.map(|x| x as f32 * 0.75);
                match was {
                    Some((k, d)) => (To::Sheet(Some(k)), points(::spreadsheet::objects::bbox(&h, &h.objects.get(k).ok_or(NO)?.anchor)), theme, Some(d)),
                    None => (To::Sheet(None), points([h.width.pos(col) + 8., h.height.pos(row) + 8., 600., 340.]), theme, None),
                }
            }
            _ => return Err(if from_text { "elige un cuadro con texto" } else { NO }.into()),
        };
        let kind = was.as_ref().map(|d| d.kind).unwrap_or_default();
        let text = was.as_ref().map(|d| to_lines(&d.items)).unwrap_or_default();
        let was = was.filter(|_| !from_text);
        let board = Rc::new(RefCell::new(Board::to_see(vec![], (bbox[2], bbox[3]), ROOM)));
        let mut m = Maker { to, bbox, kind, was, theme, draft: Box::new(presentation::edit::Editor::blank_drawing()), drawn: None, shown: None, letter: Ok(0.), board };
        m.show(self, &text);
        self.open_dialog(Box::new(m), vec![(TEXTS, text)], TEXTS);
        // What is typed goes on with what there is, instead of taking its place.
        if let Some(f) = self.dialog.as_mut().and_then(|d| d.fields.get_mut(&TEXTS)) {
            f.set(f.text.len(), false);
        }
        Ok(())
    }
    /// Whether the chosen object of a text, or the only one of a sheet, was made as a diagram.
    pub(in crate::ui) fn diagram_choice(&mut self) -> Option<bar::Choice> {
        let word = self.selected_object_id();
        let ours = match self.tabs.get_mut(self.current).map(|p| (&mut p.view, &mut p.editor))? {
            (View::Word(v), _) => word.is_some_and(|id| v.with_editor(|e| e.diagram(id).is_some()) == Some(true)),
            (View::Slides(v), _) => {
                let (i, sel) = (v.current, v.sel.clone());
                let groups = sel.len() == 1 && v.shape(sel[0]).is_some_and(|s| s.group);
                groups && v.editor.as_mut().is_some_and(|e| e.diagram(i, sel[0]).is_some())
            }
            (View::Sheet(v), Some(e)) => match v.picks()[..] {
                [::spreadsheet::objects_many::Item::Object(k)] => v.workbook.is_group(v.idx, k) && e.diagram(&v.workbook, v.idx, k).is_some(),
                _ => false,
            },
            _ => false,
        };
        ours.then(|| op("Editar diagrama…", "", Action::Shared(Cmd::Diagram)))
    }
    fn put_diagram(&mut self, m: &Maker, d: &Diagram) -> Result<(), String> {
        let most = m.to.letters();
        let size = (m.bbox[2], m.bbox[3]);
        if let To::Slide { i, old, place } = m.to {
            let done = self.with_slides(|v, f| {
                v.leave_text();
                let id = v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                    let id = e.put_diagram(i, old, d, m.bbox, most, f, None)?.0;
                    if let Some(p) = place {
                        e.take_out(i, &[p])?;
                    }
                    Ok(id)
                })?;
                v.sel = vec![id];
                Ok(())
            });
            return done.ok_or_else(|| self.why());
        }
        let faces = [false, true].map(|bold| self.fonts.find(&m.theme.minor, bold, false));
        let fonts = &mut self.fonts;
        let drawn = d.lay_out(size, most, &mut |s, bold| fonts.width(&faces[bold as usize], s));
        match m.to {
            To::Text(old) => {
                let groups = |app: &mut App| if let Some(View::Word(v)) = app.view() { v.with_editor(|e| e.drawn_groups()).unwrap_or_default() } else { vec![] };
                let before = groups(self);
                let mut done = false;
                self.edit_word(|e, s| {
                    let s = e.put_diagram(s, old, d, &drawn, size)?;
                    done = true;
                    Ok(s)
                });
                if !done {
                    return Err(self.why());
                }
                if let Some(id) = old.or_else(|| groups(self).into_iter().find(|g| !before.contains(g))) {
                    self.choose_object(id);
                }
            }
            To::Sheet(old) => {
                let [x, y, w, h] = m.bbox.map(|v| v as f64 / 0.75);
                let k = self.dialog_edit(|e, v| e.put_diagram(&mut v.workbook, v.idx, old, d, &drawn, [x, y, w, h]))?;
                if let Some(v) = self.sheet_view() {
                    v.pick(vec![::spreadsheet::objects_many::Item::Object(k)]);
                    v.reveal_object(k);
                }
            }
            To::Slide { .. } => {}
        }
        Ok(())
    }
    /// What was said of what could not be done.
    fn why(&mut self) -> String {
        self.tabs.get_mut(self.current).and_then(|p| p.note.take()).unwrap_or_default()
    }
}
impl Maker {
    fn diagram(&self, text: &str) -> Diagram {
        Diagram { kind: self.kind, items: from_lines(text) }
    }
    /// Draws it as it will be; with nothing written, with some words.
    fn show(&mut self, app: &mut App, text: &str) {
        let mut d = self.diagram(text);
        if d.items.is_empty() {
            let word = crate::lang::tr("Texto");
            d.items = from_lines(&(1..=3).map(|k| format!("{word} {k}\n")).collect::<String>());
        }
        if self.shown.as_ref() == Some(&d) {
            return;
        }
        let [_, _, w, h] = self.bbox;
        let made = self.draft.put_diagram(0, self.drawn, &d, [0., 0., w, h], self.to.letters(), &mut app.fonts, Some(&self.theme));
        self.letter = made.map(|(id, letter)| {
            self.drawn = Some(id);
            letter
        });
        self.shown = Some(d);
        let (Ok(_), Some(id)) = (&self.letter, self.drawn) else { return };
        let Ok((shapes, _)) = self.draft.draw_shape(0, id, &mut app.fonts) else { return };
        let edge = w.max(h) * 0.02;
        let area = [-edge, -edge, w + 2. * edge, h + 2. * edge];
        let mut commands = vec![Command::Rect { x: area[0], y: area[1], w: area[2], h: area[3], color: self.theme.colors[1] }];
        commands.extend(shapes);
        if let Some(b) = crate::ui::clip_io::paint_preview(&commands, area, ROOM) {
            self.board.replace(Board::to_see(b, (area[2], area[3]), ROOM));
        }
    }
}
impl Content for Maker {
    fn title(&self) -> String {
        "Diagrama".into()
    }
    fn width(&self) -> f32 {
        720.
    }
    fn button(&self) -> Option<&'static str> {
        Some(if matches!(self.to, To::Slide { old: None, .. } | To::Text(None) | To::Sheet(None)) { "Insertar" } else { "Aceptar" })
    }
    fn levels(&self, id: u8) -> bool {
        id == TEXTS
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = NAMES.iter().map(|n| crate::ui::menus::named(n).to_string()).collect();
        let left = vec![
            vec![Control::Label("Tipo".into())],
            vec![Control::Dropdown { id: KIND, width: 270., options, selected: self.kind as usize }],
            vec![Control::Label("Textos, uno en cada línea".into())],
            vec![Control::Lines { id: TEXTS, width: 270., rows: 9 }],
            vec![Control::Button { id: DOWN, text: "Bajar de nivel".into() }, Control::Button { id: UP, text: "Subir de nivel".into() }],
        ];
        let said = match &self.letter {
            Err(e) => sentence(crate::lang::tr(e)),
            Ok(l) if *l < SMALL => trf!("Con tanto texto, la letra queda en {} puntos", crate::regional::decimal(l.to_string())),
            _ => crate::lang::tr("Tab y Mayús+Tab cambian el nivel; Ctrl+Tab pasa a lo siguiente").to_string(),
        };
        vec![vec![Control::Column(286., left), Control::Board(self.board.clone())], vec![Control::Text(said)]]
    }
    fn on_typed(&mut self, app: &mut App, d: &mut Dialog, _: u8) {
        self.show(app, d.text(TEXTS));
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(KIND, k) => self.kind = Kind::ALL[(k as usize).min(Kind::ALL.len() - 1)],
            // What is typed goes on where it was.
            Act::Button(b @ (DOWN | UP)) => {
                d.change_level(TEXTS, b == DOWN);
                d.focus = TEXTS;
            }
            _ => {}
        }
        self.show(app, d.text(TEXTS));
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let d = self.diagram(d.text(TEXTS));
        d.check()?;
        if self.was.as_ref() == Some(&d) {
            return Ok(());
        }
        app.put_diagram(self, &d)
    }
}

#[cfg(test)]
#[path = "diagram_tests.rs"]
mod tests;
