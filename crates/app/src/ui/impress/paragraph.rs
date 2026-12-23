//! Paragraphs of the texts of shapes: line spacing, space before and after, indents, bullets and
//! numbers to choose, superscript and subscript.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::super::measures;
use super::objects::{cm, obj, trim, OpO};
use super::*;
use presentation::edit::{NUMBERS, SIGNS};
use presentation::{ParaInfo, Spacing};

const LINE: u8 = 10;
const LINE_VALUE: u8 = 11;
const BEFORE: u8 = 12;
const AFTER: u8 = 13;
const LEFT: u8 = 14;
const FIRST: u8 = 15;
const FIRST_VALUE: u8 = 16;
const LIST: u8 = 17;
const START: u8 = 18;
/// Line spacings with a name; then a multiple and an exact height.
const LINES: [(&str, f32); 4] = [("Sencillo", 1.), ("1,15 líneas", 1.15), ("1,5 líneas", 1.5), ("Doble", 2.)];

struct Paragraph {
    line: usize,
    /// First line: none, further in or out of the rest.
    first: usize,
    list: usize,
    was: Vec<(u8, String)>,
    before: (usize, usize, usize),
}

impl SlidesView {
    /// The first paragraph the paragraph orders apply to.
    pub(super) fn current_paragraph(&self) -> Option<ParaInfo> {
        if let Some(t) = &self.text {
            let p = t.cur.p.min(t.anchor.p);
            return self.current_text_view()?.paragraphs.get(p).cloned();
        }
        let f = self.shape(*self.sel.first()?)?;
        f.text.as_ref().or(f.cells.first().map(|c| &c.text))?.paragraphs.first().cloned()
    }
}
/// Place in the list of lists: none, the bullets and the numbers.
fn list_of(p: &ParaInfo) -> usize {
    match p.bullet {
        1 => 1 + SIGNS.iter().position(|s| p.sign.starts_with(*s)).unwrap_or(0),
        2 => 1 + SIGNS.len() + NUMBERS.iter().position(|n| n.1 == p.sign).unwrap_or(0),
        _ => 0,
    }
}

impl App {
    pub(super) fn open_paragraph(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(fonts);
        let Some(p) = v.current_paragraph() else { return self.notify("Elige antes un texto o una forma con texto") };
        let points = |s: Spacing, size: f32| match s {
            Spacing::Points(v) => v,
            Spacing::Lines(v) => v * size * 1.2,
        };
        let (line, value) = match p.line {
            Spacing::Lines(v) => (LINES.iter().position(|l| (l.1 - v).abs() < 0.005).unwrap_or(LINES.len()), trim(v)),
            Spacing::Points(v) => (LINES.len() + 1, trim(v)),
        };
        let first = if p.indent.abs() < 0.05 { 0 } else if p.indent > 0. { 1 } else { 2 };
        let list = list_of(&p);
        let was = vec![(LINE_VALUE, value), (BEFORE, trim(points(p.before, p.letter.size))), (AFTER, trim(points(p.after, p.letter.size))), (LEFT, cm(p.left)), (FIRST_VALUE, cm(p.indent.abs())), (START, p.start.to_string())];
        self.open_dialog(Box::new(Paragraph { line, first, list, was: was.clone(), before: (line, first, list) }), was, LINE);
    }
    pub(super) fn list_menu(&mut self) {
        let current = self.slides().and_then(|v| v.current_paragraph()).map_or(0, |p| list_of(&p));
        let mark = |k: usize, s: String| format!("{}{s}", if k == current { "✓ " } else { "     " });
        let mut v = vec![op(mark(0, crate::lang::tr("Sin viñetas").to_string()), "", obj(OpO::NoList)), rule()];
        v.extend(SIGNS.iter().enumerate().map(|(k, s)| op(mark(1 + k, s.to_string()), "", obj(OpO::Sign(k as u8)))));
        v.push(rule());
        v.extend(NUMBERS.iter().enumerate().map(|(k, n)| op(mark(1 + SIGNS.len() + k, n.0.to_string()), "", obj(OpO::Number(k as u8)))));
        v.extend([rule(), op("Párrafo…", "", obj(OpO::Paragraph))]);
        self.menu_op(Op::Extra(OpX::Obj(OpO::ListMenu)), v);
    }
    pub(super) fn set_sign(&mut self, k: u8) {
        self.paragraph_format(|_| ParaFormat::Sign(SIGNS[k as usize % SIGNS.len()]));
    }
    pub(super) fn set_number(&mut self, k: u8) {
        self.paragraph_format(|_| ParaFormat::Number(NUMBERS[k as usize % NUMBERS.len()].1, 1));
    }
}

fn tag(s: &str) -> Control {
    Control::Column(150., vec![vec![Control::Label(units::label(s))]])
}
impl Content for Paragraph {
    fn title(&self) -> String {
        "Párrafo".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let mut lines: Vec<String> = LINES.iter().map(|l| tr(l.0)).collect();
        lines.extend([tr("Múltiple"), tr("Exacto (pt)")]);
        let mut a = vec![tag("Interlineado"), Control::Dropdown { id: LINE, width: 200., options: lines, selected: self.line }];
        if self.line >= LINES.len() {
            a.push(Control::TextField { id: LINE_VALUE, width: 70. });
        }
        let mut c = vec![tag("Primera línea"), Control::Dropdown { id: FIRST, width: 200., options: vec![tr("Como las demás"), tr(&units::label("Hacia dentro (cm)")), tr(&units::label("Hacia fuera (cm)"))], selected: self.first }];
        if self.first > 0 {
            c.push(Control::TextField { id: FIRST_VALUE, width: 70. });
        }
        let mut lists = vec![tr("Sin viñetas")];
        lists.extend(SIGNS.iter().map(|s| s.to_string()));
        lists.extend(NUMBERS.iter().map(|n| n.0.to_string()));
        let mut l = vec![tag("Viñeta o número"), Control::Dropdown { id: LIST, width: 200., options: lists, selected: self.list }];
        if self.list > SIGNS.len() {
            l.extend([Control::Label("Empieza en".into()), Control::TextField { id: START, width: 60. }]);
        }
        vec![a, vec![tag("Espacio antes (pt)"), Control::TextField { id: BEFORE, width: 70. }, tag("Espacio después (pt)"), Control::TextField { id: AFTER, width: 70. }], vec![tag("Sangría izquierda (cm)"), Control::TextField { id: LEFT, width: 70. }], c, l]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LINE, k) => {
                let k = k as usize;
                if k == LINES.len() + 1 && self.line <= LINES.len() {
                    d.set(LINE_VALUE, "18");
                } else if k < LINES.len() || self.line > LINES.len() {
                    d.set(LINE_VALUE, &trim(LINES.get(k).map_or(1.2, |l| l.1)));
                }
                self.line = k;
            }
            Act::Choose(FIRST, k) => {
                if self.first == 0 && k > 0 {
                    d.set(FIRST_VALUE, &cm(0.63 * measures::CM));
                }
                self.first = k as usize;
            }
            Act::Choose(LIST, k) => self.list = k as usize,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let changed = |id: u8| !self.was.iter().any(|w| w.0 == id && w.1 == d.text(id).trim());
        let value = |id: u8, max: f64| number(d.text(id)).filter(|v| (0.0..=max).contains(v)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), 0, trim(max as f32)));
        let length = |id: u8| measures::between(d.text(id), 0. ..=100. * measures::CM);
        let mut v = vec![];
        // The list first: it sets indents of its own, which the ones written here change.
        if self.list != self.before.2 || self.list > SIGNS.len() && changed(START) {
            v.push(match self.list {
                0 => ParaFormat::Bullet(0),
                k if k <= SIGNS.len() => ParaFormat::Sign(SIGNS[k - 1]),
                k => ParaFormat::Number(NUMBERS[(k - 1 - SIGNS.len()) % NUMBERS.len()].1, value(START, 32_767.)?.round().max(1.) as u32),
            });
        }
        let line = if self.line != self.before.0 || self.line >= LINES.len() && changed(LINE_VALUE) {
            Some(match self.line {
                k if k < LINES.len() => Spacing::Lines(LINES[k].1),
                k if k == LINES.len() => Spacing::Lines(value(LINE_VALUE, 20.)?.max(0.1) as f32),
                _ => Spacing::Points(value(LINE_VALUE, 1500.)?.max(1.) as f32),
            })
        } else {
            None
        };
        let space = |id: u8| -> Result<Option<Spacing>, String> { if changed(id) { Ok(Some(Spacing::Points(value(id, 1500.)? as f32))) } else { Ok(None) } };
        let (before, after) = (space(BEFORE)?, space(AFTER)?);
        if line.is_some() || before.is_some() || after.is_some() {
            v.push(ParaFormat::Spacing { line, before, after });
        }
        let left = if changed(LEFT) { Some(length(LEFT)?) } else { None };
        let first = if self.first != self.before.1 || self.first > 0 && changed(FIRST_VALUE) {
            let x = length(FIRST_VALUE)?;
            Some([0., x, -x][self.first % 3])
        } else {
            None
        };
        if left.is_some() || first.is_some() {
            v.push(ParaFormat::Indent { left, first });
        }
        if !v.is_empty() {
            app.paragraph_formats(|_| v.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn bench() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.make(Action::Impress(Op::TextBox));
        b.app.paste_slides("uno\ndos", false);
        b.paint();
        b
    }
    fn para(b: &mut Bench, k: usize) -> ParaInfo {
        b.paint();
        b.app.slides().unwrap().current_text_view().unwrap().paragraphs[k].clone()
    }

    #[test]
    fn copied_letters_are_pasted_as_they_were() {
        let bold = |b: &mut Bench| {
            let v = b.app.slides().unwrap();
            let bytes = v.editor.as_mut().unwrap().bytes().unwrap();
            let mut q = ooxml::Package::from_bytes(bytes).unwrap();
            String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap().matches("b=\"1\"").count()
        };
        let mut b = bench();
        b.app.make(Action::All);
        b.app.make(Action::Bold);
        let was = bold(&mut b);
        assert!(was > 0);
        b.app.make(Action::All);
        let Some(crate::ui::WindowCommand::Copy(s)) = b.app.make(Action::Cut) else { panic!("nothing cut") };
        assert_eq!(s, "uno\ndos");
        b.app.paste_slides(&s, false);
        assert_eq!(bold(&mut b), was);
        // Something else from the clipboard, or pasting without format, is only text.
        b.app.make(Action::Impress(Op::TextBox));
        b.app.paste_slides(&s, true);
        b.app.paste_slides("tres", false);
        assert_eq!(bold(&mut b), was);
        b.app.paste_slides(&s, false);
        assert!(bold(&mut b) > was);
    }
    #[test]
    fn spacing_indent_and_list() {
        let mut b = bench();
        b.app.make(Action::All);
        b.app.make(obj(OpO::Paragraph));
        b.paint();
        b.app.dialog_action(Act::Choose(LINE, 2));
        b.app.dialog_action(Act::Choose(LIST, 1 + SIGNS.len() as u16 + 5));
        let d = b.app.dialog.as_mut().unwrap();
        d.set(BEFORE, "6");
        d.set(START, "4");
        d.set(LEFT, "2");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        for k in 0..2 {
            let p = para(&mut b, k);
            assert!(p.line == Spacing::Lines(1.5) && p.before == Spacing::Points(6.) && p.bullet == 2 && p.sign == "romanLcPeriod" && p.start == 4 && (p.left - 56.7).abs() < 0.1, "{p:?}");
        }
        b.app.make(Action::Undo);
        b.app.slides().unwrap().sel = b.app.slides().unwrap().shapes().last().map(|f| f.id).into_iter().collect();
        b.paint();
        let p = b.app.slides().unwrap().current_paragraph().unwrap();
        assert!(p.bullet == 0 && p.before != Spacing::Points(6.));
    }
    #[test]
    fn the_buttons_of_the_direction_only_with_text_to_the_left() {
        let mut b = bench();
        let rtl = |b: &mut Bench| {
            b.paint();
            b.app.slides().unwrap().appearance().rtl
        };
        assert_eq!(rtl(&mut b), None);
        b.app.make(Action::WriterLayout(crate::ui::writer_layout::Am::Direction(true)));
        assert_eq!(rtl(&mut b), Some(true));
        b.app.make(Action::WriterLayout(crate::ui::writer_layout::Am::Direction(false)));
        assert_eq!(rtl(&mut b), None);
        b.app.make(Action::All);
        b.write("\u{5e9}\u{5dc}\u{5d5}\u{5dd}");
        assert_eq!(rtl(&mut b), Some(false));
    }
    #[test]
    fn the_cursor_in_text_from_right_to_left() {
        let mut b = bench();
        b.app.make(Action::All);
        // Two words of four letters.
        b.write("\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}");
        let place = |b: &mut Bench, i: usize| {
            b.paint();
            let tv = b.app.slides().unwrap().current_text_view().unwrap();
            super::super::paint::cursor_pos(tv, BodyPos { p: 0, i }).unwrap().0
        };
        for rtl in [false, true] {
            b.app.make(Action::WriterLayout(crate::ui::writer_layout::Am::Direction(rtl)));
            // Each letter further to the left than the one before.
            let xs: Vec<f32> = [0, 2, 4, 6, 8, 9, 11, 13, 15, 17].map(|i| place(&mut b, i)).to_vec();
            assert!(xs.windows(2).all(|x| x[0] > x[1] + 0.5), "{rtl} {xs:?}");
            // A click at each place, and past both ends, goes to it.
            let v = b.app.slides().unwrap();
            let (id, h) = (v.text.as_ref().unwrap().shape, v.current_text_view().unwrap().checkpoints[0].clone());
            let y = h.y + h.h / 2.;
            for (i, x) in [0, 2, 4, 6, 8, 9, 11, 13, 15, 17].into_iter().zip(&xs).skip(1).take(8) {
                assert_eq!(v.pos_at(id, *x, y).i, i, "{rtl} {xs:?}");
            }
            let ends = [v.pos_at(id, xs[9] - 30., y).i, v.pos_at(id, xs[0] + 30., y).i];
            assert_eq!(ends, if rtl { [17, 0] } else { [0, 17] });
        }
        // What is chosen is marked from its left.
        b.app.make(Action::All);
        let mut o = vec![];
        let v = b.app.slides().unwrap();
        let f = v.shape(v.text.as_ref().unwrap().shape).unwrap().clone();
        v.text_marks(&mut o, &f);
        let marks: Vec<f32> = o.iter().filter_map(|c| if let render::Command::Overlay { w, .. } = c { Some(*w) } else { None }).collect();
        assert!(!marks.is_empty() && marks.iter().all(|w| *w > 0.), "{marks:?}");
    }
    #[test]
    fn superscript_with_the_keyboard() {
        let mut b = bench();
        b.app.make(Action::All);
        let m = Mods { ctrl: true, shift: true, alt: false };
        b.app.key(Key::Char('p'), m, None);
        b.paint();
        assert_eq!(b.app.slides().unwrap().current_letter().unwrap().rise, 30);
        b.app.key(Key::Char('b'), m, None);
        b.paint();
        assert_eq!(b.app.slides().unwrap().current_letter().unwrap().rise, -25);
        b.app.key(Key::Char('b'), m, None);
        b.paint();
        assert_eq!(b.app.slides().unwrap().current_letter().unwrap().rise, 0);
    }
}
