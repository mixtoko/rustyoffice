//! The orders about letters and paragraphs with shapes of a sheet chosen: they go to all their text.
use super::impress::letter_format::for_slides;
use super::letters::{Change, Letters};
use super::sheet::other_size;
use super::*;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::shapes::{Place, Shape};
use document::Underline;
use ooxml::text_edit::TextFormat;
use ooxml::theme::Theme as OfficeTheme;

/// How the first letters of a shape are.
fn letters_of(s: &Shape, theme: &OfficeTheme) -> Letters {
    let first = s.written.as_ref().and_then(|w| w.body.find("rPr").or(w.body.find("endParaRPr")));
    let attr = |k: &str| first.and_then(|r| r.attr(k));
    let font = first.and_then(|r| r.child("latin")).and_then(|l| l.attr("typeface")).unwrap_or(if s.written.as_ref().is_some_and(|w| w.major) { "+mj-lt" } else { "+mn-lt" });
    let color = |path: &[&str]| first.and_then(|r| r.path(path)).and_then(|f| theme.color_dml(f));
    let number = |k: &str| attr(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.);
    Letters {
        font: if font.starts_with("+mj") { theme.major.clone() } else if font.starts_with('+') { theme.minor.clone() } else { font.to_string() },
        size: s.size,
        bold: s.bold,
        italic: s.italic,
        underline: attr("u").and_then(Underline::from_drawing),
        underline_color: color(&["uFill", "solidFill"]),
        overline: None,
        strike: match attr("strike") {
            None | Some("noStrike") => 0,
            Some("dblStrike") => 2,
            _ => 1,
        },
        color: Some(s.color),
        fill: color(&["highlight"]),
        position: number("baseline").partial_cmp(&0.).map_or(0, |o| o as i8),
        caps: match attr("cap") {
            Some("all") => 1,
            Some("small") => 2,
            _ => 0,
        },
        spacing: number("spc") / 100.,
        raise: None,
        hidden: None,
        fx: None,
        lang: None,
    }
}

impl App {
    /// The first of the chosen shapes that has text or can have it.
    fn chosen_shape(&self) -> Option<(&Shape, &OfficeTheme)> {
        let Some(View::Sheet(v)) = self.view() else { return None };
        let h = v.workbook.sheets.get(v.idx)?;
        let s = v.picks().iter().filter_map(|x| h.objects.get(x.object()?)).find_map(|o| o.with_text())?;
        Some((s, &v.workbook.styles.theme))
    }
    pub(super) fn chosen_shape_letters(&self) -> Option<Letters> {
        self.chosen_shape().map(|(s, t)| letters_of(s, t))
    }
    /// What the bar shows of them.
    pub(super) fn show_shape_letters(&self, a: &mut bar::Appearance) {
        let Some((s, theme)) = self.chosen_shape() else { return };
        let l = letters_of(s, theme);
        (a.font, a.size, a.bold, a.italic, a.underline, a.strike, a.position, a.color) = (l.font, l.size, l.bold, l.italic, l.underline.is_some(), l.strike > 0, l.position, l.color);
        a.align = match s.written.as_ref().and_then(|w| w.body.find("pPr")).and_then(|p| p.attr("algn")) {
            Some("just" | "dist") => 3,
            _ => s.across as u8,
        };
    }
    fn dress_chosen(&mut self, letters: &[TextFormat], across: Option<u8>, down: Option<Place>) {
        let picks = self.picks();
        let items: Vec<usize> = picks.iter().filter_map(|x: &Item| x.object()).collect();
        let done = self.edit(|e, v| e.format_shapes(&mut v.workbook, v.idx, &items, letters, across, down));
        if let (Some(()), Some(v)) = (done, self.sheet_view()) {
            v.pick(picks);
        }
    }
    /// Changes of the letters while there are shapes chosen. False if there is none.
    pub(super) fn change_shape_letters(&mut self, v: &[Change]) -> bool {
        if self.chosen_shape().is_none() {
            return false;
        }
        let v: Vec<TextFormat> = v.iter().filter_map(for_slides).collect();
        if !v.is_empty() {
            self.dress_chosen(&v, None, None);
        }
        true
    }
    /// An order of the bar or of the keys, for the text of the chosen shapes. Returns whether it was.
    pub(super) fn shape_letters_cmd(&mut self, a: Action) -> bool {
        let Some(now) = self.chosen_shape_letters() else { return false };
        let f = match a {
            Action::Bold => TextFormat::Bold(!now.bold),
            Action::Italic => TextFormat::Italic(!now.italic),
            Action::Underline => TextFormat::Underline(now.underline.is_none()),
            Action::Strike => TextFormat::Strike(now.strike == 0),
            Action::Size(d) => TextFormat::Size(other_size(now.size, d)),
            Action::SetSize(i) => TextFormat::Size(i as f32 / 10.),
            Action::Font(n) => TextFormat::Font(n.into()),
            Action::Color(false, c) => TextFormat::Color(c),
            Action::HAlign(x) => {
                self.dress_chosen(&[], Some(x % 4), None);
                return true;
            }
            Action::VAlign(x) => {
                self.dress_chosen(&[], None, Some([Place::Start, Place::Middle, Place::End][x as usize % 3]));
                return true;
            }
            Action::ClearFormat => {
                // Without a size, each program would give them its own.
                self.dress_chosen(&[TextFormat::Clear, TextFormat::Size(11.)], None, None);
                return true;
            }
            _ => return false,
        };
        self.dress_chosen(&[f], None, None);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::letters::Op;
    use super::super::tests::Bench;
    use super::*;

    fn sheet() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        b.paint();
        b.app.edit(|e, v| {
            for (k, t) in ["One", "Two", ""].iter().enumerate() {
                e.insert_shape(&mut v.workbook, 0, [80. + 170. * k as f64, 60., 150., 80.], &Shape { text: t.to_string(), ..Shape::new("rect") })?;
            }
            Ok(())
        });
        b.paint();
        b
    }
    fn pick(b: &mut Bench, v: &[usize]) {
        b.app.sheet_view().unwrap().pick(v.iter().map(|k| Item::Object(*k)).collect());
        b.paint();
    }
    fn shape(b: &mut Bench, k: usize) -> Shape {
        b.app.sheet_view().unwrap().sheet().unwrap().objects[k].content.with_text().unwrap().clone()
    }

    #[test]
    fn the_bar_goes_to_the_text_of_what_is_chosen() {
        let mut b = sheet();
        pick(&mut b, &[0, 1]);
        for a in [Action::Bold, Action::Underline, Action::SetSize(240), Action::Font("Lato"), Action::Color(false, Some(0xFF0000)), Action::HAlign(2), Action::VAlign(0)] {
            b.app.make(a);
            b.paint();
        }
        for k in [0, 1] {
            let s = shape(&mut b, k);
            assert_eq!((s.bold, s.size, s.color, s.across, s.down), (true, 24., 0xFF0000, Place::End, Place::Start));
            assert!(s.written.unwrap().body.find("latin").unwrap().attr("typeface") == Some("Lato"));
        }
        assert!(!shape(&mut b, 2).bold);
        // Still chosen, and the bar says how they are.
        assert_eq!(b.app.picks().len(), 2);
        let a = b.app.appearance().unwrap();
        assert_eq!((a.font.as_str(), a.size, a.bold, a.underline, a.color, a.align), ("Lato", 24., true, true, Some(0xFF0000), 2));
        // The cell under them is as it was.
        b.app.sheet_view().unwrap().pick(vec![]);
        assert!(!b.app.appearance().unwrap().bold);
        for _ in 0..7 {
            b.app.make(Action::Undo);
        }
        assert!(!shape(&mut b, 0).bold && shape(&mut b, 0).size == 11.);
        testdir::package::check("letters of shapes", &b.app.tabs[b.app.current].bytes().unwrap());
    }
    #[test]
    fn with_the_keys_and_the_dialog() {
        let mut b = sheet();
        pick(&mut b, &[2]);
        b.key(Key::Char('b'), true);
        assert!(shape(&mut b, 2).bold);
        b.paint();
        b.app.make(Action::Letters(Op::Dialog));
        b.app.make(Action::Dialog(dialog::Act::Choose(dialog::LETTERS_UNDERLINE, 6)));
        b.paint();
        b.key(Key::Enter, false);
        b.paint();
        let l = b.app.chosen_shape_letters().unwrap();
        assert_eq!((l.underline, l.bold), (Some(Underline::Wave), true));
        b.app.make(Action::Letters(Op::Position(1)));
        assert_eq!(b.app.chosen_shape_letters().unwrap().position, 1);
        b.app.make(Action::ClearFormat);
        let l = b.app.chosen_shape_letters().unwrap();
        assert_eq!((l.underline, l.bold, l.position), (None, false, 0));
    }
    #[test]
    fn a_line_has_no_letters() {
        let mut b = sheet();
        b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [10., 200., 90., 0.], &Shape::new("line")));
        pick(&mut b, &[3]);
        b.app.make(Action::Bold);
        assert!(b.app.tabs[0].note.is_some());
        b.app.sheet_view().unwrap().pick(vec![]);
        assert!(!b.app.appearance().unwrap().bold);
    }
}
