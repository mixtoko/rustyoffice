//! Full paragraph format, column and section breaks, columns and first page.
use super::*;

/// Everything in the paragraph dialog, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct ParaProps {
    pub left: f32,
    pub right: f32,
    /// Negative if it is hanging.
    pub first_line: f32,
    pub before: f32,
    pub after: f32,
    /// Multiple of single spacing, or exact or minimum height in points.
    pub line_spacing: LineRule,
    pub align: Align,
    pub keep_next: bool,
    pub widow_control: bool,
    pub border: bool,
    pub background: Option<u32>,
    /// Keep the lines of the paragraph on one page.
    pub keep_lines: bool,
    pub page_break_before: bool,
}

impl ParaProps {
    pub fn from_props(p: &PropP) -> ParaProps {
        ParaProps {
            left: p.left,
            right: p.right,
            first_line: p.first_line,
            before: p.before,
            after: p.after,
            line_spacing: p.line_spacing,
            align: p.align,
            keep_next: p.keep_next,
            widow_control: p.widow_control,
            border: p.borders.iter().any(Option::is_some),
            background: p.background,
            keep_lines: p.keep_lines,
            page_break_before: p.page_break_before,
        }
    }
}

fn tw(p: f32) -> String {
    ((p * 20.).round() as i32).to_string()
}

impl Editor {
    /// Changes the properties of a paragraph (`pPr`) according to the data.
    pub(super) fn set_data(&mut self, q: &mut Elem, d: &ParaProps) {
        let pre = self.pre.clone();
        let a = |n: &str| format!("{pre}:{n}");
        for n in ["ind", "spacing", "jc", "keepNext", "keepLines", "pageBreakBefore", "widowControl", "pBdr", "shd"] {
            q.remove(n);
        }
        let mut ind = self.e("ind", &[("left", &tw(d.left.max(0.))), ("right", &tw(d.right.max(0.)))]);
        if d.first_line < 0. {
            ind.set_attr(&a("hanging"), &tw(-d.first_line));
        } else {
            ind.set_attr(&a("firstLine"), &tw(d.first_line));
        }
        insert(q, ind, PPR_ORDER);
        let (line, rule) = match d.line_spacing {
            LineRule::Multiple(m) => (((m.clamp(0.5, 10.) * 240.).round() as i32).to_string(), "auto"),
            LineRule::Exact(p) => (tw(p.clamp(1., 1500.)), "exact"),
            LineRule::AtLeast(p) => (tw(p.clamp(1., 1500.)), "atLeast"),
        };
        let sp = self.e("spacing", &[("before", &tw(d.before.max(0.))), ("after", &tw(d.after.max(0.))), ("line", &line), ("lineRule", rule)]);
        insert(q, sp, PPR_ORDER);
        let jc = match d.align {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justified => "both",
        };
        let jc = self.e("jc", &[("val", jc)]);
        insert(q, jc, PPR_ORDER);
        if d.keep_next {
            let k = self.e("keepNext", &[]);
            insert(q, k, PPR_ORDER);
        }
        if d.keep_lines {
            let k = self.e("keepLines", &[]);
            insert(q, k, PPR_ORDER);
        }
        if d.page_break_before {
            let k = self.e("pageBreakBefore", &[]);
            insert(q, k, PPR_ORDER);
        }
        let w = self.e("widowControl", &[("val", if d.widow_control { "1" } else { "0" })]);
        insert(q, w, PPR_ORDER);
        if d.border {
            let mut b = self.e("pBdr", &[]);
            for l in ["top", "left", "bottom", "right"] {
                let x = self.e(l, &[("val", "single"), ("sz", "4"), ("space", "4"), ("color", "auto")]);
                b.children.push(Child::E(x));
            }
            insert(q, b, PPR_ORDER);
        }
        if let Some(c) = d.background {
            let s = self.e("shd", &[("val", "clear"), ("color", "auto"), ("fill", &format!("{c:06X}"))]);
            insert(q, s, PPR_ORDER);
        }
    }
    /// Column break at the cursor.
    pub fn column_break(&mut self, sel: Selection) -> R<Selection> {
        self.write(sel, "\u{b}", &[])
    }
    /// Splits the document into a new section that starts on another page, with the same settings as the current one.
    pub fn section_break(&mut self, sel: Selection) -> R<Selection> {
        if !self.in_body(sel.1.p) || self.in_table(sel.1.p) {
            return Err("el salto de sección va en el texto, fuera de tablas".into());
        }
        let s = self.split(sel)?;
        // The paragraph before the split closes a section with the properties of the current one.
        let before = self.neighbor(s.1.p, -1).ok_or("no se puede partir aquí")?;
        let sect_pr = self.section_xml(before)?;
        self.step(s, false, |e| {
            let (pp, i, mut x) = e.place(before)?;
            if x.child("pPr").is_none() {
                let q = e.e("pPr", &[]);
                x.children.insert(0, Child::E(q));
            }
            let mut c = e.tree.copy(&sect_pr);
            c.remove("type");
            let t = e.e("type", &[("val", "nextPage")]);
            insert(&mut c, t, &["footnotePr", "endnotePr", "type"]);
            // The headers follow the previous ones.
            c.children.retain(|h| !matches!(h, Child::E(y) if y.is("headerReference") || y.is("footerReference")));
            if let Some(q) = x.child_mut("pPr") {
                q.remove("sectPr");
                insert(q, c, PPR_ORDER);
            }
            e.set_paragraph(pp, i, x);
            Ok(s)
        })?;
        self.merge_undo_steps();
        Ok(s)
    }
    /// The section definition of a paragraph.
    fn section_xml(&self, p: u32) -> R<Elem> {
        let c = self.tree.root.path(p).ok_or("no se encuentra el párrafo")?;
        let body = self.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
        let from = c.get(1).copied().unwrap_or(0);
        for h in body.children.iter().skip(from) {
            let Child::E(x) = h else { continue };
            if x.is("sectPr") {
                return Ok(x.clone());
            }
            if let Some(s) = x.child("pPr").and_then(|q| q.child("sectPr")) {
                return Ok(s.clone());
            }
        }
        Ok(self.tree.root.childless())
    }
    /// Columns of the section at the cursor.
    pub fn columns(&mut self, sel: Selection, n: u8) -> R<Selection> {
        let n = n.clamp(1, 6);
        self.in_section(sel, |e, s| {
            s.remove("cols");
            let c = e.e("cols", &[("num", &n.to_string()), ("space", "708")]);
            insert(s, c, &["footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols"]);
            Ok(())
        })
    }
    /// First page with its own header and footer; when it is turned on, empty ones are created if there are none.
    pub fn title_page(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let s = self.doc.sections.get(self.section_of(sel.1.p)).ok_or("no hay sección")?;
        let missing: Vec<bool> = [false, true].into_iter().filter(|footer| on && (if *footer { &s.footers } else { &s.headers })[1].is_none()).collect();
        let mut new_items = vec![];
        for footer in missing {
            let (root, name, kind) = if footer { ("ftr", "pie", "footer") } else { ("hdr", "encabezado", "header") };
            let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
            let n = (1..).find(|n| !self.q.exists(&format!("{dir}/{name}{n}.xml"))).unwrap_or(1);
            let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{root} xmlns:w=\"{W}\"><w:p/></w:{root}>");
            self.q.refresh();
            let part = self.part.clone();
            let mime = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml");
            let name = format!("{dir}/{name}{n}.xml");
            let rel = ooxml::parts::add_part(&mut self.q, &part, &name, x.into_bytes(), kind, &mime).map_err(err)?;
            self.load_part(&name);
            new_items.push((kind, rel));
        }
        self.in_section(sel, |e, s| {
            s.remove("titlePg");
            if on {
                let t = e.e("titlePg", &[]);
                insert(s, t, &["headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg"]);
            }
            for (kind, rel) in new_items {
                let x = e.xml(&format!("<w:{kind}Reference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"first\" r:id=\"{rel}\"/>"));
                s.children.insert(0, Child::E(x));
            }
            Ok(())
        })
    }
    /// Merges the last two steps into one, to undo them together.
    /// Changes every time something undoable is done.
    pub fn undo_step_count(&self) -> u64 {
        self.next
    }
    pub fn merge_undo_steps(&mut self) {
        if self.done.len() < 2 {
            return;
        }
        let Some(u) = self.done.pop() else { return };
        if let Some(p) = self.done.last_mut() {
            p.changes.extend(u.changes);
            p.after = u.after;
            p.opened = false;
            p.id = u.id;
        }
    }
}
