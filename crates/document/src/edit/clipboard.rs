//! Paste HTML from other applications and copy the selection as HTML.
use super::*;
use crate::html::{HtmlBlock, HtmlCell, HtmlRun, Merge, PARAGRAPH};
use ooxml::css::{Edge, Line};

/// Numbered lists of a pasted page that start again at one.
const MAX_LISTS: usize = 500;

/// The runs of a cell, paragraph by paragraph. There is always one.
fn paragraphs_of(v: &[HtmlRun]) -> Vec<Vec<HtmlRun>> {
    let mut o = vec![vec![]];
    for r in v {
        for (i, t) in r.text.split(PARAGRAPH).enumerate() {
            if i > 0 {
                o.push(vec![]);
            }
            if let Some(p) = o.last_mut().filter(|_| !t.is_empty()) {
                p.push(HtmlRun { text: t.into(), ..r.clone() });
            }
        }
    }
    o
}

/// How wide the columns are, in points, if the page says it of all of them; no wider than the text all together.
fn widths(rows: &[Vec<HtmlCell>], cols: usize, room: f32) -> Option<Vec<f32>> {
    let mut v = vec![0f32; cols];
    for (k, c) in rows.iter().flat_map(|r| r.iter().enumerate()).filter(|(k, _)| *k < cols) {
        v[k] = v[k].max(c.width.unwrap_or(0.));
    }
    let all: f32 = v.iter().sum();
    let fit = (room / all).min(1.);
    v.iter().all(|w| *w > 0.).then(|| v.iter().map(|w| (w * fit).max(3.)).collect())
}
/// The lines of a cell: top, right, bottom and left.
fn lines(b: &[Option<Edge>; 4]) -> String {
    let side = |name: &str, e: &Option<Edge>| {
        let Some(e) = e else { return String::new() };
        let line = match e.line {
            Line::Solid => "single",
            Line::Dashed => "dashed",
            Line::Dotted => "dotted",
            Line::Double => "double",
        };
        format!("<w:{name} w:val=\"{line}\" w:sz=\"{}\" w:space=\"0\" w:color=\"{:06X}\"/>", ((e.width * 8.).round() as i32).clamp(2, 96), e.color)
    };
    let s = [("top", 0), ("left", 3), ("bottom", 2), ("right", 1)].map(|(n, k)| side(n, &b[k])).concat();
    if s.is_empty() { s } else { format!("<w:tcBorders>{s}</w:tcBorders>") }
}

impl Editor {
    /// Heading style of the document for a level (0 is Heading 1), creating it if there is none.
    pub(crate) fn heading_style(&mut self, n: u8) -> Option<String> {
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
    /// `usual` is the size of the text when nothing says it.
    fn html_runs(&mut self, v: &[HtmlRun], base: Option<&Elem>, cell: bool, usual: f32) -> R<Vec<Child>> {
        let mut o: Vec<Child> = vec![];
        let mut link: Option<(String, Elem)> = None;
        // The last guide, with what closes it: the runs under it go inside.
        let mut over: Option<(u32, Elem)> = None;
        for t in v {
            let ruby = crate::ruby::known(&t.ruby).filter(|_| t.equation.is_none());
            if over.as_ref().is_some_and(|x| ruby.is_none_or(|r| r.id != x.0)) {
                let x = over.take().map(|x| Child::E(x.1));
                link.as_mut().map_or(&mut o, |l| &mut l.1.children).extend(x);
            }
            if let Some(e) = &t.equation {
                o.extend(link.take().map(|l| Child::E(l.1)));
                let mut m = self.omath(None, &e.root, None);
                if v.len() == 1 && !cell {
                    let mut p = self.tree.from_text(&format!("<m:oMathPara xmlns:m=\"{}\"/>", equations::omml::SPACE_M));
                    m.remove_attr("xmlns:m");
                    p.children.push(Child::E(m));
                    m = p;
                }
                o.push(Child::E(m));
                continue;
            }
            let mut r = self.run(&t.text, base);
            let mut f = vec![];
            for (on, x) in [(t.bold, CharFormat::Bold(true)), (t.italic, CharFormat::Italic(true)), (t.underline, CharFormat::Underline(true)), (t.strike, CharFormat::Strike(true)), (t.overline, CharFormat::Overline(Some((Underline::Simple, None))))] {
                if on {
                    f.push(x);
                }
            }
            if t.raised != 0 {
                f.push(CharFormat::Position(t.raised));
            }
            if t.code {
                f.push(CharFormat::Font("Courier New".into()));
            }
            if let Some(n) = t.font.clone().filter(|_| !t.code) {
                f.push(CharFormat::Font(n));
            }
            if let Some(s) = t.size {
                f.push(CharFormat::Size(s));
            }
            if let Some(c) = t.highlight {
                f.push(CharFormat::Background(Some(c)));
            }
            if let Some(c) = t.color {
                f.push(CharFormat::Color(Some(c)));
            }
            if t.link.is_some() {
                f.extend([CharFormat::Color(Some(0x0563C1)), CharFormat::Underline(true)]);
            }
            if !f.is_empty() {
                self.format_run(&mut r, &f);
            }
            if over.is_none() && link.as_ref().map(|e| &e.0) != t.link.as_ref() {
                if let Some((_, h)) = link.take() {
                    o.push(Child::E(h));
                }
                if let Some(d) = &t.link {
                    link = Some((d.clone(), self.link_elem_pub(d)?));
                }
            }
            if let Some(x) = ruby {
                if over.is_none() {
                    let size = t.size.or_else(|| Some(base?.child("sz")?.attr("val")?.parse::<f32>().ok()? / 2.));
                    let (a, z) = x.word(size.unwrap_or(usual));
                    over = Some((x.id, self.xml(&format!("<w:r>{a}{z}</w:r>"))));
                }
                let under = over.as_mut().and_then(|x| x.1.child_mut("ruby")?.child_mut("rubyBase"));
                if let Some(b) = under {
                    b.children.push(Child::E(r));
                }
                continue;
            }
            match &mut link {
                Some((_, h)) => h.children.push(Child::E(r)),
                None => o.push(Child::E(r)),
            }
        }
        link.as_mut().map_or(&mut o, |l| &mut l.1.children).extend(over.map(|x| Child::E(x.1)));
        if let Some((_, h)) = link {
            o.push(Child::E(h));
        }
        Ok(o)
    }
    /// Pastes HTML with its format: paragraphs, headings, lists and simple tables.
    pub fn paste_html(&mut self, sel: Selection, html: &str) -> R<Selection> {
        self.paste_html_as(sel, html, false)
    }
    /// `keep`: with the look it had where it was copied, all of it, and not only what somebody chose.
    pub fn paste_html_as(&mut self, sel: Selection, html: &str, keep: bool) -> R<Selection> {
        let v = crate::html::read_as(html, keep);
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
            b.children.retain(|h| !matches!(h, Child::E(x) if matches!(x.local(), "b" | "bCs" | "i" | "iCs" | "u" | "overline" | "strike" | "dstrike" | "color" | "highlight" | "shd" | "rStyle" | "vertAlign")));
            b
        });
        let mut titles: [Option<String>; 3] = Default::default();
        let mut lists: HashMap<_, Option<i64>> = HashMap::new();
        let mut last = None;
        let mut room = None;
        let mut elems = vec![];
        for b in &v {
            match b {
                HtmlBlock::Paragraph { title, list, align, chunks } => {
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
                    if let Some(k) = align.filter(|a| *a != crate::Align::Left) {
                        let x = self.xml(&format!("<w:jc w:val=\"{}\"/>", match k { crate::Align::Center => "center", crate::Align::Right => "right", _ => "both" }));
                        insert(&mut q, x, PPR_ORDER);
                    }
                    if let Some(l) = list {
                        // Bullets are all one list; each numbered list starts again.
                        let k = (l.numbered, if l.numbered { l.index } else { 0 });
                        if !lists.contains_key(&k) {
                            // Each one is a definition of the document: past many, the last one goes on.
                            let n = if l.numbered && lists.len() >= MAX_LISTS { last } else { self.list_from(l.numbered, None, l.start).ok() };
                            last = if l.numbered { n } else { last };
                            lists.insert(k, n);
                        }
                        if let Some(Some(n)) = lists.get(&k) {
                            let x = self.xml(&format!("<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{n}\"/></w:numPr>", l.level));
                            insert(&mut q, x, PPR_ORDER);
                        }
                    }
                    p.children.push(Child::E(q));
                    let r = self.html_runs(chunks, if title.is_some() { None } else { base.as_ref() }, false, title.map_or(11., |n| [16., 13., 12.][n.min(2) as usize]))?;
                    p.children.extend(r);
                    elems.push(p);
                }
                HtmlBlock::Table(rows, float) => {
                    let cols = rows.iter().map(|f| f.len()).max().unwrap_or(1).clamp(1, 64);
                    // All go to the same place: it is measured once.
                    let width = *room.get_or_insert_with(|| self.text_width(a.p).max(72.));
                    // One at a side is as wide as it says, or as what it has.
                    let longest = |k: usize| rows.iter().filter_map(|f| f.get(k)).map(|c| c.chunks.iter().map(|r| r.text.chars().take(100).count()).sum()).max().unwrap_or(0);
                    let own = float.map(|f| f.wide(width, (0..cols).map(longest)));
                    let w = (own.unwrap_or(width) * 20. / cols as f32) as i32;
                    let said = if own.is_none() { widths(rows, cols, width) } else { None };
                    let columns: Vec<i32> = said.as_ref().map_or_else(|| vec![w; cols], |v| v.iter().map(|w| (w * 20.) as i32).collect());
                    let (place, says) = match float {
                        Some(f) => (f.place(), format!("w:w=\"{}\" w:type=\"dxa\"", w * cols as i32)),
                        None if said.is_some() => (String::new(), format!("w:w=\"{}\" w:type=\"dxa\"", columns.iter().sum::<i32>())),
                        None => (String::new(), "w:w=\"5000\" w:type=\"pct\"".into()),
                    };
                    // One that says which of its cells have lines, or that is left as it was, has no others.
                    let framed = keep || rows.iter().flatten().any(|c| c.borders.is_some_and(|b| b.iter().any(Option::is_some)));
                    let sides: String = ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|l| format!("<w:{l} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>")).collect();
                    let sides = if framed { String::new() } else { format!("<w:tblBorders>{sides}</w:tblBorders>") };
                    let mut t = self.xml(&format!(
                        "<w:tbl><w:tblPr>{place}<w:tblW {says}/>{sides}<w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>{}</w:tblGrid></w:tbl>",
                        columns.iter().map(|w| format!("<w:gridCol w:w=\"{w}\"/>")).collect::<String>()
                    ));
                    for f in rows {
                        let mut tr = self.e("tr", &[]);
                        let mut k = 0;
                        while k < cols {
                            let merge = f.get(k).map_or(Merge::Alone, |c| c.merge);
                            // As many columns as there are, really taken by it.
                            let taken = 1 + f.iter().skip(k + 1).take_while(|c| c.merge == Merge::Left).count();
                            let (n, down) = match merge {
                                Merge::First(n, down) => (taken.min(n as usize), if down { "<w:vMerge w:val=\"restart\"/>" } else { "" }),
                                Merge::Up(n) => (taken.min(n as usize), "<w:vMerge/>"),
                                Merge::Alone | Merge::Left => (1, ""),
                            };
                            let across = if n > 1 { format!("<w:gridSpan w:val=\"{n}\"/>") } else { String::new() };
                            let cell = f.get(k);
                            let fill = cell.and_then(|c| c.fill).map(|c| format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{:06X}\"/>", c & 0xFF_FFFF)).unwrap_or_default();
                            let side = match cell.and_then(|c| c.align) {
                                Some(crate::Align::Center) => "<w:jc w:val=\"center\"/>",
                                Some(crate::Align::Right) => "<w:jc w:val=\"right\"/>",
                                Some(crate::Align::Justified) => "<w:jc w:val=\"both\"/>",
                                _ => "",
                            };
                            let lines = cell.and_then(|c| c.borders).map(|b| lines(&b)).unwrap_or_default();
                            let mut tc = self.xml(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>{across}{down}{lines}{fill}</w:tcPr></w:tc>", columns[k..(k + n).min(cols)].iter().sum::<i32>()));
                            for c in paragraphs_of(f.get(k).map_or(&[], |c| &c.chunks)) {
                                let mut p = self.xml(&format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/>{side}</w:pPr></w:p>"));
                                p.children.extend(self.html_runs(&c, base.as_ref(), true, 11.)?);
                                tc.children.push(Child::E(p));
                            }
                            tr.children.push(Child::E(tc));
                            k += n;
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
        // The links have been written as those of the document.
        self.paste(sel, &Clip(elems, self.part.clone(), false))
    }
    /// The selection as HTML, to paste it with format in other applications.
    pub fn html_of(&self, sel: Selection) -> String {
        self.excerpt(sel).html()
    }
}
