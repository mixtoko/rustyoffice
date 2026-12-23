//! Simple outputs of the document: plain text and HTML. Changes are shown as accepted.
use crate::*;

fn deleted(t: &Run) -> bool {
    t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}
/// Text of a paragraph between two positions of `logical`, without deleted text.
fn text_of(p: &Paragraph, from: usize, until: usize) -> String {
    let mut s = String::new();
    let mut q = 0;
    for t in &p.chunks {
        let end = q + t.content.len();
        let (a, b) = (from.max(q), until.min(end));
        if a < b && !deleted(t) {
            match &t.content {
                RunContent::Text(x) => s.push_str(x.get(a - q..b - q).unwrap_or("")),
                RunContent::Tab => s.push('\t'),
                RunContent::LineBreak => s.push('\n'),
                _ => {}
            }
        }
        q = end;
    }
    s
}

/// The document as text: one paragraph per line, cells separated by tabs and the notes at the end.
pub fn plain_text(d: &Document) -> String {
    fn blocks(v: &[Block], o: &mut String) {
        for b in v.iter().filter(|b| !b.is_deleted()) {
            match b {
                Block::Paragraph(p) => {
                    if let Some(m) = p.mark.as_ref().filter(|_| p.prop.num.is_some()) {
                        o.push_str(m.text.trim());
                        o.push(' ');
                    }
                    o.push_str(&text_of(p, 0, usize::MAX));
                    o.push('\n');
                }
                Block::Table(t) => {
                    for f in t.rows.iter().filter(|f| !f.deleted) {
                        let cells: Vec<String> = f.cells.iter().map(|c| {
                            let mut s = String::new();
                            blocks(&c.blocks, &mut s);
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
        blocks(&s.blocks, &mut o);
    }
    if !d.notes.is_empty() {
        o.push('\n');
        for n in &d.notes {
            let mut s = String::new();
            blocks(&n.blocks, &mut s);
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

/// A paragraph between two positions, with bold, italic, underline, overline, strikethrough and links.
pub fn paragraph_html(p: &Paragraph, from: usize, until: usize) -> String {
    let mut o = String::new();
    let mut q = 0;
    let mut link: Option<&str> = None;
    for t in &p.chunks {
        let end = q + t.content.len();
        let (a, b) = (from.max(q), until.min(end));
        q = end;
        if a >= b || deleted(t) {
            continue;
        }
        let x = match &t.content {
            RunContent::Text(x) => escape(x.get(a - (end - t.content.len())..b - (end - t.content.len())).unwrap_or("")),
            RunContent::Tab => "&#9;".into(),
            RunContent::LineBreak => "<br>".into(),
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
        if t.prop.overline.is_some() {
            opener.push_str("<span style=\"text-decoration:overline\">");
            closes.push_str("</span>");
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
/// Blocks in HTML: headings, lists, paragraphs and tables.
pub fn html_blocks(v: &[Block], o: &mut String) {
    let mut list: Option<bool> = None;
    for b in v.iter().filter(|b| !b.is_deleted()) {
        let numbered = match b {
            Block::Paragraph(p) if p.prop.num.is_some() => p.mark.as_ref().map(|m| m.text.chars().any(char::is_alphanumeric)),
            _ => None,
        };
        if list != numbered {
            if let Some(n) = list {
                o.push_str(if n { "</ol>\n" } else { "</ul>\n" });
            }
            if let Some(n) = numbered {
                o.push_str(if n { "<ol>\n" } else { "<ul>\n" });
            }
            list = numbered;
        }
        match b {
            Block::Paragraph(p) => {
                let x = paragraph_html(p, 0, usize::MAX);
                let et = match (numbered, p.prop.outline) {
                    (Some(_), _) => "li".to_string(),
                    (_, Some(n)) if n < 6 => format!("h{}", n + 1),
                    _ => "p".to_string(),
                };
                o.push_str(&format!("<{et}{}>{}</{et}>\n", align(p), if x.is_empty() { "<br>".into() } else { x }));
            }
            Block::Table(t) => table_html(t, o),
        }
    }
    if let Some(n) = list {
        o.push_str(if n { "</ol>\n" } else { "</ul>\n" });
    }
}
/// A table with its merged cells and cell colours.
fn table_html(t: &Table, o: &mut String) {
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
            html_blocks(&c.blocks, &mut s);
            o.push_str(&format!("<td{a}>{}</td>", s.trim_end()));
        }
        o.push_str("</tr>\n");
    }
    o.push_str("</table>\n");
}
/// Simple HTML page with the document.
pub fn html(d: &Document, title: &str) -> String {
    let mut o = format!("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>body{{max-width:46em;margin:2em auto;font-family:sans-serif;line-height:1.4}}table{{border-collapse:collapse}}</style>\n</head>\n<body>\n", escape(title));
    for s in &d.sections {
        html_blocks(&s.blocks, &mut o);
    }
    if !d.notes.is_empty() {
        o.push_str("<hr>\n");
        for n in &d.notes {
            html_blocks(&n.blocks, &mut o);
        }
    }
    o.push_str("</body>\n</html>\n");
    o
}
