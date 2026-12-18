//! Paste HTML from other applications and copy the selection as HTML.
use super::*;
use crate::html::{HtmlBlock, HtmlRun};

impl Editor {
    /// Heading style of the document for a level (0 is Heading 1), creating it if there is none.
    fn heading_style(&mut self, n: u8) -> Option<String> {
        let name = format!("heading {}", n + 1);
        let styles = self.part_of("styles").and_then(|p| self.q.xml(&p).ok());
        if let Some(e) = &styles {
            let id = e.all_items("style").find(|s| {
                s.attr("type") == Some("paragraph") && (s.child("name").and_then(|x| x.attr("val")).is_some_and(|v| v.eq_ignore_ascii_case(&name)) || s.child("pPr").and_then(|p| p.child("outlineLvl")).and_then(|o| o.num::<u8>("val")) == Some(n))
            });
            if let Some(id) = id.and_then(|s| s.attr("styleId")) {
                return Some(id.to_string());
            }
        }
        self.style_id(&format!("+{name}")).ok()
    }
    fn html_runs(&mut self, v: &[HtmlRun], base: Option<&Elem>) -> R<Vec<Child>> {
        let mut o: Vec<Child> = vec![];
        let mut link: Option<(String, Elem)> = None;
        for t in v {
            let mut r = self.run(&t.text.replace('\n', " "), base);
            let mut f = vec![];
            for (on, x) in [(t.bold, CharFormat::Bold(true)), (t.italic, CharFormat::Italic(true)), (t.underline, CharFormat::Underline(true)), (t.strike, CharFormat::Strike(true))] {
                if on {
                    f.push(x);
                }
            }
            if t.link.is_some() {
                f.extend([CharFormat::Color(Some(0x0563C1)), CharFormat::Underline(true)]);
            }
            if !f.is_empty() {
                self.format_run(&mut r, &f);
            }
            if link.as_ref().map(|e| &e.0) != t.link.as_ref() {
                if let Some((_, h)) = link.take() {
                    o.push(Child::E(h));
                }
                if let Some(d) = &t.link {
                    link = Some((d.clone(), self.link_elem_pub(d)?));
                }
            }
            match &mut link {
                Some((_, h)) => h.children.push(Child::E(r)),
                None => o.push(Child::E(r)),
            }
        }
        if let Some((_, h)) = link {
            o.push(Child::E(h));
        }
        Ok(o)
    }
    /// Pastes HTML with its format: paragraphs, headings, lists and simple tables.
    pub fn paste_html(&mut self, sel: Selection, html: &str) -> R<Selection> {
        let v = crate::html::read(html);
        if v.is_empty() {
            return Err("no hay nada que pegar".into());
        }
        let (a, _) = self.normalized(sel);
        let base = {
            let f = self.fonts(a.p);
            self.root(a.p).find(a.p).and_then(|p| format_at(p, &f, a.i))
        };
        // No bold or anything else coming from the place: the HTML sets that.
        let base = base.map(|mut b| {
            b.children.retain(|h| !matches!(h, Child::E(x) if matches!(x.local(), "b" | "bCs" | "i" | "iCs" | "u" | "strike" | "dstrike" | "color" | "highlight" | "shd" | "rStyle" | "vertAlign")));
            b
        });
        let mut titles: [Option<String>; 3] = Default::default();
        let mut lists: [Option<i64>; 2] = [None, None];
        let mut elems = vec![];
        for b in &v {
            match b {
                HtmlBlock::Paragraph { title, list, chunks } => {
                    let mut p = self.e("p", &[]);
                    let mut q = self.e("pPr", &[]);
                    if let Some(n) = title {
                        let k = *n.min(&2) as usize;
                        if titles[k].is_none() {
                            titles[k] = self.heading_style(k as u8);
                        }
                        if let Some(id) = &titles[k] {
                            let s = self.e("pStyle", &[("val", id)]);
                            q.children.push(Child::E(s));
                        }
                    }
                    if let Some(num) = list {
                        let k = *num as usize;
                        if lists[k].is_none() {
                            lists[k] = self.list(*num, None).ok();
                        }
                        if let Some(n) = lists[k] {
                            let x = self.xml(&format!("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{n}\"/></w:numPr>"));
                            insert(&mut q, x, PPR_ORDER);
                        }
                    }
                    p.children.push(Child::E(q));
                    let r = self.html_runs(chunks, if title.is_some() { None } else { base.as_ref() })?;
                    p.children.extend(r);
                    elems.push(p);
                }
                HtmlBlock::Table(rows) => {
                    let cols = rows.iter().map(|f| f.len()).max().unwrap_or(1).clamp(1, 64);
                    let width = self.doc.sections.first().map_or(451., |s| s.width - s.margin[1] - s.margin[3]).max(72.);
                    let w = (width * 20. / cols as f32) as i32;
                    let sides: String = ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|l| format!("<w:{l} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>")).collect();
                    let mut t = self.xml(&format!(
                        "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>{sides}</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>{}</w:tblGrid></w:tbl>",
                        format!("<w:gridCol w:w=\"{w}\"/>").repeat(cols)
                    ));
                    for f in rows {
                        let mut tr = self.e("tr", &[]);
                        for k in 0..cols {
                            let mut tc = self.xml(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr></w:p></w:tc>"));
                            if let Some(c) = f.get(k) {
                                let r = self.html_runs(c, base.as_ref())?;
                                if let Some(p) = tc.elems_mut().find(|x| x.is("p")) {
                                    p.children.extend(r);
                                }
                            }
                            tr.children.push(Child::E(tc));
                        }
                        t.children.push(Child::E(tr));
                    }
                    elems.push(t);
                }
            }
        }
        // It is pasted between paragraphs: before and after a table one is needed.
        if elems.first().is_some_and(|e| e.is("tbl")) {
            let p = self.e("p", &[]);
            elems.insert(0, p);
        }
        if elems.last().is_some_and(|e| e.is("tbl")) {
            let p = self.e("p", &[]);
            elems.push(p);
        }
        self.paste(sel, &Clip(elems))
    }
    /// The selection as HTML, to paste it with format in other applications.
    pub fn html_of(&self, sel: Selection) -> String {
        let (a, b) = self.normalized(sel);
        let mut o = String::new();
        for p in self.spans((a, b)) {
            let Some(para) = self.paragraph(p) else { continue };
            let (d, h) = (if p == a.p { a.i as usize } else { 0 }, if p == b.p { b.i as usize } else { usize::MAX });
            let x = crate::export::paragraph_html(para, d, h);
            let et = match para.prop.outline {
                Some(n) if n < 6 && (a.p != b.p) => format!("h{}", n + 1),
                _ => "p".into(),
            };
            o.push_str(&format!("<{et}>{x}</{et}>"));
        }
        format!("<html><head><meta charset=\"utf-8\"></head><body><!--StartFragment-->{o}<!--EndFragment--></body></html>")
    }
}
