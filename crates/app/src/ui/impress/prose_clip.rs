//! Text of the slides to the clipboard and from it with what the other programs say of it too:
//! bold and the like, colours, links, bullets and their levels.
use ooxml::light_sort::LightSort as _;
use super::super::prose::{equations, page, read_prose, to_write};
use super::*;
use crate::clip::{self, Ready, Source};
#[cfg(test)]
use presentation::TextView;

impl App {
    /// Leaves what is being copied of a text for the other programs.
    pub(super) fn offer_prose(&mut self, body: u32, from: BodyPos, until: BodyPos) {
        let Some(v) = self.slides() else { return };
        let Some(t) = v.current_text_view().filter(|t| t.body == body).cloned() else { return };
        let i = v.current;
        let Some((lines, own)) = v.editor.as_mut().and_then(|e| Some((e.lines_of(i, body)?, e.own_looks(i, body)))) else { return };
        let e = v.editor.as_mut();
        let mut equations = e.map(|e| t.checkpoints.iter().filter(|h| h.is_equation()).filter_map(|h| {
            let at = BodyPos { p: h.para, i: h.begin };
            Some((at, document::html::maths::write(&e.equation_at(i, body, at)?)))
        }).collect::<Vec<_>>()).unwrap_or_default();
        equations.light_sort_by_key(|e| (e.0.p, e.0.i));
        let html = page(&t, &lines, &own, &equations, from, until);
        self.offer(Ready(clip::HTML, Arc::new(html.into_bytes())));
    }
    /// Text of another program with its bold, its links and its lists. False if it is not that,
    /// or if the page and the text do not say the same: then it goes as text.
    pub(in crate::ui) fn paste_prose(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        let Some(text) = text else { return false };
        if self.values_only || self.takes_look_here() || !self.nothing_over() || self.focus.is_some() || !c.has(clip::HTML) || !self.can_edit() {
            return false;
        }
        // What was copied here goes its own way, which keeps everything.
        if self.own_slide_text(text) {
            return false;
        }
        let clean = |s: &str| s.replace("\r\n", "\n").trim_end().to_string();
        let Some(v) = self.slides() else { return false };
        if v.notes_field.is_some() || v.text.is_none() && v.copied_text().is_some_and(|o| clean(o) == clean(text)) {
            return false;
        }
        let Some(v) = read_prose(text, c) else { return false };
        self.pasting.took = Some(crate::ui::paste_look::Took::Fixed);
        if self.slides().is_some_and(|v| v.text.is_none()) {
            self.impress_op(Op::TextBox);
        }
        let Some(t) = self.slides().and_then(|v| v.text.clone()) else { return false };
        self.slides_now();
        let here = self.slides().and_then(|v| v.current_text_view()).and_then(|x| x.paragraphs.get(t.range().0.p)).map_or((0, 0), |p| (p.level, p.bullet));
        self.in_text(|e, i, t| {
            let (from, until) = t.range();
            let maths = if e.takes_equations(i) { equations(&v, from) } else { vec![] };
            let v = to_write(&v, here, from.i == 0, e.is_title(i, t.shape));
            if maths.is_empty() {
                return e.write_paragraphs(i, t.shape, t.body, from, until, &v, &t.pending);
            }
            e.group(|e| {
                let (body, end) = e.write_paragraphs(i, t.shape, t.body, from, until, &v, &t.pending)?;
                e.insert_equations(i, t.shape, body, &maths, end)
            })
        });
        true
    }
    /// What there is on the slide, as it is after the last change.
    fn slides_now(&mut self) {
        let f = &mut self.fonts;
        if let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.ensure(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{Memory, Offer};
    use crate::ui::tests::Bench;

    fn seen(b: &mut Bench) -> TextView {
        b.paint();
        b.app.slides().unwrap().current_text_view().unwrap().clone()
    }
    fn slides() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b
    }

    #[test]
    fn text_of_another_program_keeps_what_it_says() {
        let html = "<p>Plan <b>de obra</b> y <a href=\"https://example.org/\">web</a></p><ul><li>Uno</li><ul><li><i>Dos</i></li></ul></ul><p>H<sub>2</sub>O</p>";
        let offer = |t: &str| Memory(Some(Offer::new(t.into(), Some(Arc::new(Ready(clip::HTML, Arc::new(html.as_bytes().to_vec())))))));
        let mut b = slides();
        b.app.make(Action::Impress(Op::TextBox));
        b.app.paste_slides("Antes: ", false);
        b.app.paste_from(&mut offer("Plan de obra y web\nUno\nDos\nH2O"));
        let t = seen(&mut b);
        let with = |f: fn(&presentation::GlyphInfo) -> bool| t.checkpoints.iter().filter(|h| f(&h.letter)).map(|h| h.log.clone()).collect::<String>();
        assert_eq!(with(|g| g.bold), "de obra");
        assert_eq!(with(|g| g.italic), "Dos");
        assert_eq!(with(|g| g.rise < 0), "2");
        assert_eq!(t.paragraphs.iter().map(|p| (p.level, p.bullet)).collect::<Vec<_>>(), [(0, 0), (0, 1), (1, 1), (0, 0)]);
        let v = b.app.slides().unwrap();
        assert!(v.editor.as_mut().unwrap().link_range(0, t.body, BodyPos { p: 0, i: 23 }).is_some());
        // One step, and it goes on after it.
        b.app.make(Action::Undo);
        assert_eq!(seen(&mut b).paragraphs.len(), 1);
        // As the lists of RustyWriter and others are in the text.
        b.app.paste_from(&mut offer("Plan de obra y web\n\u{2022}\tUno\n\u{25e6}\tDos\nH2O"));
        assert_eq!(seen(&mut b).paragraphs.iter().map(|p| p.bullet).collect::<Vec<_>>(), [0, 1, 1, 0]);
        b.app.make(Action::Undo);
        assert_eq!(seen(&mut b).paragraphs.len(), 1);
        // The page says something else than the text: the text is what goes.
        b.app.paste_from(&mut offer("Otra cosa"));
        let t = seen(&mut b);
        assert!(t.checkpoints.iter().all(|h| !h.letter.bold) && t.paragraphs.len() == 1);
    }
    #[test]
    fn text_of_a_slide_goes_with_its_look() {
        let mut b = slides();
        b.app.make(Action::Impress(Op::TextBox));
        let html = "<ol><li>Uno <b>más</b></li><ul><li>Dos &lt;b&gt;</li></ul></ol><p>Fin</p>";
        b.app.paste_from(&mut Memory(Some(Offer::new("Uno más\nDos <b>\nFin".into(), Some(Arc::new(Ready(clip::HTML, Arc::new(html.as_bytes().to_vec()))))))));
        b.paint();
        b.app.make(Action::All);
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
        let mut c = Memory(Some(Offer::new(s, b.app.take_extra())));
        let h = c.html().unwrap();
        assert!(h.contains("<ol><li>Uno <b>más</b></li>\n<ul><li>Dos &lt;b&gt;</li>\n</ul></ol><p>Fin</p>"), "{h}");
        // Only a part of a paragraph.
        let v = b.app.slides().unwrap();
        let t = v.text.as_mut().unwrap();
        (t.anchor, t.cur) = (BodyPos { p: 0, i: 2 }, BodyPos { p: 0, i: 7 });
        assert!(matches!(b.app.make(Action::Copy), Some(WindowCommand::Copy(s)) if s == "o má"));
        let h = Memory(Some(Offer::new(String::new(), b.app.take_extra()))).html().unwrap();
        assert!(h.contains("<li>o <b>m"), "{h}");
    }
}
