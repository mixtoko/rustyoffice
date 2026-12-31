//! Finding by format and by style: what the find bar looks for, only where it looks like this;
//! with nothing written, everything that does.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::picker;
use presentation::edit::{BodyPos, Match};
use search::{join, Format, Letters};
use std::collections::HashMap;

const FONT: u8 = 1;
const SIZE_FIELD: u8 = 2;
const COLOR: u8 = 3;
const STYLE: u8 = 4;
/// Bold, italic, underline and strike go from here.
const MARKS: u8 = 10;
const FROM_CURSOR: u8 = 20;
const NOTHING: u8 = 21;

struct Ask {
    format: Format,
    /// Id or name in the document, and how it is shown.
    styles: Vec<(String, String)>,
    /// Not what to look for, but what replaced text gets.
    new: bool,
}
fn marks(f: &mut Format) -> [(&'static str, &mut Option<bool>); 4] {
    [("Negrita", &mut f.bold), ("Cursiva", &mut f.italic), ("Subrayado", &mut f.underline), ("Tachado", &mut f.strike)]
}
fn size_text(s: Option<f32>) -> String {
    s.map_or(String::new(), picker::size_text)
}
impl Ask {
    fn put(&self, d: &mut Dialog) {
        d.set(FONT, self.format.font.as_deref().unwrap_or(""));
        d.set(SIZE_FIELD, &size_text(self.format.size));
    }
}
impl Content for Ask {
    fn follows_theme(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        if self.new { "Formato del texto reemplazado" } else { "Buscar por formato" }.into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn button(&self) -> Option<&'static str> {
        Some(if self.new { "Aceptar" } else { "Buscar" })
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let label = |s: &str| Control::Column(100., vec![vec![Control::Label(s.into())]]);
        let any = if self.new { "Sin cambios" } else { "Indiferente" };
        let mut f = self.format.clone();
        let mut v = vec![vec![label("Letra"), Control::Combo { id: FONT, width: 190., kind: picker::Kind::Font }, Control::Combo { id: SIZE_FIELD, width: 70., kind: picker::Kind::Size }]];
        let m = marks(&mut f).map(|(n, x)| (n, x.map_or(0, |b| if b { 1 } else { 2 })));
        for (i, (n, selected)) in m.into_iter().enumerate() {
            v.push(vec![label(n), Control::Dropdown { id: MARKS + i as u8, width: 190., options: [any, "Sí", "No"].map(String::from).to_vec(), selected }]);
        }
        v.push(vec![label("Color"), Control::Color { id: COLOR, color: self.format.color }]);
        if !self.styles.is_empty() {
            let mut options = vec![any.to_string()];
            options.extend(self.styles.iter().map(|s| s.1.clone()));
            let selected = self.format.style.as_ref().and_then(|s| self.styles.iter().position(|x| x.0 == *s)).map_or(0, |i| i + 1);
            v.push(vec![label("Estilo"), Control::Dropdown { id: STYLE, width: 260., options, selected }]);
        }
        v.push(vec![Control::Button { id: FROM_CURSOR, text: "Como en el cursor".into() }, Control::Button { id: NOTHING, text: if self.new { "Sin cambios" } else { "Cualquier formato" }.into() }]);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(k, i) if (MARKS..MARKS + 4).contains(&k) => *marks(&mut self.format)[(k - MARKS) as usize].1 = [None, Some(true), Some(false)][i as usize % 3],
            Act::Choose(STYLE, i) => self.format.style = (i as usize).checked_sub(1).and_then(|i| self.styles.get(i)).map(|s| s.0.clone()),
            Act::Color(COLOR, c) => self.format.color = c,
            Act::Button(FROM_CURSOR) => {
                if let Some(x) = app.appearance() {
                    let style = app.style_at_cursor();
                    self.format = Format { bold: Some(x.bold), italic: Some(x.italic), underline: Some(x.underline), strike: Some(x.strike), font: Some(x.font), size: Some(x.size), color: x.color, style };
                    self.put(d);
                }
            }
            Act::Button(NOTHING) => {
                self.format = Format::default();
                self.put(d);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let mut f = self.format.clone();
        f.font = Some(d.text(FONT).trim().to_string()).filter(|s| !s.is_empty());
        let s = d.text(SIZE_FIELD).trim().replace(',', ".");
        f.size = if s.is_empty() { None } else { Some(s.parse().ok().filter(|x| (1. ..=1000.).contains(x)).ok_or("El tamaño no es un número")?) };
        if self.new {
            app.shared.new_format = f;
        } else {
            app.shared.format = f;
            app.find_again();
        }
        Ok(())
    }
}

impl App {
    fn style_at_cursor(&mut self) -> Option<String> {
        if let Some((_, _, (f, c))) = self.active() {
            let v = self.sheet_view()?;
            let h = v.sheet()?;
            return Some(v.workbook.styles.named_style(h.style(f, c)).map_or("Normal".into(), |s| s.name.clone()));
        }
        let Some(View::Word(v)) = self.view() else { return None };
        let p = v.current_selection()?.1.p;
        v.with_editor(|e| e.paragraph(p).map(|p| p.prop.style.clone())).flatten()
    }
    pub(super) fn ask_find_format(&mut self) {
        self.ask_format(false);
    }
    /// What replaced text looks like.
    pub(super) fn ask_new_format(&mut self) {
        if matches!(self.view(), Some(View::Word(_) | View::Sheet(_) | View::Slides(_))) {
            if self.replacement.is_none() {
                self.make(Action::ReplaceField);
            }
            self.ask_format(true);
        }
    }
    /// The button for it, next to those that replace.
    pub(in crate::ui) fn new_format_button(&mut self, o: &mut Vec<Command>, x: f32, y: f32, t: &Theme) {
        let w = self.raw_width("A¶", 13., false) + 16.;
        let c = [x, y, w, 28.];
        let (on, over) = (!self.shared.new_format.empty(), inside(c, self.mouse.0, self.mouse.1));
        if on || over {
            o.push(Command::Rect { x, y, w, h: 28., color: t.over });
        }
        if on {
            o.extend(render::frame(x, y, w, 28., 1., t.accent));
        }
        if over {
            self.help = Some(("Formato del texto reemplazado", self.mouse.0, self.mouse.1));
        }
        self.raw_label(o, "A¶", x + 8., y + 14., 13., t.text, false);
        access::named(c, "Formato del texto reemplazado");
        access::pressed(c, on);
        self.areas.push((c, Action::Shared(Cmd::NewFormat)));
    }
    fn ask_format(&mut self, new: bool) {
        if self.query.is_none() {
            self.make(Action::Find);
        }
        // The styles and where each text comes from are known once it is ready to be edited.
        if matches!(self.view(), Some(View::Word(_))) {
            if let Err(e) = self.load_word() {
                return self.notify(e);
            }
        }
        let styles = match self.view() {
            Some(View::Word(v)) => v.styles().into_iter().enumerate().filter_map(|(i, n)| Some((v.style(i)?, format!("¶ {n}")))).collect(),
            Some(View::Sheet(v)) => v.workbook.styles.style_names().into_iter().map(|n| (n.clone(), crate::ui::dialog::style_label(&n))).collect(),
            _ => vec![],
        };
        let f = Ask { format: if new { self.shared.new_format.clone() } else { self.shared.format.clone() }, styles, new };
        let fields = vec![(FONT, f.format.font.clone().unwrap_or_default()), (SIZE_FIELD, size_text(f.format.size))];
        self.open_dialog(Box::new(f), fields, FONT);
    }
    /// Slides: where the text looks like what is asked for, once laid out.
    pub(in crate::ui) fn slides_with_format(&mut self, found: Vec<Match>, p: &search::Pattern) -> Vec<Match> {
        if p.format().empty() {
            return found;
        }
        let fonts = &mut self.fonts;
        let Some(tab) = self.tabs.get_mut(self.current) else { return found };
        let View::Slides(v) = &mut tab.view else { return found };
        let Some(e) = v.editor.as_mut() else { return found };
        let known = &mut self.shared.slide_looks;
        if known.of != Some(tab.id) || known.format != *p.format() {
            *known = SlideLooks { of: Some(tab.id), format: p.format().clone(), ..Default::default() };
        }
        let mut r = vec![];
        for i in 0..e.num() {
            let here: Vec<&Match> = found.iter().filter(|m| m.slide == i).collect();
            if here.is_empty() && !p.no_text() || r.len() >= search::MAX_MATCHES {
                continue;
            }
            let version = e.version(i);
            if known.slides.get(&i).is_none_or(|x| x.0 != version) {
                let Ok((_, shapes)) = e.draw_every(i, fonts) else { continue };
                known.slides.insert(i, (version, shapes.iter().flat_map(|s| stretches(s, p.format())).collect()));
            }
            let ok = &known.slides[&i].1;
            if p.no_text() {
                r.extend(ok.iter().flat_map(|s| s.ranges.iter().map(move |(a, b)| Match { slide: i, shape: s.shape, body: s.body, from: BodyPos { p: s.para, i: *a as usize }, until: BodyPos { p: s.para, i: *b as usize }, fixed: false, equation: false, art: false })));
            } else {
                let fits = |m: &&&Match| !m.art && ok.iter().any(|s| s.body == m.body && s.para == m.from.p && search::covers(&s.ranges, m.from.i as u32, m.until.i as u32));
                r.extend(here.iter().filter(fits).map(|m| (*m).clone()));
            }
        }
        r
    }
}

/// Where each slide looks like a format, so that going from result to result does not lay
/// them out again.
#[derive(Default)]
pub(super) struct SlideLooks {
    of: Option<u64>,
    format: Format,
    slides: HashMap<usize, (u64, Vec<Stretches>)>,
}
/// In a paragraph of a shape or of a cell.
struct Stretches {
    shape: u32,
    body: u32,
    para: usize,
    ranges: Vec<(u32, u32)>,
}
fn stretches(s: &presentation::ShapeView, f: &Format) -> Vec<Stretches> {
    let bodies = s.text.iter().chain(s.cells.iter().map(|c| &c.text)).filter(|t| t.body != 0);
    bodies.flat_map(|t| looks_of(t, f).into_iter().map(|(para, ranges)| Stretches { shape: s.id, body: t.body, para, ranges })).collect()
}
/// Where a text that is laid out looks like a format: in each paragraph, its ranges.
pub(crate) fn looks_of(t: &presentation::TextView, f: &Format) -> Vec<(usize, Vec<(u32, u32)>)> {
    let mut r: Vec<(usize, Vec<(u32, u32)>)> = vec![];
    let mut before = (usize::MAX, 0);
    for c in &t.checkpoints {
        let g = &c.letter;
        // The space where a line breaks is not in any: it goes with what it separates.
        let end = std::mem::replace(&mut before, (c.para, c.end));
        if !f.fits(&Letters { font: &g.font, size: g.size, bold: g.bold, italic: g.italic, underline: g.underline, strike: g.strike, color: Some(g.color) }) {
            continue;
        }
        if r.last().is_none_or(|x| x.0 != c.para) {
            r.push((c.para, vec![]));
        }
        if let Some((_, x)) = r.last_mut() {
            let goes_on = end.0 == c.para && x.last().is_some_and(|x| x.1 as usize == end.1);
            join(x, if goes_on { end.1 } else { c.begin } as u32, c.end as u32);
        }
    }
    r.retain(|x| !x.1.is_empty());
    r
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    fn find(b: &mut Bench, s: &str, f: Format) -> usize {
        b.key(Key::Char('f'), true);
        let q = b.app.query.as_mut().unwrap();
        q.all();
        q.insert(s);
        b.app.shared.format = f;
        b.app.find_again();
        b.paint();
        b.app.match_count().0
    }
    fn bold() -> Format {
        Format { bold: Some(true), ..Default::default() }
    }
    #[test]
    fn in_a_text() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "uno ");
        b.app.make(Action::Bold);
        write(&mut b, "uno dos");
        b.app.make(Action::Bold);
        write(&mut b, " tres uno");
        assert_eq!((find(&mut b, "uno", Format::default()), find(&mut b, "uno", bold()), find(&mut b, "", bold()), find(&mut b, "tres", bold())), (3, 1, 1, 0));
        assert_eq!(find(&mut b, "uno", Format { style: Some("NoEsta".into()), ..Default::default() }), 0);
        // Replacing all of them only changes the ones that look like that.
        find(&mut b, "uno", bold());
        b.app.make(Action::ReplaceField);
        write(&mut b, "x");
        b.app.make(Action::Replace(true));
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let e = v.editor().unwrap();
        assert_eq!(e.logical(e.start().p), "uno x dos tres uno");
        // Only the look, one by one, with nothing written in either field.
        find(&mut b, "", bold());
        b.app.replacement.as_mut().unwrap().text.clear();
        b.app.shared_cmd(Cmd::NewFormat);
        b.paint();
        let Some(d) = b.app.dialog.as_mut() else { panic!() };
        d.set(SIZE_FIELD, "20");
        b.key(Key::Enter, false);
        assert_eq!(b.app.shared.new_format.size, Some(20.));
        b.paint();
        b.app.make(Action::Replace(false));
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let e = v.editor().unwrap();
        assert_eq!(e.logical(e.start().p), "uno x dos tres uno");
        assert_eq!(e.format_ranges(&Format { size: Some(20.), ..Default::default() })[&e.start().p], [(4, 9)]);
        // Closed, the next search is of any format.
        b.app.make(Action::CloseSearch);
        assert!(b.app.shared.format.empty() && b.app.shared.new_format.empty());
    }
    #[test]
    fn in_a_sheet() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.make(Action::Bold);
        for _ in 0..2 {
            write(&mut b, "Uno");
            b.key(Key::Enter, false);
        }
        let slanted = Format { italic: Some(true), ..Default::default() };
        assert_eq!((find(&mut b, "uno", bold()), find(&mut b, "", bold()), find(&mut b, "", slanted.clone())), (1, 1, 0));
        // The look of both, one at a time; then a text for those that have it, with nothing to look for.
        find(&mut b, "uno", Format::default());
        b.app.shared_cmd(Cmd::NewFormat);
        b.paint();
        b.key(Key::Esc, false);
        b.app.shared.new_format = slanted.clone();
        b.app.make(Action::Replace(false));
        assert_eq!(b.app.match_count(), (2, 1));
        b.app.make(Action::Replace(false));
        assert_eq!((find(&mut b, "", slanted.clone()), find(&mut b, "uno", slanted.clone())), (2, 2));
        find(&mut b, "", bold());
        b.app.replacement.as_mut().unwrap().insert("Dos");
        b.app.make(Action::Replace(true));
        assert_eq!((find(&mut b, "dos", slanted), find(&mut b, "uno", Format::default())), (1, 1));
    }
    /// Every control of the dialog says what it says, and it is there when it is opened again.
    #[test]
    fn all_of_the_dialog() {
        for new in [false, true] {
            let mut b = Bench::new();
            b.app.make(Action::NewDocument);
            b.paint();
            let open = |b: &mut Bench| if new { b.app.ask_new_format() } else { b.app.ask_find_format() };
            let now = |b: &Bench| if new { b.app.shared.new_format.clone() } else { b.app.shared.format.clone() };
            open(&mut b);
            b.paint();
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none() && now(&b).empty());
            open(&mut b);
            for (k, i) in [(MARKS, 1), (MARKS + 1, 2), (MARKS + 2, 1), (MARKS + 3, 2), (STYLE, 1)] {
                b.app.dialog_action(Act::Choose(k, i));
            }
            b.app.dialog_action(Act::Color(COLOR, Some(0x123456)));
            b.app.dialog.as_mut().unwrap().set(FONT, "Carlito");
            for bad in ["x", "0", "1001", "inf", "NaN"] {
                b.app.dialog.as_mut().unwrap().set(SIZE_FIELD, bad);
                b.app.dialog_action(Act::Accept);
                assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()), "{bad}");
            }
            b.app.dialog.as_mut().unwrap().set(SIZE_FIELD, "10,5");
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none());
            let f = now(&b);
            assert_eq!((f.bold, f.italic, f.underline, f.strike), (Some(true), Some(false), Some(true), Some(false)));
            assert!(f.style.is_some());
            assert_eq!((f.color, f.font.as_deref(), f.size), (Some(0x123456), Some("Carlito"), Some(10.5)));
            for end in [Act::Accept, Act::Cancel] {
                open(&mut b);
                b.paint();
                if end == Act::Cancel {
                    b.app.dialog_action(Act::Button(NOTHING));
                }
                b.app.dialog_action(end);
                assert!(now(&b) == f, "{:?}", now(&b));
            }
            open(&mut b);
            b.app.dialog_action(Act::Button(NOTHING));
            b.app.dialog_action(Act::Accept);
            assert!(now(&b).empty());
            open(&mut b);
            b.app.dialog_action(Act::Button(FROM_CURSOR));
            b.app.dialog_action(Act::Accept);
            let f = now(&b);
            assert!(f.bold == Some(false) && f.font.is_some() && f.size.is_some() && f.style.is_some(), "{f:?}");
        }
    }
    #[test]
    fn in_slides_and_the_dialog() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let n = find(&mut b, "", Format { strike: Some(true), ..Default::default() });
        assert_eq!(n, 0);
        b.app.ask_find_format();
        b.paint();
        assert!(b.app.dialog.is_some());
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        // What is replaced takes a look, and undoing brings back both.
        let Some(View::Slides(v)) = b.app.view() else { panic!() };
        let e = v.editor.as_ref().unwrap();
        assert_eq!(e.num(), 1);
        let strike = Format { strike: Some(true), ..Default::default() };
        b.app.with_slides(|v, f| {
            let e = v.editor.as_mut().unwrap();
            let s = e.draw(0, f)?.1.remove(0);
            e.write(0, s.id, s.text.unwrap().body, BodyPos::default(), BodyPos::default(), "uno dos uno", &[])
        });
        assert_eq!(find(&mut b, "uno", Format::default()), 2);
        b.app.ask_new_format();
        b.paint();
        b.key(Key::Esc, false);
        b.app.shared.new_format = strike.clone();
        b.app.make(Action::Replace(false));
        assert_eq!(b.app.match_count(), (2, 1));
        assert_eq!(find(&mut b, "", strike.clone()), 1);
        b.app.make(Action::Undo);
        assert_eq!(find(&mut b, "", strike), 0);
    }
}
