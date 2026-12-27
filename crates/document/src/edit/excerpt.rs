//! A copy of what is selected, made once when copying, to write it as HTML later on another
//! thread: paragraphs cut at the ends of the selection and, when the selection goes through a
//! table, the rows it touches as a table.
use super::*;

/// Selected blocks, independent of the document they came from.
#[derive(Clone, Debug, Default)]
pub struct Excerpt(pub Vec<Block>, Arc<crate::Numbering>, Arc<crate::UsualLetters>);

/// The part of a paragraph between two positions of `logical`.
fn cut(p: &Paragraph, from: usize, until: usize) -> Paragraph {
    if from == 0 && until == usize::MAX {
        return p.clone();
    }
    let mut chunks = vec![];
    let mut q = 0;
    for t in &p.chunks {
        let end = q + t.content.len();
        let (a, b) = (from.max(q), until.min(end));
        if a < b {
            match &t.content {
                RunContent::Text(x) => {
                    if let Some(s) = x.get(a - q..b - q) {
                        chunks.push(Run { prop: t.prop.clone(), content: RunContent::Text(s.to_string()) });
                    }
                }
                _ => chunks.push(t.clone()),
            }
        }
        q = end;
    }
    Paragraph { chunks, fonts: vec![], ..p.clone() }
}

impl Editor {
    /// The same of what is cut: see [`Editor::copy_to_cut`].
    pub fn excerpt_to_cut(&self, sel: Selection) -> Excerpt {
        let mut x = self.excerpt(sel);
        if let (Some(_), [Block::Paragraph(p)]) = (self.around_floats(sel), x.0.as_mut_slice()) {
            p.chunks.retain(|c| !matches!(&c.content, RunContent::Object(o) if o.anchor.is_some()));
        }
        x
    }
    /// The selection as blocks to copy.
    pub fn excerpt(&self, sel: Selection) -> Excerpt {
        let (a, b) = self.reach(sel);
        let block = self.cell_block(a.p, b.p).map(|k| k.paragraphs().collect::<HashSet<u32>>());
        let (Some(&lo), Some(&hi)) = (self.order.get(&a.p), self.order.get(&b.p)) else { return Excerpt::default() };
        let mut out = vec![];
        let k = |p: u32| self.order.get(&p).copied();
        let walk = |v: &[Block], out: &mut Vec<Block>| take(v, lo, hi, a, b, &k, out);
        for s in &self.doc.sections {
            walk(&s.blocks, &mut out);
        }
        for n in &self.doc.notes {
            walk(&n.blocks, &mut out);
        }
        if out.is_empty() {
            let mut seen = std::collections::HashSet::new();
            for z in self.doc.sections.iter().flat_map(|s| s.headers.iter().chain(&s.footers).flatten()) {
                if seen.insert(Arc::as_ptr(z)) {
                    walk(z, &mut out);
                }
            }
        }
        if let (Some(k), [Block::Table(t)]) = (block, out.as_mut_slice()) {
            *t = super::cell_block::cut_table(t, &k);
        }
        // Part of a single paragraph is text, not a heading or a list item.
        if let [Block::Paragraph(p)] = out.as_mut_slice() {
            if a.p == b.p {
                p.prop.outline = None;
                p.prop.num = None;
                p.mark = None;
            }
        }
        Excerpt(out, self.doc.lists.clone(), self.doc.usual.clone())
    }
}

/// First and last position (in the editor's order) of the paragraphs of some blocks.
fn ends(v: &[Block], k: &dyn Fn(u32) -> Option<usize>) -> Option<(usize, usize)> {
    let mut r: Option<(usize, usize)> = None;
    crate::paragraphs(v, &mut |p| {
        if let Some(x) = k(p.id) {
            r = Some(r.map_or((x, x), |(a, b)| (a.min(x), b.max(x))));
        }
    });
    r
}

fn take(v: &[Block], lo: usize, hi: usize, a: TextPos, b: TextPos, k: &dyn Fn(u32) -> Option<usize>, out: &mut Vec<Block>) {
    for x in v {
        match x {
            Block::Paragraph(p) => {
                let Some(n) = k(p.id) else { continue };
                if n > hi {
                    return;
                }
                if n < lo {
                    continue;
                }
                let from = if p.id == a.p { a.i as usize } else { 0 };
                let until = if p.id == b.p { b.i as usize } else { usize::MAX };
                out.push(Block::Paragraph(cut(p, from, until)));
            }
            Block::Table(t) => {
                let Some((first, last)) = ends(std::slice::from_ref(x), k) else { continue };
                if first > hi {
                    return;
                }
                if last < lo {
                    continue;
                }
                // Inside one cell: its paragraphs, without the table.
                let inside = t.rows.iter().flat_map(|r| &r.cells).find(|c| ends(&c.blocks, k).is_some_and(|(f, l)| f <= lo && hi <= l));
                if let Some(c) = inside {
                    take(&c.blocks, lo, hi, a, b, k, out);
                    return;
                }
                let rows: Vec<Row> = t.rows.iter().filter(|r| r.cells.iter().filter_map(|c| ends(&c.blocks, k)).any(|(f, l)| f <= hi && l >= lo)).cloned().collect();
                if !rows.is_empty() {
                    out.push(Block::Table(Table { rows, ..t.clone() }));
                }
            }
        }
    }
}

impl Excerpt {
    /// HTML other programs paste with its format, tables included.
    pub fn html(&self) -> String {
        let mut o = String::new();
        crate::export::copied_html(&self.0, &self.2, &mut o);
        crate::html::maths::page(format!("<html><head><meta charset=\"utf-8\"><meta name=\"generator\" content=\"RustyOffice\"></head><body><!--StartFragment-->{}<!--EndFragment--></body></html>", o.trim_end()))
    }
    /// RTF, which LibreOffice, Word and WordPad take before HTML.
    pub fn rtf(&self) -> String {
        crate::rtf::blocks(&self.0, self.1.clone())
    }
    /// What its equations say, if there is nothing else in it.
    pub fn only_equations(&self) -> Option<String> {
        let mut o = String::new();
        for b in &self.0 {
            let Block::Paragraph(p) = b else { return None };
            for t in &p.chunks {
                match &t.content {
                    RunContent::Equation(e) => {
                        o += if o.is_empty() { "" } else { "\n" };
                        o += &e.said();
                    }
                    RunContent::Text(x) if x.trim().is_empty() => {}
                    _ => return None,
                }
            }
        }
        (!o.trim().is_empty()).then_some(o)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with(body: &str) -> Editor {
        let mut q = crate::blank::template();
        q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
        Editor::new(q.write().unwrap()).unwrap()
    }
    fn pos_at(e: &Editor, p: usize, i: u32) -> TextPos {
        let mut s = e.start();
        for _ in 0..p {
            s.p = e.neighbor(s.p, 1).unwrap();
        }
        TextPos { i, ..s }
    }
    fn p(s: &str) -> String {
        format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
    }
    fn cell(s: &str, extra: &str) -> String {
        format!("<w:tc><w:tcPr>{extra}</w:tcPr>{}</w:tc>", p(s))
    }

    #[test]
    fn a_selection_through_a_table_copies_its_rows_as_a_table() {
        let shade = "<w:shd w:val=\"clear\" w:fill=\"FFFF00\"/>";
        let table = format!(
            "<w:tbl><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr><w:tr>{}</w:tr><w:tr>{}{}</w:tr></w:tbl>",
            cell("a1", &format!("<w:vMerge w:val=\"restart\"/>{shade}")),
            cell("b1", ""),
            cell("", "<w:vMerge/>"),
            cell("b2", ""),
            cell("ancha", "<w:gridSpan w:val=\"2\"/>"),
            cell("a4", ""),
            cell("b4", "")
        );
        let e = editor_with(&format!("{}{table}{}", p("Antes del cuadro"), p("Después")));
        // Paragraphs in order: 0 Antes, 1 a1, 2 b1, 3 (empty), 4 b2, 5 ancha, 6 a4, 7 b4, 8 Después.
        let h = e.excerpt((pos_at(&e, 0, 6), pos_at(&e, 5, 3))).html();
        assert!(h.starts_with("<html><head><meta charset=\"utf-8\"><meta name=\"generator\" content=\"RustyOffice\"></head><body><!--StartFragment--><p>del cuadro</p>"), "{h}");
        assert!(h.contains("<td rowspan=\"2\" style=\"background:#FFFF00\"><p>a1</p></td>"), "{h}");
        assert!(h.contains("<td colspan=\"2\"><p>ancha</p></td>"), "whole rows, not cut cells: {h}");
        assert!(!h.contains("a4") && !h.contains("Después"), "{h}");
        let r = e.excerpt((pos_at(&e, 0, 6), pos_at(&e, 5, 3))).rtf();
        assert!(r.starts_with("{\\rtf1") && r.contains("\\clvmgf") && r.contains("ancha") && !r.contains("a4"), "{r}");
        assert!(!e.excerpt((pos_at(&e, 0, 0), pos_at(&e, 0, 5))).rtf().contains("\\par\n"), "part of a line stays in the line");
        assert_eq!(h.matches("<tr>").count(), 3);
        // Within one cell there is no table.
        let h = e.excerpt((pos_at(&e, 4, 0), pos_at(&e, 4, 2))).html();
        assert!(!h.contains("<table") && h.contains("<p>b2</p>"), "{h}");
        // From inside the table to after it.
        let h = e.excerpt((pos_at(&e, 7, 1), pos_at(&e, 8, 3))).html();
        assert!(h.contains("<td><p>a4</p></td><td><p>b4</p></td>") && h.contains("<p>Des</p>"), "{h}");
        assert!(e.excerpt((pos_at(&e, 2, 0), pos_at(&e, 2, 0))).0.len() == 1);
    }
}
