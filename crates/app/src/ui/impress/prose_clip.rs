//! Text of the slides to the clipboard and from it with what the other programs say of it too:
//! bold and the like, links, bullets and their levels. Its size and its font are those of the place
//! where it goes, as in RustyWriter.
use super::*;
use crate::clip::{self, Ready, Source};
use document::html::{read, HtmlBlock, HtmlRun};
use ooxml::tree::escape;
use presentation::ClickAction;
use presentation::TextView;
use std::fmt::Write as _;

/// Past these, what is pasted is only text: each one is a change of its own.
const MAX_PARAGRAPHS: usize = 2_000;
const MAX_RUNS: usize = 10_000;

/// Part of a text as a web page. `lines` has what each paragraph says.
fn page(t: &TextView, lines: &[String], from: BodyPos, until: BodyPos) -> String {
    let mut o = String::from("<html><head><meta charset=\"utf-8\"><meta name=\"generator\" content=\"RustyOffice\"></head><body><!--StartFragment-->");
    let mut open: Vec<&str> = vec![];
    let up_to = |o: &mut String, open: &mut Vec<&str>, n: usize| {
        while open.len() > n {
            let _ = write!(o, "</{}>", open.pop().unwrap_or_default());
        }
    };
    for (p, line) in lines.iter().enumerate().take(until.p + 1).skip(from.p) {
        let (level, bullet) = t.paragraphs.get(p).map_or((0, 0), |x| (x.level.min(8), x.bullet));
        let tag = if bullet == 0 { "p" } else { "li" };
        if bullet == 0 {
            up_to(&mut o, &mut open, 0);
        } else {
            let list = if bullet == 2 { "ol" } else { "ul" };
            up_to(&mut o, &mut open, level + 1);
            if open.len() == level + 1 && open.last() != Some(&list) {
                up_to(&mut o, &mut open, level);
            }
            while open.len() <= level {
                let _ = write!(o, "<{list}>");
                open.push(list);
            }
        }
        let _ = write!(o, "<{tag}>");
        let first = if p == from.p { from.i } else { 0 };
        let last = if p == until.p { until.i.min(line.len()) } else { line.len() };
        let between = |a: usize, b: usize| line.get(a..b).map(|s| escape(s).replace('\u{b}', "<br>")).unwrap_or_default();
        let mut at = first;
        for h in t.checkpoints.iter().filter(|h| h.para == p) {
            let (a, b) = (h.begin.max(at), h.end.min(last));
            if a >= b {
                continue;
            }
            // The space where a line breaks is not drawn.
            o += &between(at, a);
            let g = &h.letter;
            let tags: Vec<&str> = [(g.bold, "b"), (g.italic, "i"), (g.underline, "u"), (g.strike, "s"), (g.rise > 0, "sup"), (g.rise < 0, "sub")].iter().filter(|t| t.0).map(|t| t.1).collect();
            tags.iter().for_each(|t| o += &format!("<{t}>"));
            o += &between(a, b);
            tags.iter().rev().for_each(|t| o += &format!("</{t}>"));
            at = b;
        }
        if at < last {
            o += &between(at, last);
        }
        let _ = writeln!(o, "</{tag}>");
    }
    up_to(&mut o, &mut open, 0);
    o + "<!--EndFragment--></body></html>"
}

/// What a run says of its letters that is not what the place gives.
fn formats(r: &HtmlRun) -> Vec<TextFormat> {
    let mut v = vec![];
    if r.bold {
        v.push(TextFormat::Bold(true));
    }
    if r.italic {
        v.push(TextFormat::Italic(true));
    }
    if r.underline && r.link.is_none() {
        v.push(TextFormat::Underline(true));
    }
    if r.strike {
        v.push(TextFormat::Strike(true));
    }
    if r.raised != 0 {
        v.push(TextFormat::Baseline(if r.raised > 0 { 30 } else { -25 }));
    }
    v
}

/// Whether the paragraphs of a page are what the text says. The signs and numbers of a list are
/// letters in the text, with a tab, and not in the page.
fn same_text(v: &[Paragraph], text: &str) -> bool {
    const SIGN: usize = 12;
    let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let all = bare(text);
    let (mut rest, mut signs) = (all.as_str(), 0);
    for (list, chunks) in v {
        let p: String = chunks.iter().map(|r| bare(&r.text)).collect();
        if let Some(r) = rest.strip_prefix(p.as_str()).filter(|_| !p.is_empty()) {
            rest = r;
            continue;
        }
        if p.is_empty() {
            continue;
        }
        let near = rest.char_indices().skip(1).take(SIGN).find_map(|(k, _)| rest[k..].strip_prefix(p.as_str()));
        let Some(r) = near.filter(|_| list.is_some()) else { return false };
        (rest, signs) = (r, signs + 1);
    }
    // A tab of the text itself is not in the page.
    rest.is_empty() && text.trim_end().matches('\t').count() <= signs
}

impl App {
    /// Leaves what is being copied of a text for the other programs.
    pub(super) fn offer_prose(&mut self, body: u32, from: BodyPos, until: BodyPos) {
        let Some(v) = self.slides() else { return };
        let Some(t) = v.current_text_view().filter(|t| t.body == body).cloned() else { return };
        let i = v.current;
        let Some(lines) = v.editor.as_mut().and_then(|e| e.lines_of(i, body)) else { return };
        let html = page(&t, &lines, from, until);
        self.offer(Ready(clip::HTML, Arc::new(html.into_bytes())));
    }
    /// Text of another program with its bold, its links and its lists. False if it is not that,
    /// or if the page and the text do not say the same: then it goes as text.
    pub(in crate::ui) fn paste_prose(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        let Some(text) = text.filter(|t| !t.trim().is_empty() && t.matches('\t').take(MAX_PARAGRAPHS + 1).count() <= MAX_PARAGRAPHS) else { return false };
        if self.values_only || !self.nothing_over() || self.focus.is_some() || !c.has(clip::HTML) || !self.can_edit() {
            return false;
        }
        let clean = |s: &str| s.replace("\r\n", "\n").trim_end().to_string();
        // What was copied here goes its own way, which keeps everything.
        if self.copied_text.as_ref().is_some_and(|o| clean(&o.text) == clean(text)) {
            return false;
        }
        let Some(v) = self.slides() else { return false };
        if v.notes_field.is_some() || v.text.is_none() && v.copied_text().is_some_and(|o| clean(o) == clean(text)) {
            return false;
        }
        let Some(blocks) = c.html().and_then(|h| clip::guarded(|| Some(read(&h)))) else { return false };
        let mut v = vec![];
        for b in blocks {
            let HtmlBlock::Paragraph { list, chunks, .. } = b else { return false };
            v.push((list, chunks));
        }
        let plain = v.iter().all(|p| p.0.is_none() && p.1.iter().all(|r| r.link.is_none() && formats(r).is_empty()));
        if plain || !same_text(&v, text) || v.len() > MAX_PARAGRAPHS || v.iter().map(|p| p.1.len()).sum::<usize>() > MAX_RUNS {
            return false;
        }
        if self.slides().is_some_and(|v| v.text.is_none()) {
            self.impress_op(Op::TextBox);
        }
        let Some(t) = self.slides().and_then(|v| v.text.clone()) else { return false };
        self.slides_now();
        let here = self.slides().and_then(|v| v.current_text_view()).and_then(|x| x.paragraphs.get(t.range().0.p)).map_or((0, 0), |p| (p.level, p.bullet));
        self.in_text(|e, i, t| e.at_once(|e| write_prose(e, i, t, &v, here)));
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

type Paragraph = (Option<document::html::HtmlList>, Vec<HtmlRun>);
/// Writes those paragraphs over what is chosen. `here`: level and bullet of the one with the cursor.
fn write_prose(e: &mut Editor, i: usize, t: &InText, v: &[Paragraph], here: (usize, u8)) -> Result<(u32, BodyPos), String> {
    let line = |r: &HtmlRun| r.text.replace('\n', "\u{b}");
    let text = v.iter().map(|p| p.1.iter().map(line).collect::<String>()).collect::<Vec<_>>().join("\n");
    let (from, until) = t.range();
    let title = e.is_title(i, t.shape);
    let (mut body, end) = e.write(i, t.shape, t.body, from, until, &text, &t.pending)?;
    for (k, (list, chunks)) in v.iter().enumerate() {
        let p = from.p + k;
        let mut at = if k == 0 { from.i } else { 0 };
        for r in chunks {
            let a = BodyPos { p, i: at };
            at += line(r).len();
            let b = BodyPos { p, i: at };
            let f = formats(r);
            if !f.is_empty() && a < b {
                body = e.format_values(i, t.shape, body, a, b, &f)?;
            }
            if let Some(l) = r.link.as_ref().filter(|l| a < b && ooxml::is_safe_link(l)) {
                body = e.link(i, t.shape, body, a, b, Some(&ClickAction::Web(l.clone())))?;
            }
        }
        // A title has no lists.
        if title {
            continue;
        }
        // In the middle of what a paragraph said, it stays what it was.
        let Some(l) = list.filter(|_| k > 0 || from.i == 0) else { continue };
        let kind = if l.numbered { 2 } else { 1 };
        if here.1 != kind {
            body = e.paragraphs(i, t.shape, body, p, p, ParaFormat::Bullet(kind), &[here])?;
        }
        if l.level > 0 {
            body = e.paragraphs(i, t.shape, body, p, p, ParaFormat::Level(l.level as i32), &[(here.0, kind)])?;
        }
    }
    Ok((body, end))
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
