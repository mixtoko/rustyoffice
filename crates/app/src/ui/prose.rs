//! Text with its look between the programs, for all that has paragraphs of DrawingML: the slides and the
//! shapes over the cells. It is copied as a page that says what somebody chose and not what the place
//! gives, and what is pasted takes from the place whatever the page does not say.
use super::*;
use crate::clip::{self, Source};
use document::html::{from_office, read, read_as, HtmlBlock, HtmlCell, HtmlList, HtmlRun, PARAGRAPH};
use document::Align;
use ooxml::text_edit::{BodyPos, NewParagraph, OwnLook, ParaFormat, TextFormat};
use ooxml::tree::escape;
use presentation::{GlyphInfo, TextView};
use std::fmt::Write as _;

/// Past these, what is pasted is only text.
const MAX_PARAGRAPHS: usize = 2_000;
const MAX_RUNS: usize = 10_000;
const MAX_EQUATIONS: usize = 200;

/// A paragraph of a page: its list, its side and its letters.
pub(super) struct Paragraph {
    list: Option<HtmlList>,
    align: Option<Align>,
    chunks: Vec<HtmlRun>,
}

/// What a letter says itself in CSS.
fn css(g: &GlyphInfo, own: &OwnLook) -> String {
    let mut o = String::new();
    if own.font {
        let _ = write!(o, "font-family:'{}';", escape(&g.font.replace(['\'', '"', ';'], "")));
    }
    if let Some(s) = own.size {
        let _ = write!(o, "font-size:{}pt;", (s * 10.).round() / 10.);
    }
    if own.color {
        let _ = write!(o, "color:#{:06X};", g.color & 0xFF_FFFF);
    }
    if let Some(c) = g.fill.filter(|_| own.highlight) {
        let _ = write!(o, "background-color:#{:06X};", c & 0xFF_FFFF);
    }
    o
}

/// Part of a text as a web page. `lines` has what each paragraph says, `own` what each says of its look and
/// `equations` those it has, in order.
pub(crate) fn page(t: &TextView, lines: &[String], own: &[(bool, Vec<OwnLook>)], equations: &[(BodyPos, String)], from: BodyPos, until: BodyPos) -> String {
    let mut o = String::from("<html><head><meta charset=\"utf-8\"><meta name=\"generator\" content=\"RustyOffice\"></head><body><!--StartFragment-->");
    let mut open: Vec<&str> = vec![];
    let up_to = |o: &mut String, open: &mut Vec<&str>, n: usize| {
        while open.len() > n {
            let _ = write!(o, "</{}>", open.pop().unwrap_or_default());
        }
    };
    let mut points = t.checkpoints.iter().peekable();
    let maths = |p: usize, i: usize| equations.binary_search_by(|e| (e.0.p, e.0.i).cmp(&(p, i))).ok().map(|k| equations[k].1.clone());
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
        let (aligned, looks) = own.get(p).map_or((false, &[][..]), |x| (x.0, &x.1[..]));
        match t.paragraphs.get(p).filter(|x| aligned && !x.rtl) {
            Some(x) => {
                let _ = write!(o, "<{tag} style=\"text-align:{}\">", ["left", "center", "right", "justify"][x.align as usize % 4]);
            }
            None => {
                let _ = write!(o, "<{tag}>");
            }
        }
        let first = if p == from.p { from.i } else { 0 };
        let last = if p == until.p { until.i.min(line.len()) } else { line.len() };
        let between = |a: usize, b: usize| line.get(a..b).map(|s| escape(s).replace(['\n', '\u{b}'], "<br>")).unwrap_or_default();
        let mut at = first;
        while points.next_if(|h| h.para < p).is_some() {}
        while let Some(h) = points.next_if(|h| h.para == p) {
            let (a, b) = (h.begin.max(at), h.end.min(last));
            if a >= b {
                continue;
            }
            // The space where a line breaks is not drawn.
            o += &between(at, a);
            let g = &h.letter;
            let own = looks.get(looks.partition_point(|x| x.end <= a)).filter(|x| x.begin <= a);
            let css = own.map(|x| css(g, x)).unwrap_or_default();
            if !css.is_empty() {
                let _ = write!(o, "<span style=\"{css}\">");
            }
            let tags: Vec<&str> = [(g.bold, "b"), (g.italic, "i"), (g.underline, "u"), (g.strike, "s"), (g.rise > 0, "sup"), (g.rise < 0, "sub")].iter().filter(|t| t.0).map(|t| t.1).collect();
            tags.iter().for_each(|t| o += &format!("<{t}>"));
            o += &if h.is_equation() { maths(p, h.begin).unwrap_or_else(|| escape(h.said())) } else { between(a, b) };
            tags.iter().rev().for_each(|t| o += &format!("</{t}>"));
            if !css.is_empty() {
                o += "</span>";
            }
            at = b;
        }
        if at < last {
            o += &between(at, last);
        }
        let _ = writeln!(o, "</{tag}>");
    }
    up_to(&mut o, &mut open, 0);
    document::html::maths::page(o + "<!--EndFragment--></body></html>")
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
    v.extend(r.color.map(|c| TextFormat::Color(Some(c))));
    v.extend(r.highlight.map(|c| TextFormat::Highlight(Some(c))));
    v.extend(r.font.clone().map(TextFormat::Font));
    v.extend(r.size.map(TextFormat::Size));
    v
}

/// Whether the paragraphs of a page are what the text says. The signs and numbers of a list are
/// letters in the text, with a tab, and not in the page.
fn same_text(v: &[Paragraph], text: &str, tabs: usize) -> bool {
    const SIGN: usize = 12;
    let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let all = bare(text);
    let (mut rest, mut signs) = (all.as_str(), 0);
    // Of an equation each program says what it can, or nothing: so much may be other letters.
    let mut free = 0;
    for x in v {
        if free > 0 || x.chunks.iter().any(|r| r.equation.is_some()) {
            for r in &x.chunks {
                let p = bare(&r.text);
                if r.equation.is_some() {
                    free = (free + p.len() * 8 + 64).min(4096);
                } else if !p.is_empty() {
                    let Some(r) = rest.char_indices().map(|c| c.0).take_while(|k| *k <= free).find_map(|k| rest[k..].strip_prefix(p.as_str())) else { return false };
                    (rest, free) = (r, 0);
                }
            }
            continue;
        }
        let p: String = x.chunks.iter().map(|r| bare(&r.text)).collect();
        if let Some(r) = rest.strip_prefix(p.as_str()).filter(|_| !p.is_empty()) {
            rest = r;
            continue;
        }
        if p.is_empty() {
            continue;
        }
        let near = rest.char_indices().skip(1).take(SIGN).find_map(|(k, _)| rest[k..].strip_prefix(p.as_str()));
        let Some(r) = near.filter(|_| x.list.is_some()) else { return false };
        (rest, signs) = (r, signs + 1);
    }
    // A tab of the text itself is not in the page. Some programs write one after the last cell of each row.
    rest.len() <= free && text.lines().map(|l| l.trim_end().matches('\t').count()).sum::<usize>() <= signs + tabs
}

/// The cells of a column of a spreadsheet, as paragraphs. Their background stays there, and with it the
/// letters that are only seen over it.
fn column(rows: Vec<Vec<HtmlCell>>, v: &mut Vec<Paragraph>) -> Option<()> {
    for row in rows {
        let [cell] = <[_; 1]>::try_from(row).ok()?;
        let mut p = Paragraph { list: None, align: None, chunks: vec![] };
        for r in cell.chunks {
            for (k, s) in r.text.split(PARAGRAPH).enumerate() {
                if k > 0 {
                    v.push(std::mem::replace(&mut p, Paragraph { list: None, align: None, chunks: vec![] }));
                }
                if !s.is_empty() {
                    let color = shown(r.color, cell.fill);
                    p.chunks.push(HtmlRun { text: s.into(), color, ..r.clone() });
                }
            }
        }
        v.push(p);
    }
    Some(())
}

/// The rows of a table among other text: a line for each, with tabs. How many of them.
fn lines(rows: Vec<Vec<HtmlCell>>, v: &mut Vec<Paragraph>) -> usize {
    let mut tabs = 0;
    for row in rows {
        let mut p = Paragraph { list: None, align: None, chunks: vec![] };
        for (k, cell) in row.into_iter().enumerate() {
            if k > 0 {
                p.chunks.push(HtmlRun { text: "\t".into(), ..Default::default() });
                tabs += 1;
            }
            for mut r in cell.chunks {
                r.text = r.text.replace(PARAGRAPH, " ");
                r.color = shown(r.color, cell.fill);
                p.chunks.push(r);
            }
        }
        v.push(p);
    }
    tabs
}
/// The colour of letters of a cell that is seen without its background.
fn shown(color: Option<u32>, fill: Option<u32>) -> Option<u32> {
    color.filter(|c| *c != 0 && (fill.is_none() || [16, 8, 0].iter().any(|k| c >> k & 255 <= 200)))
}

/// What the clipboard has, with its look; `keep`: with all of the look it had. Nothing if it is only text, if it is too much or if the page and
/// the text do not say the same: then the text is what goes.
pub(super) fn read_prose(text: &str, c: &mut dyn Source, keep: bool) -> Option<Vec<Paragraph>> {
    if text.trim().is_empty() || text.matches('\t').take(MAX_PARAGRAPHS + 1).count() > MAX_PARAGRAPHS || !c.has(clip::HTML) {
        return None;
    }
    let html = c.html()?;
    let blocks = clip::guarded(|| Some(read_as(&html, keep)))?;
    let (mut v, mut tabs) = (vec![], 0);
    // A table alone is for the cells there are where it goes.
    let among = blocks.iter().any(|b| matches!(b, HtmlBlock::Paragraph { chunks, .. } if chunks.iter().any(|r| !r.text.trim().is_empty())));
    for b in blocks {
        match b {
            HtmlBlock::Paragraph { title, list, align, mut chunks, .. } => {
                // The text of a shape has no styles: a heading is seen in its letters.
                chunks.iter_mut().for_each(|r| r.bold |= title.is_some());
                v.push(Paragraph { list, align, chunks });
            }
            HtmlBlock::Table(rows, _) if from_office(&html) && rows.iter().all(|r| r.len() == 1) => column(rows, &mut v)?,
            HtmlBlock::Table(..) if !among => return None,
            HtmlBlock::Table(rows, _) => tabs += lines(rows, &mut v),
        }
    }
    let plain = v.iter().all(|p| p.list.is_none() && p.align.is_none() && p.chunks.iter().all(|r| r.link.is_none() && !r.text.contains('\n') && r.equation.is_none() && formats(r).is_empty()));
    let fits = v.len() <= MAX_PARAGRAPHS && v.iter().map(|p| p.chunks.len()).sum::<usize>() <= MAX_RUNS;
    // What it had there may be more than what goes here, to choose it afterwards.
    let more = |v: &[HtmlBlock]| v.iter().any(|b| matches!(b, HtmlBlock::Paragraph { align, chunks, .. } if align.is_some() || chunks.iter().any(|r| !formats(r).is_empty())));
    let worth = !plain || !keep && clip::guarded(|| Some(read_as(&html, true))).is_some_and(|b| more(&b));
    (fits && worth && same_text(&v, text, tabs)).then_some(v)
}
/// The equations that were copied with nothing else in one of our programs. None if there are too many.
pub(super) fn only_equations(c: &mut dyn Source) -> Option<Vec<document::equations::Row>> {
    let html = c.html().filter(|h| h.contains("name=\"generator\" content=\"RustyOffice\"") && h.contains("msEquation"))?;
    let mut found = vec![];
    for b in clip::guarded(|| Some(read(&html)))? {
        let HtmlBlock::Paragraph { chunks, .. } = b else { return None };
        for r in chunks {
            match r.equation {
                Some(e) if found.len() < MAX_EQUATIONS => found.push(e.root),
                None if r.text.trim().is_empty() => {}
                _ => return None,
            }
        }
    }
    (!found.is_empty()).then_some(found)
}
/// Those paragraphs, to write them. `here`: level and list of the one with the cursor. `whole`: they begin
/// where a paragraph does; in the middle of what one said, it stays what it was. A title has no lists.
pub(super) fn to_write(v: &[Paragraph], here: (usize, u8), whole: bool, title: bool) -> Vec<NewParagraph> {
    v.iter().enumerate().map(|(k, x)| {
        let mut changes = vec![];
        if !title && (k > 0 || whole) {
            if let Some(l) = x.list {
                let kind = if l.numbered { 2 } else { 1 };
                changes.extend((here.1 != kind).then_some((ParaFormat::Bullet(kind), here)));
                changes.extend((l.level > 0).then_some((ParaFormat::Level(l.level as i32), (here.0, kind))));
            }
            changes.extend(x.align.map(|a| (ParaFormat::Align(match a { Align::Left => 0, Align::Center => 1, Align::Right => 2, _ => 3 }), here)));
        }
        NewParagraph { pieces: x.chunks.iter().map(|r| (r.text.clone(), formats(r), r.link.clone())).collect(), changes }
    }).collect()
}

/// The equations of those paragraphs, that go after `from`: where, how much they say, what they are and
/// their look. Past many, they are what they say.
pub(super) fn equations(v: &[Paragraph], from: BodyPos) -> Vec<(BodyPos, usize, document::equations::Row, Vec<TextFormat>)> {
    let mut o = vec![];
    for (k, x) in v.iter().enumerate() {
        let mut at = BodyPos { p: from.p + k, i: if k == 0 { from.i } else { 0 } };
        for r in &x.chunks {
            // As it is written: without what a text has no place for.
            let long = r.text.chars().filter(|c| matches!(c, '\t' | '\n' | '\r') || !c.is_control()).map(char::len_utf8).sum::<usize>();
            if let Some(e) = r.equation.as_ref().filter(|_| o.len() < MAX_EQUATIONS) {
                o.push((at, long, e.root.clone(), formats(r)));
            }
            at.i += long;
        }
    }
    o
}

impl App {
    /// The same into the text of a shape over the cells that is being written.
    pub(super) fn paste_in_shape_with_look(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        if self.values_only || !self.writes_in_shape() || !self.nothing_over() || self.focus.is_some() {
            return false;
        }
        // What was copied here has more than its letters.
        let Some(v) = text.filter(|s| self.own_text_copy(s).is_none()).and_then(|t| read_prose(t, c, self.keeps_look())) else { return false };
        self.on_writing(|w| {
            let here = w.lists().first().copied().unwrap_or((0, 0));
            let whole = w.range().0.i == 0;
            let maths = equations(&v, w.range().0);
            w.write_paragraphs(&to_write(&v, here, whole, false), &maths);
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::sheet_text_tests::{click, middle, sheet, types};
    use super::super::tests::Bench;
    use super::*;
    use crate::clip::{Memory, Offer, Ready, HTML};
    use impress::Op;

    fn offered(text: &str, html: &str) -> Memory {
        Memory(Some(Offer::new(text.into(), Some(Arc::new(Ready(HTML, Arc::new(html.as_bytes().to_vec())))))))
    }
    fn slides() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.make(Action::Impress(Op::TextBox));
        b
    }
    fn seen(b: &mut Bench) -> TextView {
        b.paint();
        b.app.slides().unwrap().current_text_view().unwrap().clone()
    }
    fn copied(b: &mut Bench) -> Memory {
        b.paint();
        b.app.make(Action::All);
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
        Memory(Some(Offer::new(s, b.app.take_extra())))
    }
    /// The letters that have something, and what they have.
    fn with<T: PartialEq + std::fmt::Debug>(t: &TextView, f: impl Fn(&GlyphInfo) -> T, x: T) -> String {
        t.checkpoints.iter().filter(|h| f(&h.letter) == x).map(|h| h.log.as_str()).collect()
    }

    #[test]
    fn what_was_chosen_goes_from_a_document_to_a_slide_and_back() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        types(&mut b, "Plan ");
        b.app.make(Action::Color(false, Some(0xC00000)));
        b.app.make(Action::SetSize(300));
        b.app.make(Action::Font("Liberation Serif"));
        types(&mut b, "rojo");
        let mut c = copied(&mut b);
        let html = c.html().unwrap();
        assert!(html.contains(">Plan <span style=\"font-family:'Liberation Serif';font-size:30pt;color:#C00000;\">rojo</span>"), "{html}");
        let mut b = slides();
        b.app.paste_from(&mut c);
        let t = seen(&mut b);
        assert_eq!((with(&t, |g| g.color, 0xC00000), with(&t, |g| g.size, 30.), with(&t, |g| g.font.clone(), "Liberation Serif".into())), ("rojo".into(), "rojo".into(), "rojo".into()));
        // And from the slide, whose own size and font stay there.
        let mut c = copied(&mut b);
        let html = c.html().unwrap();
        assert!(html.contains("<p>Plan <span style=\"font-family:'Liberation Serif';font-size:30pt;color:#C00000;\">rojo</span></p>"), "{html}");
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.paste_from(&mut c);
        let again = copied(&mut b).html().unwrap();
        assert!(again.contains("Plan <span style=\"font-family:'Liberation Serif';font-size:30pt;color:#C00000;\">rojo</span>"), "{again}");
    }
    /// Chrome ends each row with a tab in the text it copies: a page with a table keeps its letters.
    #[test]
    fn a_page_with_text_and_a_table_goes_into_a_slide() {
        let mut c = offered("Tarifas\nPrecios sin IVA\nPlan\tPrecio\t\nTotal\t25 €\t\nFin", "<h2>Tarifas</h2><p>Precios <b style='color:#c00000'>sin IVA</b></p><table><tr><th>Plan</th><th>Precio</th></tr><tr><td>Total</td><td>25 €</td></tr></table><p>Fin</p>");
        let mut b = slides();
        b.app.paste_from(&mut c);
        let t = seen(&mut b);
        assert_eq!(with(&t, |g| g.color, 0xC00000), "sin IVA");
        assert_eq!(with(&t, |g| g.bold, true).replace(['\t', ' '], ""), "TarifassinIVAPlanPrecio");
    }
    #[test]
    fn line_breaks_are_not_spaces() {
        let mut b = slides();
        b.app.paste_from(&mut offered("one\ntwo\nthree", "<p>one<br>two</p><p>three</p>"));
        b.paint();
        let v = b.app.slides().unwrap();
        let body = v.text.as_ref().unwrap().body;
        let i = v.current;
        assert_eq!(v.editor.as_mut().unwrap().lines_of(i, body).unwrap(), ["one\ntwo", "three"]);
        assert!(copied(&mut b).html().unwrap().contains("<p>one<br>two</p>\n<p>three</p>"));
        b.app.make(Action::Undo);
        let v = b.app.slides().unwrap();
        assert_eq!(v.editor.as_mut().unwrap().lines_of(i, body).map(|l| l.concat()).unwrap_or_default(), "");
    }
    #[test]
    fn the_grey_of_a_page_stays_there() {
        let mut b = slides();
        let grey = "color:rgb(51,51,51);font-family:Inter;font-size:30px";
        b.app.paste_from(&mut offered("Some grey text red", &format!("<p style='text-align:center'><b style='{grey}'>Some grey text </b><span style='{grey};color:#d00000'>red</span></p>")));
        let t = seen(&mut b);
        assert_eq!((with(&t, |g| g.color, 0xD00000), with(&t, |g| g.bold, true).trim().into()), ("red".to_string(), "Some grey text".to_string()));
        assert!(with(&t, |g| g.color, 0x333333).is_empty() && t.checkpoints.iter().all(|h| h.letter.size == 18.) && t.paragraphs[0].align == 0);
    }
    #[test]
    fn a_column_of_cells_keeps_its_look() {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        b.paint();
        types(&mut b, "uno");
        b.key(Key::Enter, false);
        types(&mut b, "dos");
        b.key(Key::Enter, false);
        b.app.make(Action::All);
        b.app.make(Action::Color(false, Some(0xC00000)));
        b.app.make(Action::SetSize(200));
        let mut c = copied(&mut b);
        let mut b = slides();
        b.app.paste_from(&mut c);
        let t = seen(&mut b);
        assert_eq!(t.paragraphs.len(), 2);
        assert!(t.checkpoints.iter().all(|h| h.letter.color == 0xC00000 && h.letter.size == 20.), "{:?}", c.html());
    }
    /// The columns of a sheet, copied here, have in a text the margins of the cells besides their width.
    #[test]
    fn dates_of_a_sheet_are_whole_in_a_text() {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        b.paint();
        for t in ["03/02/2026", "14/02/2026"] {
            types(&mut b, t);
            b.key(Key::Right, false);
            types(&mut b, "12");
            b.key(Key::Enter, false);
            b.key(Key::Home, false);
        }
        let mut c = copied(&mut b);
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.paste_from(&mut c);
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let (grid, dates) = v.with_editor(|e| {
            let t = e.doc.sections[0].blocks.iter().find_map(|b| if let document::Block::Table(t) = b { Some(t) } else { None }).unwrap();
            (t.grid.clone(), t.rows.len())
        }).unwrap();
        assert!(dates == 2 && grid.len() == 2 && grid[0] - 10.8 > 58., "{grid:?} {:?}", c.html());
    }
    #[test]
    fn lists_and_sides_go_into_a_shape_of_a_sheet() {
        let mut b = sheet(&[""]);
        let at = middle(&mut b, 0);
        click(&mut b, at, 2);
        let html = "<meta name=generator content=\"LibreOffice\"><!--StartFragment--><p align=center>Title</p><ul><li>one</li><ul><li><font color=\"#0000c0\">two</font></li></ul></ul><ol><li>three<br>more</li></ol><!--EndFragment-->";
        b.app.paste_from(&mut offered("Title\none\ntwo\nthree\nmore", html));
        b.paint();
        let v = b.app.sheet_view().unwrap();
        let w = v.writing.as_ref().unwrap();
        let body = w.body().to_node();
        assert_eq!(::spreadsheet::shape_text::lists(&body).collect::<Vec<_>>(), [(0, 0), (0, 1), (1, 1), (0, 2)]);
        assert!(w.said().contains("algn=\"ctr\"") && w.said().contains("0000C0") && w.says(3) == "three\nmore", "{}", w.said());
        // One step.
        b.app.make(Action::Undo);
        assert_eq!(b.app.sheet_view().unwrap().writing.as_ref().unwrap().says(0), "");
    }
    /// Text of a web page in a slide: its emphasis, or all of the look it had if it is asked for.
    #[test]
    fn a_page_as_here_or_as_it_was() {
        use crate::ui::paste_look::Look;
        let html = "<style>.lead{font-family:Georgia;font-size:20pt;color:#333333;text-align:center} td{color:#0000c0}</style><h2>Title</h2><p class=lead>Some <b>bold</b> and <a href='https://example.org/'>link</a></p><ul><li>item</li></ul><table><tr><th>A</th><td>B</td></tr><tr><td>x</td><td>3</td></tr></table>";
        let text = "Title\nSome bold and link\nitem\nA\tB\nx\t3";
        for new in [App::new_presentation as fn(&mut App), App::new_drawing] {
            let mut b = Bench::new();
            new(&mut b.app);
            b.app.prepare_slides().unwrap();
            b.app.paste_from(&mut offered(text, html));
            let t = seen(&mut b);
            let own = t.checkpoints.iter().find(|h| h.log.contains("item")).map(|h| (h.letter.font.clone(), h.letter.size, h.letter.color)).unwrap();
            assert_eq!(t.paragraphs.iter().map(|p| (p.bullet, p.align)).collect::<Vec<_>>(), [(0, 0), (0, 0), (1, 0), (0, 0), (0, 0)]);
            assert_eq!(with(&t, |g| g.bold, true), "TitleboldA");
            assert!(!with(&t, |g| g.font.clone(), own.0.clone()).is_empty() && with(&t, |g| g.font.clone(), "Georgia".into()).is_empty() && with(&t, |g| g.size, own.1).contains("Some"));
            // Chosen afterwards, instead of what was pasted.
            assert!(b.app.paste_again(Look::Source).is_some());
            b.app.paste_from(&mut offered(text, html));
            let t = seen(&mut b);
            assert!(with(&t, |g| g.font.clone(), "Georgia".into()).contains("Some") && with(&t, |g| g.size, 20.).contains("bold"));
            assert_eq!((with(&t, |g| g.color, 0x333333).contains("Some"), t.paragraphs[1].align, t.paragraphs.len()), (true, 1, 5));
            // Asked for before pasting.
            b.app.make(Action::Undo);
            b.app.pasting.how = Some(Look::Source);
            b.app.paste_from(&mut offered(text, html));
            assert!(with(&seen(&mut b), |g| g.size, 20.).contains("bold"));
        }
    }
    /// Nothing of it goes as it is, but it had a look: it can still be asked for.
    #[test]
    fn a_page_that_only_had_its_letters() {
        use crate::ui::paste_look::Look;
        let mut b = slides();
        let html = "<p style='font-family:Georgia;font-size:20pt'>plain</p>";
        b.app.paste_from(&mut offered("plain", html));
        assert!(with(&seen(&mut b), |g| g.size, 20.).is_empty());
        assert!(b.app.paste_again(Look::Source).is_some());
        b.app.paste_from(&mut offered("plain", html));
        assert_eq!(with(&seen(&mut b), |g| g.size, 20.), "plain");
    }
}
