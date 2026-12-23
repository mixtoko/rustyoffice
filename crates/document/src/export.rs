//! Simple outputs of the document: plain text and HTML. Changes are shown as accepted.
use crate::*;

fn deleted(t: &Run) -> bool {
    t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}
/// What a field shows now, in the language of its text.
fn field(c: &fields::Field, t: &Run, data: &fields::FieldData) -> String {
    c.value(data, &lang::name(t.prop.lang).unwrap_or_else(ooxml::text_language))
}
/// Text of a paragraph, without deleted text.
fn text_of(p: &Paragraph, d: &Document) -> String {
    let mut s = String::new();
    for t in p.chunks.iter().filter(|t| !deleted(t)) {
        match &t.content {
            RunContent::Text(x) => s.push_str(x),
            RunContent::Tab => s.push('\t'),
            RunContent::LineBreak => s.push('\n'),
            RunContent::Field(c) => s.push_str(&field(c, t, &d.field_data)),
            RunContent::Note(n) => s.push_str(d.notes.get(*n).map_or("", |n| &n.mark)),
            _ => {}
        }
    }
    s
}

/// The document as text: one paragraph per line, cells separated by tabs and the notes at the end.
pub fn plain_text(d: &Document) -> String {
    fn blocks(v: &[Block], d: &Document, o: &mut String) {
        for b in v.iter().filter(|b| !b.is_deleted()) {
            match b {
                Block::Paragraph(p) => {
                    if let Some(m) = p.mark.as_ref().filter(|_| p.prop.num.is_some()) {
                        o.push_str(m.text.trim());
                        o.push(' ');
                    }
                    o.push_str(&text_of(p, d));
                    o.push('\n');
                }
                Block::Table(t) => {
                    for f in t.rows.iter().filter(|f| !f.deleted) {
                        let cells: Vec<String> = f.cells.iter().map(|c| {
                            let mut s = String::new();
                            blocks(&c.blocks, d, &mut s);
                            s.trim_end().replace('\n', " ")
                        }).collect();
                        o.push_str(&cells.join("\t"));
                        o.push('\n');
                    }
                }
            }
        }
    }
    let mut o = String::new();
    for s in &d.sections {
        blocks(&s.blocks, d, &mut o);
    }
    if !d.notes.is_empty() {
        o.push('\n');
        for n in &d.notes {
            let mut s = String::new();
            blocks(&n.blocks, d, &mut s);
            o.push_str(s.trim_end());
            o.push('\n');
        }
    }
    o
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
}
/// A paragraph with bold, italic, underline, overline, strikethrough and links.
fn paragraph_html(p: &Paragraph, w: &Whole) -> String {
    let mut o = String::new();
    let mut link: Option<&str> = None;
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
            _ => continue,
        };
        let e = t.prop.link.as_deref().filter(|d| is_safe_link(d));
        if e != link {
            if link.is_some() {
                o.push_str("</a>");
            }
            if let Some(d) = e {
                o.push_str(&format!("<a href=\"{}\">", escape(d)));
            }
            link = e;
        }
        let mut opener = String::new();
        let mut closes = String::new();
        for (on, style) in [(t.prop.overline.is_some(), "text-decoration:overline"), (t.prop.caps, "text-transform:uppercase"), (t.prop.small_caps, "font-variant:small-caps")] {
            if on {
                opener.push_str(&format!("<span style=\"{style}\">"));
                closes.push_str("</span>");
            }
        }
        for (on, et) in [(t.prop.bold, "b"), (t.prop.italic, "i"), (t.prop.underline.is_some() && e.is_none(), "u"), (t.prop.strike, "s")] {
            if on {
                opener.push_str(&format!("<{et}>"));
                closes.insert_str(0, &format!("</{et}>"));
            }
        }
        o.push_str(&opener);
        o.push_str(&x);
        o.push_str(&closes);
    }
    if link.is_some() {
        o.push_str("</a>");
    }
    o
}
fn align(p: &Paragraph) -> &'static str {
    match p.prop.align {
        Align::Center => " style=\"text-align:center\"",
        Align::Right => " style=\"text-align:right\"",
        Align::Justified => " style=\"text-align:justify\"",
        Align::Left => "",
    }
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
    blocks_html(v, &Whole::default(), o);
}
fn blocks_html(v: &[Block], w: &Whole, o: &mut String) {
    let mut lists = Lists::default();
    for b in v.iter().filter(|b| !b.is_deleted()) {
        let item = if let Block::Paragraph(p) = b { p.prop.num.zip(p.mark.as_ref()) } else { None };
        match b {
            Block::Paragraph(p) => {
                let x = paragraph_html(p, w);
                let x = if x.is_empty() { "<br>".into() } else { x };
                if let Some(((_, level), m)) = item {
                    lists.item(m, level, align(p), o);
                    o.push_str(&x);
                    continue;
                }
                lists.close(0, o);
                let et = p.prop.outline.filter(|n| *n < 6).map_or("p".to_string(), |n| format!("h{}", n + 1));
                o.push_str(&format!("<{et}{}>{x}</{et}>\n", align(p)));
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
fn table_html(t: &Table, w: &Whole, o: &mut String) {
    // Grid column where each cell starts, to find the cells a vertical merge covers below.
    let rows: Vec<&Row> = t.rows.iter().filter(|f| !f.deleted).collect();
    let starts: Vec<Vec<usize>> = rows.iter().map(|f| f.cells.iter().scan(f.before, |k, c| {
        let s = *k;
        *k += c.columns.max(1);
        Some(s)
    }).collect()).collect();
    let continues = |r: usize, col: usize| rows.get(r).and_then(|f| starts[r].iter().position(|s| *s == col).map(|i| f.cells[i].union == UnionV::Continue)).unwrap_or(false);
    o.push_str("<table border=\"1\" cellspacing=\"0\" cellpadding=\"4\" style=\"border-collapse:collapse\">\n");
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
            blocks_html(&c.blocks, w, &mut s);
            o.push_str(&format!("<td{a}>{}</td>", s.trim_end()));
        }
        o.push_str("</tr>\n");
    }
    o.push_str("</table>\n");
}
/// Simple HTML page with the document.
pub fn html(d: &Document, title: &str) -> String {
    let mut o = format!("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>body{{max-width:46em;margin:2em auto;font-family:sans-serif;line-height:1.4}}table{{border-collapse:collapse}}</style>\n</head>\n<body>\n", escape(title));
    let w = Whole { data: d.field_data.clone(), notes: &d.notes };
    for s in &d.sections {
        blocks_html(&s.blocks, &w, &mut o);
    }
    if !d.notes.is_empty() {
        o.push_str("<hr>\n");
        for n in &d.notes {
            blocks_html(&n.blocks, &w, &mut o);
        }
    }
    o.push_str("</body>\n</html>\n");
    o
}
