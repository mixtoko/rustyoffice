//! More everyday tools of RustyWriter: text that looks like this one, what a style of the panel
//! offers, a table as wide as the text, objects lined up, the colour behind a paragraph and notes of
//! the other kind.
use super::*;
use crate::ui::impress::stroke::{align, distribute};
use document::edit::{ParaChange, ParaFormat, Tidy};
use search::Format;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum More {
    /// Selects all the text that looks like the one of the cursor.
    Alike,
    /// Selects what has a style of the panel.
    Styled(u16),
    FitWindow,
    AlignMenu,
    Align(u8),
    Spread(bool),
    /// The colour behind the paragraph: to choose it, and the one chosen.
    ShadeMenu,
    Shade(Option<u32>),
    /// All the footnotes become endnotes with `true`, or the other way round.
    AllNotes(bool),
    /// Only the one of the cursor.
    ThisNote,
    /// The lines of a text that came from a PDF or a web page.
    Lines(Tidy),
}
const fn more(m: More) -> Action {
    Action::WriterLayout(Am::More(m))
}
const SIDES: [&str; 6] = ["Izquierda", "Centro", "Derecha", "Arriba", "Medio", "Abajo"];

impl App {
    /// What the right button offers on a style of the panel.
    pub(in crate::ui) fn panel_style_options(&self, i: u16) -> Vec<bar::Choice> {
        let Some(e) = self.writer_layout.styles.as_ref().and_then(|p| p.style(i)) else { return vec![] };
        let mut v = vec![op("Aplicar", "", Action::WriterLayout(Am::Apply(i))), op("Modificar el estilo…", "", Action::WriterLayout(Am::Modify(i)))];
        if !e.character {
            v.push(op(trf!("Seleccionar todo ({})", e.uses), "", more(More::Styled(i))).only_if(e.uses > 0));
        }
        if e.own {
            v.extend([rule(), op("Eliminar", "", Action::WriterLayout(Am::Backspace(i)))]);
        }
        v
    }
    pub(super) fn fit_window_option() -> bar::Choice {
        op("Ajustar la tabla a la página", "", more(More::FitWindow))
    }
    /// For several objects chosen together.
    pub(super) fn align_option() -> bar::Choice {
        op(format!("{} ▸", crate::lang::tr("Alinear y distribuir")), "", more(More::AlignMenu))
    }
    /// For the note of the cursor, if there is one.
    pub(in crate::ui) fn this_note_option(e: &document::edit::Editor, at: document::edit::TextPos) -> Option<bar::Choice> {
        let (_, end) = e.note_here(at)?;
        Some(op(if end { "Convertir en nota al pie" } else { "Convertir en nota al final" }, "", more(More::ThisNote)))
    }
    pub(super) fn more_cmd(&mut self, m: More) {
        match m {
            More::Alike => {
                if let Err(e) = self.prepare_word() {
                    return self.notify(e);
                }
                let f = self.vw_layout().and_then(|v| {
                    let s = v.current_selection()?;
                    v.with_editor(|e| e.format_like(s)).flatten()
                });
                match f {
                    Some(f) => self.select_text_with(vec![f]),
                    None => self.notify(crate::lang::tr("Pon el cursor en el texto del documento")),
                }
            }
            More::Styled(i) => {
                let Some(e) = self.writer_layout.styles.as_ref().and_then(|p| p.style(i)).cloned() else { return };
                let with = |s: String| Format { style: Some(s), ..Default::default() };
                let mut v = vec![with(e.id)];
                if e.default {
                    // Those without a style are of this one.
                    v.push(with(String::new()));
                }
                self.select_text_with(v);
            }
            More::FitWindow => self.edit_word(|e, s| {
                let mut p = e.table_props(s.1.p).ok_or_else(|| crate::lang::tr("Pon el cursor en una celda de una tabla").to_string())?;
                (p.width, p.share, p.indent) = (None, Some(1.), p.indent.min(0.));
                e.set_table_props(s, &p)
            }),
            More::AlignMenu => {
                let n = self.all_chosen().iter().filter(|o| o.floating).count();
                if n < 2 {
                    return self.notify("Elige varios objetos, con Mayús y un clic en cada uno");
                }
                let mut v: Vec<bar::Choice> = SIDES.iter().enumerate().map(|(k, s)| op(crate::lang::trc("vertical", s), "", more(More::Align(k as u8)))).collect();
                v.push(rule());
                v.extend([("Distribuir en horizontal", true), ("Distribuir en vertical", false)].map(|(s, h)| op(s, "", more(More::Spread(h))).only_if(n > 2)));
                self.open_menu(self.mouse.0, self.mouse.1, v);
            }
            More::Align(k) => self.place_chosen(|b| align(b, k, (0., 0.), false)),
            More::Spread(h) => self.place_chosen(|b| distribute(b, h, None)),
            More::ShadeMenu => {
                let now = self.vw_layout().and_then(|v| {
                    let p = v.current_selection()?.1.p;
                    v.with_editor(|e| e.paragraph(p).and_then(|p| p.prop.background)).flatten()
                });
                let at = [self.mouse.0, self.mouse.1, 0., 0.];
                self.open_picker(picker::Kind::Color(true), picker::Target::Paragraph, at, &now.map(picker::color_text).unwrap_or_default());
            }
            More::Shade(c) => {
                let change = ParaFormat::Change(Box::new(ParaChange { background: Some(c), gradient: Some(None), ..Default::default() }));
                self.in_word(|v, f| v.edit(f, |e, s| e.paragraphs_with(s, &change)));
            }
            More::AllNotes(end) => self.turn_notes(end, false),
            More::ThisNote => self.turn_notes(false, true),
            More::Lines(t) => self.tidy_lines(t),
        }
    }
    fn tidy_lines(&mut self, what: Tidy) {
        let mut done = None;
        self.edit_word(|e, s| {
            let (n, s) = e.tidy_lines(s, what)?;
            done = Some(n);
            Ok(s)
        });
        self.notify(match (done, what) {
            (None, _) => return,
            (Some(0), Tidy::Blank) => crate::lang::tr("No hay líneas en blanco que quitar").to_string(),
            (Some(0), _) => crate::lang::tr("No hay líneas que unir").to_string(),
            (Some(n), Tidy::Blank) => trf!("Líneas en blanco quitadas: {}", n),
            (Some(n), _) => trf!("Líneas unidas: {}", n),
        });
    }
    fn turn_notes(&mut self, end: bool, here: bool) {
        let (mut n, mut left) = (0, 0);
        self.edit_word(|e, s| {
            let one = if here { Some(e.note_here(s.1).ok_or_else(|| crate::lang::tr("Pon el cursor en una nota").to_string())?) } else { None };
            let c = e.convert_notes(s, one.map_or(end, |x| !x.1), one.map(|x| x.0))?;
            (n, left) = (c.done, c.left);
            Ok(c.sel)
        });
        if left > 0 {
            self.notify(trf!("Notas convertidas: {}. Se quedan como estaban, por algo que no se puede llevar: {}", n, left));
        } else if n > 1 {
            self.notify(trf!("{} notas convertidas", n));
        }
    }
    /// Selects at once all the text with one of these formats.
    fn select_text_with(&mut self, v: Vec<Format>) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let n = self.vw_layout().map_or(0, |w| w.select_with(&v));
        self.notify(match n {
            0 => crate::lang::tr("No hay texto así").to_string(),
            1 => crate::lang::tr("1 resultado").to_string(),
            n => trf!("{} resultados", n),
        });
    }
    /// Moves the objects chosen together to where that says, given their boxes on the page.
    fn place_chosen(&mut self, to: impl FnOnce(&[(u32, [f32; 4])]) -> Vec<(u32, [f32; 4])>) {
        let all: Vec<ObjectView> = self.all_chosen();
        if all.len() < 2 || all.iter().any(|o| !o.floating) {
            return;
        }
        let new = to(&all.iter().map(|o| (o.id, o.bbox)).collect::<Vec<_>>());
        let Some(v) = self.vw_layout() else { return };
        let mut moves = vec![];
        for (id, c) in new {
            let Some(o) = all.iter().find(|o| o.id == id) else { continue };
            let by = [c[0] - o.bbox[0], c[1] - o.bbox[1]].map(|d| if d.abs() < 0.01 { 0. } else { d });
            if by != [0.; 2] {
                moves.push(((id, v.hung_box(o)), by));
            }
        }
        if !moves.is_empty() {
            self.edit_word(|e, s| {
                e.as_one(|e| {
                    let mut s = s;
                    for (o, by) in moves {
                        s = e.nudge_objects(s, &[o], by)?;
                    }
                    Ok(s)
                })
            });
        }
        self.leave_chosen(all);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tools_tests::{bench, texts, vw};
    use super::*;
    use crate::ui::tests::Bench;

    fn run(b: &mut Bench, m: More) {
        b.app.make(more(m));
        b.paint();
    }
    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            let k = if c == '\n' { Key::Enter } else { Key::Char(c) };
            b.app.key(k, Mods::default(), (c != '\n').then(|| c.to_string()).as_deref());
        }
        b.paint();
    }

    #[test]
    fn all_the_text_like_this() {
        let mut b = bench("");
        write(&mut b, "uno ");
        b.app.make(Action::Bold);
        write(&mut b, "dos");
        b.app.make(Action::Bold);
        write(&mut b, " tres ");
        b.app.make(Action::Bold);
        write(&mut b, "cuatro");
        run(&mut b, More::Alike);
        assert_eq!(vw(&mut b).copy(), "dos\ncuatro");
        // What is done next is for all of it.
        b.app.make(Action::Italic);
        let mut s = String::new();
        document::paragraphs(&vw(&mut b).document().unwrap().sections[0].blocks, &mut |p| {
            for c in p.chunks.iter().filter(|c| c.prop.italic) {
                if let document::RunContent::Text(t) = &c.content {
                    s += t;
                }
            }
        });
        assert_eq!(s, "doscuatro");
    }
    #[test]
    fn a_style_from_the_panel() {
        let mut b = bench("");
        write(&mut b, "uno\ndos\ntres");
        b.app.writer_layout_cmd(Am::Styles);
        b.paint();
        let at = |b: &Bench, title: bool| {
            let p = b.app.writer_layout.styles.as_ref().unwrap();
            (0..).map_while(|i| p.style(i).map(|e| (i, e))).find(|(_, e)| if title { e.id.to_lowercase().replace(' ', "").contains("heading1") } else { e.default && !e.character }).unwrap().0
        };
        let i = at(&b, true);
        b.app.writer_layout_cmd(Am::Apply(i));
        b.paint();
        let i = at(&b, false);
        // With the right button over it.
        let c = b.app.areas.iter().rev().find(|a| a.1 == Action::WriterLayout(Am::Apply(i))).unwrap().0;
        b.app.right_click(c[0] + 40., c[1] + c[3] / 2.);
        let names: Vec<String> = match &b.app.menu.as_ref().expect("a menu").what {
            bar::List::Options(v) => v.iter().map(|o| o.text.to_string()).collect(),
            _ => panic!(),
        };
        assert!(names.iter().any(|n| n.contains("(2)")), "{names:?}");
        b.app.menu = None;
        run(&mut b, More::Styled(i));
        assert_eq!(vw(&mut b).copy(), "uno\ndos");
        let i = at(&b, true);
        run(&mut b, More::Styled(i));
        assert_eq!(vw(&mut b).copy(), "tres");
    }
    #[test]
    fn a_table_as_wide_as_the_text() {
        let mut b = bench("");
        b.app.make(Action::Table(2, 2));
        b.paint();
        let width = |b: &mut Bench| {
            let v = vw(b);
            let p = v.cursor_pos().unwrap().p;
            v.table_measures(p).unwrap().0.iter().sum::<f32>()
        };
        let all = width(&mut b);
        b.app.edit_word(|e, s| {
            let mut p = e.table_props(s.1.p).unwrap();
            (p.width, p.share, p.indent) = (Some(120.), None, 30.);
            e.set_table_props(s, &p)
        });
        b.paint();
        assert!((width(&mut b) - 120.).abs() < 2.);
        run(&mut b, More::FitWindow);
        assert!((width(&mut b) - all).abs() < 12., "{} {all}", width(&mut b));
    }
    #[test]
    fn the_colour_behind_the_paragraph() {
        let mut b = bench("uno");
        run(&mut b, More::ShadeMenu);
        assert!(b.app.picker.open.is_some());
        b.app.picker.open = None;
        run(&mut b, More::Shade(Some(0xFFE699)));
        let now = |b: &mut Bench| {
            let v = vw(b);
            let p = v.cursor_pos().unwrap().p;
            v.with_editor(|e| e.paragraph(p).unwrap().prop.background).unwrap()
        };
        assert_eq!(now(&mut b), Some(0xFFE699));
        run(&mut b, More::Shade(None));
        assert_eq!(now(&mut b), None);
    }
    #[test]
    fn shapes_in_line() {
        let mut b = bench("Texto");
        for (k, (dx, dy)) in [(0., 0.), (150., 60.), (40., 200.)].into_iter().enumerate() {
            b.app.writer_layout.object = None;
            b.app.writer_layout_cmd(Am::Draw(1));
            b.app.key(Key::Enter, Mods::default(), None);
            b.paint();
            assert_eq!(vw(&mut b).pages[0].objects.len(), k + 1);
            let o = b.app.all_chosen()[0];
            let hung = vw(&mut b).hung_box(&o);
            if dx > 0. {
                b.app.edit_word(|e, s| e.nudge_objects(s, &[(o.id, hung)], [dx, dy]));
                b.paint();
            }
        }
        let ids: Vec<u32> = {
            let v = vw(&mut b);
            let n = v.pages[0].objects.len();
            let v = &*v;
            (0..n).filter_map(|k| { let s = v.pages[0].objects[k].source; v.with_editor(|e| e.object_at(document::edit::TextPos { p: s.p, i: s.begin })).flatten() }).collect()
        };
        assert_eq!(ids.len(), 3);
        b.app.choose_objects(&ids);
        assert_eq!(b.app.all_chosen().len(), 3);
        let boxes = |b: &mut Bench| b.app.all_chosen().iter().map(|o| o.bbox).collect::<Vec<_>>();
        let before = boxes(&mut b);
        run(&mut b, More::Align(0));
        let now = boxes(&mut b);
        assert!(now.iter().all(|c| (c[0] - now[0][0]).abs() < 0.5), "{now:?}");
        // Only across: down the page they stay where they were.
        assert!(now.iter().zip(&before).all(|(a, b)| (a[1] - b[1]).abs() < 0.5));
        run(&mut b, More::Spread(false));
        let mut y: Vec<f32> = boxes(&mut b).iter().map(|c| c[1]).collect();
        y.sort_by(f32::total_cmp);
        assert!((y[1] - y[0] - (y[2] - y[1])).abs() < 0.5, "{y:?}");
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        b.paint();
        assert!(boxes(&mut b).iter().zip(&before).all(|(a, b)| (a[0] - b[0]).abs() < 0.5));
    }
    #[test]
    fn lines_of_a_text_that_was_pasted() {
        let mut b = bench("");
        write(&mut b, "Un texto que viene de un documento PDF y que tiene\nsus líneas cortadas.\n\nOtro.");
        run(&mut b, More::Lines(Tidy::Cut));
        assert_eq!(texts(&mut b), ["Un texto que viene de un documento PDF y que tiene sus líneas cortadas.", "", "Otro."]);
        run(&mut b, More::Lines(Tidy::Blank));
        assert_eq!(texts(&mut b).len(), 2);
        // Without a selection it does not guess which ones.
        run(&mut b, More::Lines(Tidy::One));
        assert_eq!(texts(&mut b).len(), 2);
        b.app.make(Action::All);
        run(&mut b, More::Lines(Tidy::One));
        assert_eq!(texts(&mut b).len(), 1);
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        assert_eq!(texts(&mut b).len(), 4);
    }
    #[test]
    fn notes_of_the_other_kind() {
        let mut b = bench("uno");
        b.app.make(Action::Writer(crate::ui::writer::Extra::Note(false)));
        write(&mut b, "dentro");
        let kinds = |b: &mut Bench| vw(b).document().unwrap().notes.iter().map(|n| n.final_).collect::<Vec<_>>();
        assert_eq!(kinds(&mut b), [false]);
        // From inside it, with the menu of the right button.
        let entry = |b: &mut Bench| b.app.writer_context().iter().find(|o| o.order == Some(more(More::ThisNote))).map(|o| o.text.to_string());
        assert_eq!(entry(&mut b).as_deref(), Some("Convertir en nota al final"));
        run(&mut b, More::ThisNote);
        assert_eq!(kinds(&mut b), [true]);
        run(&mut b, More::AllNotes(false));
        assert_eq!(kinds(&mut b), [false]);
        assert!(texts(&mut b)[0].starts_with("uno"));
    }
}
