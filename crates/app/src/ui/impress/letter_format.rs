//! What slides and drawings give to the common parts for letters and format brush
//! (`ui/letters.rs` and `ui/brush.rs`).
use super::super::letters::{Change, Letters};
use super::*;
use document::edit::LetterCase;
use document::Underline;

fn apply(l: &mut Letters, f: &TextFormat) {
    match f {
        TextFormat::Bold(b) => l.bold = *b,
        TextFormat::Italic(b) => l.italic = *b,
        TextFormat::Underline(b) => l.underline = b.then_some(Underline::Simple),
        TextFormat::UnderlineKind(u, c) => (l.underline, l.underline_color) = (*u, *c),
        TextFormat::Strike(b) => l.strike = *b as u8,
        TextFormat::DoubleStrike => l.strike = 2,
        TextFormat::Caps(n) => l.caps = *n,
        TextFormat::Spacing(p) => l.spacing = *p,
        TextFormat::Highlight(c) => l.fill = *c,
        TextFormat::Baseline(b) => l.position = b.signum(),
        TextFormat::Size(s) => l.size = *s,
        TextFormat::Grow(d, _) => l.size = ooxml::letter_sizes::step(l.size, *d),
        TextFormat::Font(f) => l.font = f.clone(),
        TextFormat::Color(c) => l.color = *c,
        TextFormat::Language(s) => l.lang = l.lang.map(|_| document::lang::number(s)),
        TextFormat::Overline(o) => l.overline = Some(*o),
        TextFormat::Outline(b, _) => l.fx.iter_mut().for_each(|x| x.outline = *b),
        TextFormat::Shadow(b) => l.fx.iter_mut().for_each(|x| x.shadow = *b),
        TextFormat::Opacity(v, _) => l.fx.iter_mut().for_each(|x| x.opacity = *v),
        TextFormat::Link(_) | TextFormat::Clear => {}
    }
}
/// `color` is that of the letters now, for those that do not say it.
pub(in crate::ui) fn for_slides(c: &Change, color: u32) -> Option<TextFormat> {
    Some(match c.clone() {
        Change::Font(f) => TextFormat::Font(f),
        Change::Size(s) => TextFormat::Size(s),
        Change::Bold(b) => TextFormat::Bold(b),
        Change::Italic(b) => TextFormat::Italic(b),
        Change::Underline(u, c) => TextFormat::UnderlineKind(u, c),
        Change::Strike(2) => TextFormat::DoubleStrike,
        Change::Strike(n) => TextFormat::Strike(n == 1),
        Change::Color(c) => TextFormat::Color(c),
        Change::Fill(c) => TextFormat::Highlight(c),
        Change::Position(p) => TextFormat::Baseline(match p {
            1 => 30,
            -1 => -25,
            _ => 0,
        }),
        Change::Caps(n) => TextFormat::Caps(n),
        Change::Spacing(p) => TextFormat::Spacing(p),
        Change::Language(n) => TextFormat::Language(super::super::letters::language_tag(n)),
        Change::Outline(b) => TextFormat::Outline(b, color),
        Change::Shadow(b) => TextFormat::Shadow(b),
        Change::Overline(l) => TextFormat::Overline(l),
        Change::Opacity(v, c) => TextFormat::Opacity(v, c.unwrap_or(color)),
        // They do not exist here, and are not offered.
        Change::Raise(_) | Change::Hidden(_) | Change::Stretch(_) | Change::Relief(_) | Change::Emphasis(_) | Change::Border(_) | Change::Features(..) | Change::Turn(..) => return None,
    })
}

/// Letters as those of a text, with the format that waits for the next ones.
pub(in crate::ui) fn letters_of(g: presentation::GlyphInfo, pending: &[TextFormat]) -> Letters {
    let mut l = Letters {
        font: g.font,
        size: g.size,
        bold: g.bold,
        italic: g.italic,
        underline: g.line,
        underline_color: g.line_color,
        overline: Some(g.overline),
        strike: if g.double_strike { 2 } else { g.strike as u8 },
        color: Some(g.color),
        fill: g.fill,
        position: g.rise.signum(),
        caps: g.caps,
        spacing: g.spacing,
        raise: None,
        hidden: None,
        fx: Some(document::LetterFx { outline: g.outline, shadow: g.shadow, opacity: g.opacity, ..Default::default() }),
        few_fx: true,
        features: None,
    lang: None,
    };
    pending.iter().for_each(|f| apply(&mut l, f));
    l
}

impl SlidesView {
    /// The letters at the cursor or of what is chosen, with what the next ones will have.
    pub(in crate::ui) fn letters(&self) -> Option<Letters> {
        let g = self.current_letter()?;
        let pending: &[TextFormat] = self.text.as_ref().map_or(&[], |t| &t.pending);
        let lang = pending.iter().rev().find_map(|f| if let TextFormat::Language(s) = f { Some(document::lang::number(s)) } else { None }).unwrap_or(g.lang);
        Some(Letters { lang: Some(lang), ..letters_of(g, pending) })
    }
}

/// The look of a shape or of a text, to paint with it.
struct Painter(presentation::edit::Look);
impl brush::Paint for Painter {
    fn paint(&self, app: &mut App) {
        app.paste_look(&self.0);
    }
}

impl App {
    /// Makes the letters chosen larger or smaller, each one from its own size. False if there are none and it
    /// is for the next ones.
    pub(in crate::ui) fn grow_slide_letters(&mut self, d: i32) -> bool {
        let ids = self.affected();
        let Some(v) = self.slides() else { return false };
        let (t, i) = (v.text.clone(), v.current);
        let mut written = t.as_ref().filter(|_| v.chosen_cells().is_none()).map(|t| t.range());
        if let (Some((a, b)), Some(t)) = (written, &t) {
            if a == b {
                // In the middle of a word it is for the whole of it.
                let word = v.editor.as_mut().and_then(|e| ::ooxml::word_ends::inside_word(&e.logical(i, t.body, a.p), a.i));
                let Some((x, y)) = word else { return false };
                written = Some((BodyPos { i: x, ..a }, BodyPos { i: y, ..a }));
            }
        }
        const END: BodyPos = BodyPos { p: usize::MAX - 1, i: usize::MAX };
        let mut places = vec![];
        for id in &ids {
            let bodies: Vec<u32> = match (v.table_bodies(*id), &t) {
                (Some(b), _) => b,
                (None, Some(t)) if t.shape == *id => vec![t.body],
                _ => v.shape(*id).and_then(|f| f.text.as_ref()).map(|t| t.body).into_iter().collect(),
            };
            for body in bodies {
                let (a, b) = written.unwrap_or((BodyPos::default(), END));
                places.extend(v.tv_of(*id, body).map(|tv| (*id, body, text_moves::steps(tv, a, b, d))));
            }
        }
        self.with_slides(|v, f| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let bodies = e.at_once(|e| places.iter().map(|(id, body, x)| e.format_pieces(i, *id, *body, x)).collect::<Result<Vec<_>, _>>())?;
            for ((id, was, _), now) in places.iter().zip(bodies) {
                if let Some(t) = v.text.as_mut().filter(|t| t.shape == *id && t.body == *was && now != 0) {
                    t.body = now;
                }
            }
            v.relayout_all(&ids, f);
            Ok(())
        });
        true
    }
    pub(in crate::ui) fn change_slide_letters(&mut self, v: &[Change]) {
        let color = self.letters_now().and_then(|l| l.color).unwrap_or(0);
        self.text_formats(v.iter().filter_map(|c| for_slides(c, color)).collect());
        let odf = self.tabs.get(self.current).and_then(|p| p.path.extension()).is_some_and(|e| ["odp", "otp", "odg", "otg"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        if !odf && !self.is_current_drawing() && v.iter().any(|c| matches!(c, Change::Overline(Some(_)))) {
            self.notify("PowerPoint no tiene suprarrayado y no lo enseñará. En ODP se ve también en LibreOffice.");
        }
    }
    pub(in crate::ui) fn slide_brush(&mut self) -> Option<std::rc::Rc<dyn brush::Paint>> {
        self.copy_look().map(|l| std::rc::Rc::new(Painter(l)) as _)
    }
    /// Changes the case of the text chosen, of the word at the cursor or of the shapes chosen.
    pub(in crate::ui) fn slide_case(&mut self, case: Option<LetterCase>) {
        let ids = self.affected();
        self.with_slides(|v, f| {
            let i = v.current;
            let t = v.text.clone();
            // The places, before anything changes: shape, body and from where to where.
            let mut places: Vec<(u32, u32, BodyPos, BodyPos)> = vec![];
            for id in &ids {
                let table = v.table_bodies(*id);
                let body = v.shape(*id).and_then(|f| f.text.as_ref()).map(|t| t.body);
                let e = v.editor.as_mut().ok_or("no se puede editar")?;
                match (table, &t) {
                    (Some(cells), _) => places.extend(cells.into_iter().map(|b| (*id, b, BodyPos::default(), e.text_end(i, b)))),
                    (None, Some(t)) => {
                        let (mut a, mut b) = t.range();
                        if a == b {
                            (a.i, b.i) = text_moves::word_at(&e.logical(i, t.body, a.p), a.i);
                        }
                        places.push((*id, t.body, a, b));
                    }
                    (None, None) => places.extend(body.map(|b| (*id, b, BodyPos::default(), e.text_end(i, b)))),
                }
            }
            places.retain(|p| p.2 != p.3);
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            // The first texts are enough to know how it is now.
            let case = case.unwrap_or_else(|| {
                let s: Vec<String> = places.iter().take(20).map(|p| e.text_between(i, p.1, p.2, p.3)).collect();
                let case = LetterCase::next(&s.join("\n"));
                match places[..] {
                    [(_, b, x, y)] if x.p == y.p => case.or_next(&e.logical(i, b, x.p), x.i, y.i),
                    _ => case,
                }
            });
            let ends = e.at_once(|e| places.iter().map(|p| e.letter_case(i, p.0, p.1, p.2, p.3, case)).collect::<Result<Vec<_>, _>>())?;
            if let (Some(x), Some((_, end)), Some(p)) = (&mut v.text, ends.first(), places.first()) {
                if x.cur != x.anchor {
                    (x.anchor, x.cur) = (p.2, *end);
                }
            }
            v.relayout_all(&ids, f);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::letters::Op as OpL;
    use super::*;
    use crate::ui::tests::Bench;

    fn bench(text: &str) -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        let id = e.insert_shape(0, 0, [100., 100., 300., 60.]).unwrap();
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), text, &[]).unwrap();
        v.sel = vec![id];
        b.paint();
        (b, id)
    }
    fn now(b: &mut Bench) -> Letters {
        b.paint();
        b.app.letters_now().unwrap()
    }
    fn text(b: &mut Bench, id: u32) -> String {
        b.paint();
        let v = b.app.slides().unwrap();
        let body = v.shape(id).unwrap().text.as_ref().unwrap().body;
        v.editor.as_mut().unwrap().logical(0, body, 0)
    }

    #[test]
    fn every_change_of_the_letters_in_one_step() {
        let (mut b, _) = bench("Agua");
        let before = now(&mut b);
        let want = Letters { underline: Some(Underline::Wave), underline_color: Some(0xFF0000), strike: 2, caps: 2, spacing: 1.5, position: 1, fill: Some(0xFFFF00), bold: true, ..before.clone() };
        b.app.change_letters(&before.changes(&want));
        assert_eq!(now(&mut b), want);
        b.app.make(Action::Undo);
        assert_eq!(now(&mut b), before);
        b.app.change_letters(&before.changes(&want));
        b.app.make(Action::ClearFormat);
        assert_eq!(now(&mut b), before);
        // The same ones as in a document, with their keys.
        b.app.key(Key::Char('p'), Mods { ctrl: true, shift: true, alt: false }, None);
        assert_eq!(now(&mut b).position, 1);
        b.app.make(Action::Letters(OpL::Position(1)));
        assert_eq!(now(&mut b).position, 0);
    }
    /// Only their outline, a shadow, a line over them and what is seen through them: painted, saved
    /// and as they were when it is taken away.
    #[test]
    fn effects_of_the_letters() {
        let (mut b, id) = bench("Agua");
        let before = now(&mut b);
        let fx = document::LetterFx { outline: true, shadow: true, opacity: 40, ..Default::default() };
        let want = Letters { fx: Some(fx), overline: Some(Some((Underline::Double, Some(0x00AA00)))), color: Some(0x112233), ..before.clone() };
        b.app.change_letters(&before.changes(&want));
        assert_eq!(now(&mut b), want);
        let v = b.app.slides().unwrap();
        let page = v.editor.as_mut().unwrap().page(0, &mut Fonts::default()).unwrap();
        let look = page.commands.iter().find_map(|c| if let Command::Text { shape, color, .. } = c { Some((shape.look, *color)) } else { None }).unwrap();
        assert!(look.0.outline && look.0.shadow && look.0.opacity == 40 && look.1 == 0x112233, "{look:?}");
        assert_eq!(page.commands.iter().filter(|c| matches!(c, Command::Overlay { color: 0x00AA00, .. })).count(), 2);
        // One at a time, without touching the others, and also what is typed next.
        let less = Letters { fx: Some(document::LetterFx { outline: false, ..fx }), ..want.clone() };
        b.app.change_letters(&want.changes(&less));
        assert_eq!(now(&mut b), less);
        b.app.slides().unwrap().write_to(id, None, BodyPos { p: 0, i: 4 });
        b.app.change_letters(&less.changes(&before));
        b.write("x");
        assert_eq!((now(&mut b).fx, now(&mut b).overline), (before.fx, before.overline));
    }
    #[test]
    fn case_of_shapes_and_words() {
        let (mut b, id) = bench("hola mundo");
        for want in ["Hola mundo", "Hola Mundo", "HOLA MUNDO", "hola mundo"] {
            b.app.make(Action::Letters(OpL::Case(None)));
            assert_eq!(text(&mut b, id), want);
        }
        let v = b.app.slides().unwrap();
        let p = BodyPos { p: 0, i: 7 };
        v.write_to(id, Some(p), p);
        b.app.key(Key::F3, Mods { shift: true, ..Default::default() }, None);
        assert_eq!(text(&mut b, id), "hola Mundo");
    }
    #[test]
    fn ctrl_d_still_duplicates() {
        let (mut b, _) = bench("a");
        let n = b.app.slides().unwrap().shapes().len();
        b.app.key(Key::Char('d'), Mods { ctrl: true, ..Default::default() }, None);
        b.paint();
        assert_eq!(b.app.slides().unwrap().shapes().len(), n + 1);
    }
}
