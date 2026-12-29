//! Simple outputs of the document: plain text and HTML. Changes are shown as accepted.
use crate::ruby::Ruby;
use crate::carried::{self, Lost, Piece};
use crate::*;

fn deleted(t: &Run) -> bool {
    t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}
/// What a field shows now, in the language of its text.
pub(crate) fn field(c: &fields::Field, t: &Run, data: &fields::FieldData) -> String {
    c.value(data, &lang::name(t.prop.lang).unwrap_or_else(ooxml::text_language))
}
/// Writes the document as text, and takes note of what is left out.
struct Texts<'a> {
    d: &'a Document,
    lost: Lost,
    depth: usize,
}
impl Texts<'_> {
    /// A paragraph without its deleted text, and the text of its boxes and shapes, that goes after it.
    fn paragraph(&mut self, p: &Paragraph) -> (String, String) {
        let (mut s, mut after) = (String::new(), String::new());
        for t in p.chunks.iter().filter(|t| !deleted(t)) {
            match &t.content {
                RunContent::Text(x) => s.push_str(x),
                RunContent::Tab => s.push('\t'),
                RunContent::LineBreak => s.push('\n'),
                RunContent::Field(c) => s.push_str(&field(c, t, &self.d.field_data)),
                RunContent::Note(n) => s.push_str(self.d.notes.get(*n).map_or("", |n| &n.mark)),
                RunContent::Equation(e) => {
                    self.lost.equations = true;
                    s.push_str(&e.text());
                }
                RunContent::Object(o) => {
                    let c = carried::of(o);
                    self.lost.shapes |= c.drawn;
                    s.push_str(&carried::described(&o.alt));
                    for x in &c.pieces {
                        match x {
                            Piece::Picture(_) => self.lost.images = true,
                            Piece::Words(x) => {
                                after.push_str(x);
                                after.push('\n');
                            }
                            Piece::Text(b) if self.depth < carried::MAX_DEPTH => {
                                self.depth += 1;
                                self.blocks(b, &mut after);
                                self.depth -= 1;
                            }
                            Piece::Text(_) => {}
                        }
                    }
                }
                _ => {}
            }
        }
        (s, after)
    }
    fn blocks(&mut self, v: &[Block], o: &mut String) {
        for b in v.iter().filter(|b| !b.is_deleted()) {
            match b {
                Block::Paragraph(p) => {
                    let mark = p.list_mark();
                    if let Some(m) = mark {
                        o.push_str(m.text.trim());
                        o.push(' ');
                    }
                    let (s, after) = self.paragraph(p);
                    // One that only holds a shape leaves no empty line.
                    if !s.is_empty() || after.is_empty() || mark.is_some() {
                        o.push_str(&s);
                        o.push('\n');
                    }
                    o.push_str(&after);
                }
                Block::Table(t) => {
                    for f in t.rows.iter().filter(|f| !f.deleted) {
                        let cells: Vec<String> = f.cells.iter().map(|c| {
                            let mut s = String::new();
                            self.blocks(&c.blocks, &mut s);
                            s.trim_end().replace('\n', " ")
                        }).collect();
                        o.push_str(&cells.join("\t"));
                        o.push('\n');
                    }
                }
            }
        }
    }
}
/// The document as text: one paragraph per line, cells separated by tabs and the notes at the end.
pub fn plain_text(d: &Document) -> String {
    text(d).0
}
/// The same, and what is lost.
pub fn text(d: &Document) -> (String, Vec<String>) {
    let joined = crate::typography::without_drop_caps(d);
    let d = joined.as_ref().unwrap_or(d);
    let mut w = Texts { d, lost: Lost::default(), depth: 0 };
    let mut o = String::new();
    for s in &d.sections {
        w.blocks(&s.blocks, &mut o);
    }
    if !d.notes.is_empty() {
        o.push('\n');
        for n in &d.notes {
            let mut s = String::new();
            w.blocks(&n.blocks, &mut s);
            o.push_str(s.trim_end());
            o.push('\n');
        }
    }
    (o, losses(d, w.lost))
}
/// With what no page nor text has a place for.
fn losses(d: &Document, mut lost: Lost) -> Vec<String> {
    lost.layout = d.sections.iter().any(|s| s.headers.iter().chain(&s.footers).flatten().any(|b| b.iter().any(carried::has_content)));
    lost.layout |= d.sections.iter().any(|s| s.columns > 1);
    all_paragraphs(d, &mut |p| lost.layout |= p.chunks.iter().any(|c| matches!(c.content, RunContent::PageBreak | RunContent::ColumnBreak | RunContent::PageNum | RunContent::PageCount)));
    lost.notes = !d.comments.is_empty() || !d.notes.is_empty();
    lost.warnings(false, d.has_hidden_sections())
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '&' => o.push_str("&amp;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c if c.is_control() && !matches!(c, '\n' | '\t') => {}
            c => o.push(c),
        }
    }
    o
}
/// Links that can be put on a page: web, email or a place in the same document.
fn is_safe_link(d: &str) -> bool {
    let l = d.trim().to_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:") || l.starts_with('#')
}

/// What the paragraphs show from the rest of the document. Alone, a date is still that of today.
#[derive(Default)]
struct Whole<'a> {
    data: fields::FieldData,
    notes: &'a [Note],
    /// Pictures go inside, in what room there is for them. Without it, their description.
    room: Option<carried::Room>,
    /// Image maps so far: each has a name.
    maps: usize,
    lost: Lost,
    depth: usize,
    in_cell: bool,
    /// Those of the document it comes from: with them, it says what letters are not like that.
    usual: Option<&'a crate::UsualLetters>,
    /// The letters of a document that is a page of its own, that says them in its rules and in the letters that are
    /// not as those, and what the headings of each level have.
    page: Option<&'a crate::UsualLetters>,
    levels: [Option<&'a crate::PropC>; 6],
}
impl Whole<'_> {
    /// What an object leaves in the line; the text it has inside goes to `after`.
    fn object(&mut self, o: &Object, after: &mut String) -> String {
        let mut s = String::new();
        let c = carried::of(o);
        self.lost.shapes |= c.drawn;
        let mut alt = Some(o.alt.as_str()).filter(|a| !a.trim().is_empty());
        for p in &c.pieces {
            match p {
                Piece::Picture(p) => match self.room.as_mut().and_then(|r| r.tag(p, alt.unwrap_or(""))) {
                    Some(tag) => {
                        self.lost.touched |= c.touched;
                        s.push_str(&carried::mapped(tag, o, &c, &mut self.maps));
                        alt = None;
                    }
                    None => self.lost.images = true,
                },
                Piece::Words(x) => after.push_str(&format!("<p>{}</p>\n", escape(x).replace('\n', "<br>"))),
                Piece::Text(b) if self.depth < carried::MAX_DEPTH => {
                    self.depth += 1;
                    blocks_html(b, self, after);
                    self.depth -= 1;
                }
                Piece::Text(_) => {}
            }
        }
        if let Some(a) = alt {
            s.push_str(&escape(&carried::described(a)));
        }
        s
    }
}
/// A paragraph with the format of its letters and links; the text of its boxes goes to `after`.
fn paragraph_html(p: &Paragraph, w: &mut Whole, after: &mut String) -> String {
    let mut o = String::new();
    let mut link: Option<&str> = None;
    let (mut ruby, mut ends) = (None, String::new());
    let usual = w.page.map(|u| {
        let of = u.of(&p.prop);
        let level = p.prop.outline.filter(|n| *n < 6);
        level.map_or(of, |n| w.levels[n as usize].get_or_insert(of))
    });
    for t in p.chunks.iter().filter(|t| !deleted(t)) {
        let x = match &t.content {
            RunContent::Text(x) => escape(x),
            RunContent::Tab => "&#9;".into(),
            RunContent::LineBreak => "<br>".into(),
            RunContent::Field(c) => escape(&field(c, t, &w.data)),
            RunContent::Note(n) => match w.notes.get(*n) {
                Some(n) if !n.mark.is_empty() => format!("<sup>{}</sup>", escape(&n.mark)),
                _ => continue,
            },
            RunContent::Equation(e) => {
                w.lost.equations = true;
                // What is copied goes to a program that may know it.
                match w.usual {
                    Some(_) => crate::html::maths::write(e),
                    None => escape(&e.text()),
                }
            }
            RunContent::Object(o) => w.object(o, after),
            _ => continue,
        };
        let mut e = t.prop.link.as_deref().filter(|d| is_safe_link(d));
        let goes_on = Ruby::same(ruby, t.prop.ruby.as_ref());
        if !goes_on {
            o.push_str(&std::mem::take(&mut ends));
        } else if ruby.is_some() {
            e = link;
        }
        if e != link {
            if link.is_some() {
                o.push_str("</a>");
            }
            if let Some(d) = e {
                o.push_str(&format!("<a href=\"{}\">", escape(d)));
            }
            link = e;
        }
        if let Some(r) = t.prop.ruby.as_ref().filter(|_| !goes_on) {
            let (begin, end) = r.html(t.prop.size);
            o.push_str(&begin);
            ends = end;
        }
        ruby = t.prop.ruby.as_ref();
        let note = matches!(t.content, RunContent::Note(_));
        let mut opener = String::new();
        let mut closes = String::new();
        for (on, style) in [(t.prop.overline.is_some(), "text-decoration:overline"), (t.prop.caps, "text-transform:uppercase"), (t.prop.small_caps, "font-variant:small-caps"), (t.prop.fx.emphasis != crate::Emphasis::None, t.prop.fx.emphasis.css())] {
            if on {
                opener.push_str(&format!("<span style=\"{style}\">"));
                closes.push_str("</span>");
            }
        }
        // White on the dark background of its cell; elsewhere the page has its own.
        if let Some(c) = t.prop.color.filter(|_| w.in_cell && e.is_none() && usual.is_none()) {
            opener.push_str(&format!("<span style=\"color:#{:06X}\">", c & 0xFF_FFFF));
            closes.push_str("</span>");
        }
        if let Some(u) = usual.or(w.usual.filter(|_| !w.in_cell).map(|u| u.of(&p.prop))).filter(|_| !note) {
            let mut css = own_look(&t.prop, u, e.is_some(), usual.is_some());
            if usual.is_some() {
                // A page has nothing else that says what its headings are.
                css += if u.bold && !t.prop.bold && p.prop.outline.is_some_and(|n| n < 6) { "font-weight:normal;" } else { "" };
            }
            if !css.is_empty() {
                opener.push_str(&format!("<span style=\"{css}\">"));
                closes.push_str("</span>");
            }
        }
        for (on, et) in [(t.prop.bold, "b"), (t.prop.italic, "i"), (t.prop.underline.is_some() && e.is_none(), "u"), (t.prop.strike || t.prop.double_strike, "s"), (t.prop.position > 0 && !note, "sup"), (t.prop.position < 0, "sub")] {
            if on {
                opener.push_str(&format!("<{et}>"));
                closes.insert_str(0, &format!("</{et}>"));
            }
        }
        o.push_str(&opener);
        o.push_str(&x);
        o.push_str(&closes);
    }
    o.push_str(&ends);
    if link.is_some() {
        o.push_str("</a>");
    }
    o
}
/// The font, size and colours of some letters that are not the usual ones, in CSS. `page`: over the rules of
/// one, that say the usual ones, black is said too if those are not.
fn own_look(c: &crate::PropC, usual: &crate::PropC, link: bool, page: bool) -> String {
    let mut o = String::new();
    if c.font != usual.font {
        o += &format!("font-family:'{}';", escape(&c.font.replace(['\'', '"', ';'], "")));
    }
    if c.size != usual.size {
        o += &format!("font-size:{}pt;", (c.size * 10.).round() / 10.);
    }
    let own = if page { Some(c.color.unwrap_or(0)).filter(|k| *k != usual.color.unwrap_or(0)) } else { c.color.filter(|k| Some(*k) != usual.color) };
    if let Some(k) = own.filter(|_| !link) {
        o += &format!("color:#{:06X};", k & 0xFF_FFFF);
    }
    if let Some(k) = c.background.filter(|k| Some(*k) != usual.background) {
        o += &format!("background-color:#{:06X};", k & 0xFF_FFFF);
    }
    o
}
/// How a paragraph is aligned and what is behind it.
fn align(p: &Paragraph) -> String {
    let mut o = match p.prop.align {
        Align::Center => "text-align:center".to_string(),
        Align::Right if p.prop.rtl => "text-align:left".into(),
        Align::Right => "text-align:right".into(),
        Align::Justified | Align::JustifiedAll | Align::JustifiedCenter => "text-align:justify".into(),
        Align::Left => String::new(),
    };
    if let Some(c) = p.prop.background {
        let next = if o.is_empty() { "" } else { ";" };
        o += &format!("{next}background-color:#{:06X}", c & 0xFF_FFFF);
        if let Some(g) = &p.prop.gradient {
            o += &format!(";background-image:{}", g.css());
        }
    }
    let dir = if p.prop.rtl { " dir=\"rtl\"" } else { "" };
    if o.is_empty() { dir.into() } else { format!("{dir} style=\"{o}\"") }
}
/// Levels of a list inside of another in HTML.
const LIST_LEVELS: usize = 9;
/// The lists open where the text goes, from the outside in, with one of their items open.
#[derive(Default)]
struct Lists(Vec<bool>);
impl Lists {
    /// Leaves `depth` of them.
    fn close(&mut self, depth: usize, o: &mut String) {
        while self.0.len() > depth {
            o.push_str(if self.0.pop() == Some(true) { "</li>\n</ol>\n" } else { "</li>\n</ul>\n" });
        }
    }
    /// Starts an item of a level, counted from 0.
    fn item(&mut self, m: &Mark, level: usize, align: &str, o: &mut String) {
        let numbered = m.text.chars().any(char::is_alphanumeric);
        let own = m.text.get(m.number.0 as usize..m.number.1 as usize).unwrap_or("");
        // One that skips levels goes in the next one there is.
        let depth = (level.min(LIST_LEVELS - 1) + 1).min(self.0.len() + 1);
        self.close(depth, o);
        let first = matches!(own, "1" | "a" | "A" | "i" | "I");
        if self.0.len() == depth && (self.0.last() != Some(&numbered) || numbered && first) {
            self.close(depth - 1, o);
        }
        if self.0.len() == depth {
            o.push_str("</li>\n");
        } else {
            let how = match own {
                _ if !numbered => String::new(),
                "a" | "A" | "i" | "I" => format!(" type=\"{own}\""),
                n => n.parse::<u32>().ok().filter(|n| *n != 1).map_or(String::new(), |n| format!(" start=\"{n}\"")),
            };
            o.push_str(&if numbered { format!("<ol{how}>\n") } else { "<ul>\n".into() });
            self.0.push(numbered);
        }
        o.push_str(&format!("<li{align}>"));
    }
}
/// Blocks in HTML: headings, lists, paragraphs and tables.
pub fn html_blocks(v: &[Block], o: &mut String) {
    blocks_html(v, &mut Whole::default(), o);
}
/// The same of what is copied, with the look of the letters that somebody chose.
pub fn copied_html(v: &[Block], usual: &crate::UsualLetters, o: &mut String) {
    blocks_html(v, &mut Whole { usual: Some(usual), ..Default::default() }, o);
}
fn blocks_html(v: &[Block], w: &mut Whole, o: &mut String) {
    let mut lists = Lists::default();
    for b in v.iter().filter(|b| !b.is_deleted()) {
        // A numbered heading is a heading, with its number in it.
        let item = if let Block::Paragraph(p) = b { p.prop.num.zip(p.list_mark()).filter(|_| p.prop.outline.is_none()) } else { None };
        match b {
            Block::Paragraph(p) if crate::unsaid::is_rule(p) => {
                lists.close(0, o);
                o.push_str("<hr>\n");
            }
            Block::Paragraph(p) => {
                let mut after = String::new();
                let x = paragraph_html(p, w, &mut after);
                // One that only holds a shape leaves no empty line.
                let alone = x.is_empty() && !after.is_empty();
                let x = if x.is_empty() { "<br>".into() } else { x };
                if let Some(((_, level), m)) = item {
                    lists.item(m, level, &align(p), o);
                    o.push_str(&x);
                    if !after.is_empty() {
                        o.push('\n');
                        o.push_str(after.trim_end());
                    }
                    continue;
                }
                lists.close(0, o);
                if alone {
                    o.push_str(&after);
                    continue;
                }
                let et = p.prop.outline.filter(|n| *n < 6).map_or("p".to_string(), |n| format!("h{}", n + 1));
                let number = p.list_mark().map_or(String::new(), |m| escape(m.text.trim()) + " ");
                o.push_str(&format!("<{et}{}>{number}{x}</{et}>\n", align(p)));
                o.push_str(&after);
            }
            Block::Table(t) => {
                lists.close(0, o);
                table_html(t, w, o);
            }
        }
    }
    lists.close(0, o);
}
/// A table with its merged cells and cell colours.
fn table_html(t: &Table, w: &mut Whole, o: &mut String) {
    // Grid column where each cell starts, to find the cells a vertical merge covers below.
    let rows: Vec<&Row> = t.rows.iter().filter(|f| !f.deleted).collect();
    let starts: Vec<Vec<usize>> = rows.iter().map(|f| f.cells.iter().scan(f.before, |k, c| {
        let s = *k;
        *k += c.columns.max(1);
        Some(s)
    }).collect()).collect();
    let continues = |r: usize, col: usize| rows.get(r).and_then(|f| starts[r].iter().position(|s| *s == col).map(|i| f.cells[i].union == UnionV::Continue)).unwrap_or(false);
    // Its columns; the text of each cell says its own way.
    let rtl = rows.iter().any(|r| r.rtl);
    let place = t.float.as_ref().map_or(String::new(), |f| format!(";{}", f.css(t.grid.iter().sum())));
    o.push_str(&format!("<table{} border=\"1\" cellspacing=\"0\" cellpadding=\"4\" style=\"border-collapse:collapse{place}\">\n", if rtl { " dir=\"rtl\"" } else { "" }));
    for (r, f) in rows.iter().enumerate() {
        o.push_str("<tr>");
        for (i, c) in f.cells.iter().enumerate() {
            if c.union == UnionV::Continue {
                continue;
            }
            let mut a = String::new();
            if c.union == UnionV::Start {
                let n = 1 + (r + 1..rows.len()).take_while(|k| continues(*k, starts[r][i])).count();
                if n > 1 {
                    a += &format!(" rowspan=\"{n}\"");
                }
            }
            if c.columns > 1 {
                a += &format!(" colspan=\"{}\"", c.columns);
            }
            if let Some(b) = c.background {
                a += &format!(" style=\"background:#{:06X}\"", b & 0xFFFFFF);
            }
            let mut s = String::new();
            let was = std::mem::replace(&mut w.in_cell, true);
            blocks_html(&c.blocks, w, &mut s);
            w.in_cell = was;
            o.push_str(&format!("<td{}{a}>{}</td>", if rtl { " dir=\"ltr\"" } else { "" }, s.trim_end()));
        }
        o.push_str("</tr>\n");
    }
    o.push_str("</table>\n");
}
/// Simple HTML page with the document, for messages and the clipboard: of its pictures, their
/// description.
pub fn html(d: &Document, title: &str) -> String {
    whole(d, title, None).0
}
/// The page as a file of its own, with the pictures inside, and what is lost.
pub fn page(d: &Document, title: &str) -> (String, Vec<String>) {
    let joined = crate::typography::without_drop_caps(d);
    let d = joined.as_ref().unwrap_or(d);
    let (o, mut lost) = whole(d, title, Some(Default::default()));
    lost.looks = crate::unsaid::by_an_export(d);
    (o, losses(d, lost))
}
fn whole(d: &Document, title: &str, room: Option<carried::Room>) -> (String, Lost) {
    let mut o = String::new();
    // A page that takes its pictures with it takes its letters too; a message has those of who reads it.
    let page = room.is_some().then_some(&*d.usual);
    let mut w = Whole { data: d.field_data.clone(), notes: &d.notes, room, page, ..Default::default() };
    for s in &d.sections {
        blocks_html(&s.blocks, &mut w, &mut o);
    }
    if !d.notes.is_empty() {
        o.push_str("<hr>\n");
        for n in &d.notes {
            blocks_html(&n.blocks, &mut w, &mut o);
        }
    }
    let fonts = page.map_or("body{font-family:sans-serif}".into(), |u| {
        let mut o = format!("body,p,li,td{{{}}}", rule(&u.text, false));
        for (n, c) in w.levels.iter().enumerate() {
            if let Some(c) = c {
                o += &format!("h{}{{{}}}", n + 1, rule(c, true));
            }
        }
        o
    });
    let head = format!("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>body{{max-width:46em;margin:2em auto;line-height:1.4}}{fonts}table{{border-collapse:collapse}}img{{max-width:100%;height:auto}}</style>\n</head>\n<body>\n", escape(title));
    (head + &o + "</body>\n</html>\n", w.lost)
}
/// What the letters of the text or of a heading are, for the rules of a page.
fn rule(c: &crate::PropC, heading: bool) -> String {
    let mut o = format!("font-family:'{}',sans-serif;font-size:{}pt", c.font.replace(['\'', '"', ';', '\\', '<', '{', '}'], ""), (c.size * 10.).round() / 10.);
    if let Some(k) = c.color {
        o += &format!(";color:#{:06X}", k & 0xFF_FFFF);
    }
    if heading && !c.bold {
        o += ";font-weight:normal";
    }
    o
}
