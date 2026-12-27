//! Page setup of a section (paper, margins, numbering, borders, column line), odd and even
//! headers, and the text watermark of every page.
use super::*;

/// Order of the children of `w:sectPr`.
pub(super) const SECTPR_ORDER: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg",
    "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];
/// What may come after `evenAndOddHeaders` in the settings.
pub(super) const AFTER_EVEN_AND_ODD: &[&str] = &[
    "bookFoldRevPrinting", "bookFoldPrinting", "bookFoldPrintingSheets", "drawingGridHorizontalSpacing", "drawingGridVerticalSpacing", "displayHorizontalDrawingGridEvery", "displayVerticalDrawingGridEvery",
    "doNotUseMarginsForDrawingGridOrigin", "drawingGridHorizontalOrigin", "drawingGridVerticalOrigin", "doNotShadeFormData", "noPunctuationKerning", "characterSpacingControl", "printTwoOnOne",
    "strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore", "savePreviewPicture", "doNotValidateAgainstSchema", "saveInvalidXml", "ignoreMixedContent", "alwaysShowPlaceholderText",
    "doNotDemarcateInvalidXml", "saveXmlDataOnly", "useXSLTWhenSaving", "saveThroughXslt", "showXMLTags", "alwaysMergeEmptyNamespace", "updateFields", "hdrShapeDefaults", "footnotePr", "endnotePr",
    "compat", "docVars", "rsids", "mathPr", "attachedSchema", "themeFontLang", "clrSchemeMapping", "doNotIncludeSubdocsInStats", "doNotAutoCompressPictures", "forceUpgrade", "captions",
    "readModeInkLockDown", "smartTagType", "schemaLibrary", "shapeDefaults", "doNotEmbedSmartTags", "decimalSymbol", "listSeparator",
];
/// Page number formats offered, as Word names them.
pub const NUMBER_FORMATS: [(&str, &str); 5] = [("1, 2, 3", "decimal"), ("i, ii, iii", "lowerRoman"), ("I, II, III", "upperRoman"), ("a, b, c", "lowerLetter"), ("A, B, C", "upperLetter")];

/// Everything the page dialog changes in a section. Sizes in points.
#[derive(Clone, Debug, PartialEq)]
pub struct PageSetup {
    pub width: f32,
    pub height: f32,
    /// Top, right, bottom, left, without the gutter.
    pub margin: [f32; 4],
    /// Room for the binding.
    pub gutter: f32,
    pub header_dist: f32,
    pub footer_dist: f32,
    /// Word name of the format (`decimal`, `lowerRoman`…).
    pub page_num_format: String,
    /// `None` goes on from the section before.
    pub page_num_start: Option<i64>,
    pub vertical: Vertical,
    /// The height of its grid of lines; 0, without it.
    pub grid: f32,
}
impl PageSetup {
    pub fn from_section(s: &Section) -> PageSetup {
        let mut margin = s.margin;
        let bound = &mut margin[if s.gutter_top { 0 } else { 3 }];
        *bound = (*bound - s.gutter).max(0.);
        PageSetup { width: s.width, height: s.height, margin, gutter: s.gutter, header_dist: s.header_dist, footer_dist: s.footer_dist, page_num_format: s.page_num_format.clone(), page_num_start: s.page_num_start, vertical: s.vertical, grid: s.grid }
    }
}

impl PageSetup {
    /// Whether the pages may be so. What is as it was may, whatever it is.
    fn check(&self, was: Option<&PageSetup>) -> R<()> {
        let d = self;
        if d.grid != 0. && !(1. ..=1584.).contains(&d.grid) && was.is_none_or(|w| w.grid != d.grid) {
            return Err("la altura de la cuadrícula va de 1 a 1584 puntos".into());
        }
        let paper = |p: &PageSetup| (p.width, p.height);
        let sides = |p: &PageSetup| (p.margin, p.header_dist, p.footer_dist, p.gutter);
        if was.is_some_and(|w| paper(w) == paper(d) && sides(w) == sides(d)) {
            return Ok(());
        }
        if !(36. ..=3000.).contains(&d.width) || !(36. ..=3000.).contains(&d.height) {
            return Err("ese tamaño de papel no es válido".into());
        }
        if d.margin.iter().chain([&d.header_dist, &d.footer_dist, &d.gutter]).any(|m| !(0. ..=1500.).contains(m)) || d.margin[1] + d.margin[3] + d.gutter > d.width - 20. || d.margin[0] + d.margin[2] > d.height - 20. {
            return Err("los márgenes no dejan sitio para el texto".into());
        }
        Ok(())
    }
    /// What changes from `was` to `to`, in this one.
    fn with(self, to: &PageSetup, was: &PageSetup) -> PageSetup {
        if to == was {
            return PageSetup { page_num_format: self.page_num_format, page_num_start: self.page_num_start, ..to.clone() };
        }
        let mut o = self;
        // The paper is one thing; what only turns it leaves the size of the others.
        if (to.width, to.height) == (was.height, was.width) && to.width != to.height {
            if (o.width > o.height) != (to.width > to.height) {
                (o.width, o.height) = (o.height, o.width);
            }
        } else if (to.width, to.height) != (was.width, was.height) {
            let lies = o.width > o.height;
            (o.width, o.height) = (to.width, to.height);
            // Those that lie on their side go on so, unless that changes too.
            if (to.width > to.height) == (was.width > was.height) && lies != (to.width > to.height) {
                (o.width, o.height) = (o.height, o.width);
            }
        }
        let pick = |now: f32, to: f32, was: f32| if to != was { to } else { now };
        for k in 0..4 {
            o.margin[k] = pick(o.margin[k], to.margin[k], was.margin[k]);
        }
        o.gutter = pick(o.gutter, to.gutter, was.gutter);
        o.header_dist = pick(o.header_dist, to.header_dist, was.header_dist);
        o.footer_dist = pick(o.footer_dist, to.footer_dist, was.footer_dist);
        if to.page_num_format != was.page_num_format {
            o.page_num_format = to.page_num_format.clone();
        }
        if to.page_num_start != was.page_num_start {
            o.page_num_start = to.page_num_start;
        }
        if to.vertical != was.vertical {
            o.vertical = to.vertical;
        }
        o.grid = pick(o.grid, to.grid, was.grid);
        o
    }
}

/// A text watermark on every page.
#[derive(Clone, Debug, PartialEq)]
pub struct Watermark {
    pub text: String,
    pub font: String,
    pub color: u32,
    /// 1 is opaque.
    pub opacity: f32,
    /// Across the page from the bottom left; if not, level.
    pub diagonal: bool,
}

fn tw(v: f32) -> String {
    ((v * 20.).round() as i64).to_string()
}

impl Editor {
    /// Paper, margins, page numbers and vertical alignment of the cursor's section.
    pub fn page_format(&mut self, sel: Selection, d: &PageSetup) -> R<Selection> {
        d.check(self.page_of(sel).as_ref())?;
        let d = d.clone();
        self.in_section(sel, |e, s| e.write_page(s, &d))
    }
    fn page_of(&self, sel: Selection) -> Option<PageSetup> {
        self.doc.sections.get(self.section_of(sel.1.p)).map(PageSetup::from_section)
    }
    /// The same from the cursor on: what goes after it starts a section, up to the next one there is.
    pub fn page_format_from(&mut self, sel: Selection, d: &PageSetup) -> R<Selection> {
        d.check(self.page_of(sel).as_ref())?;
        let first = sel.1.i == 0 && self.place(self.of_body(sel.1.p)).is_ok_and(|(pp, k, _)| {
            let before = self.tree.root.find(pp).and_then(|b| b.children[..k].iter().rev().find_map(|h| if let Child::E(x) = h { Some(super::sections::ends_section(x)) } else { None }));
            self.tree.root.child("body").is_some_and(|b| b.id == pp) && before.unwrap_or(true)
        });
        if first {
            return self.page_format(sel, d);
        }
        self.as_one(|e| {
            let s = e.section_break((sel.1, sel.1))?;
            e.page_format(s, d)
        })
    }
    /// The same in all the sections. Only what differs from `was`, which is how the page of the cursor
    /// was, goes to them; if nothing does, all of it but the numbers of the pages.
    pub fn page_format_everywhere(&mut self, sel: Selection, d: &PageSetup, was: &PageSetup) -> R<Selection> {
        let body = self.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
        let own = |x: &Elem| x.is("sectPr") || x.is("p") && super::sections::ends_section(x);
        let mut at: Vec<(usize, usize)> = body.children.iter().enumerate().filter(|h| matches!(h.1, Child::E(x) if own(x))).map(|h| (h.0, 1)).collect();
        if !body.elems().any(|x| x.is("sectPr")) {
            at.push((body.children.len(), 0));
        }
        let id = body.id;
        if at.len() != self.doc.sections.len() {
            return Err("las secciones de este documento no se pueden cambiar todas a la vez".into());
        }
        // One that does not fit says so before anything is changed.
        let to = self.doc.sections.iter().map(|s| {
            let now = PageSetup::from_section(s);
            let to = now.clone().with(d, was);
            to.check(Some(&now)).map(|_| to)
        });
        let to = to.collect::<R<Vec<PageSetup>>>()?;
        self.step(sel, false, |e| {
            e.not_recorded();
            for ((i, n), d) in at.iter().zip(&to) {
                let mut x = match e.tree.root.find(id).and_then(|b| b.children.get(*i)) {
                    Some(Child::E(x)) if *n == 1 => x.clone(),
                    _ => e.e("sectPr", &[]),
                };
                let s = if x.is("sectPr") { Some(&mut x) } else { x.child_mut("pPr").and_then(|q| q.child_mut("sectPr")) }.ok_or("sección no válida")?;
                e.write_page(s, d)?;
                e.subst(id, *i, *n, vec![Child::E(x)]);
            }
            Ok(sel)
        })
    }
    fn write_page(&mut self, s: &mut Elem, d: &PageSetup) -> R<()> {
        let e = self;
        let p = e.pre.clone();
        // Only what changes is written: what is not known here stays as it was.
        let same = |m: Option<&Elem>, k: &str, v: f32| m.and_then(|m| styles::twips(&m.to_node(), k)).is_some_and(|n| tw(n.abs()) == tw(v));
        let t = s.child("pgSz");
        if !same(t, "w", d.width) || !same(t, "h", d.height) {
            if t.is_none() {
                let t = e.e("pgSz", &[]);
                insert(s, t, SECTPR_ORDER);
            }
            let t = s.child_mut("pgSz").ok_or("sección no válida")?;
            t.remove_attr("code");
            t.set_attr(&format!("{p}:w"), &tw(d.width));
            t.set_attr(&format!("{p}:h"), &tw(d.height));
            t.remove_attr("orient");
            if d.width > d.height {
                t.set_attr(&format!("{p}:orient"), "landscape");
            }
        }
        if s.child("pgMar").is_none() {
            let m = e.e("pgMar", &[]);
            insert(s, m, SECTPR_ORDER);
        }
        let m = s.child_mut("pgMar").ok_or("sección no válida")?;
        for (k, v) in [("top", d.margin[0]), ("right", d.margin[1]), ("bottom", d.margin[2]), ("left", d.margin[3]), ("header", d.header_dist), ("footer", d.footer_dist), ("gutter", d.gutter)] {
            if same(Some(m), k, v) {
                continue;
            }
            // Below zero, the text does not make room for a tall header: it goes on so.
            let exact = m.attr(k).is_some_and(|a| a.trim().starts_with('-')) && matches!(k, "top" | "bottom");
            m.set_attr(&format!("{p}:{k}"), &tw(if exact { -v } else { v }));
        }
        // Page numbers: the attributes this dialog does not know stay.
        let mut n = s.child("pgNumType").cloned().unwrap_or_else(|| e.e("pgNumType", &[]));
        if n.attr("fmt").as_deref().unwrap_or("decimal") != d.page_num_format {
            n.remove_attr("fmt");
            if d.page_num_format != "decimal" && !d.page_num_format.is_empty() {
                n.set_attr(&format!("{p}:fmt"), &d.page_num_format);
            }
        }
        if n.attr("start").and_then(|v| v.trim().parse().ok()) != d.page_num_start {
            n.remove_attr("start");
            if let Some(i) = d.page_num_start {
                n.set_attr(&format!("{p}:start"), &i.clamp(0, 99_999).to_string());
            }
        }
        s.remove("pgNumType");
        if ["fmt", "start", "chapStyle", "chapSep"].iter().any(|k| n.attr(k).is_some()) {
            insert(s, n, SECTPR_ORDER);
        }
        let now = match s.child("vAlign").and_then(|v| v.attr("val")).as_deref() {
            Some("center") => Vertical::Center,
            Some("bottom") => Vertical::Bottom,
            _ => Vertical::Top,
        };
        if now != d.vertical {
            s.remove("vAlign");
            let v = match d.vertical {
                Vertical::Top => None,
                Vertical::Center => Some("center"),
                Vertical::Bottom => Some("bottom"),
            };
            if let Some(v) = v {
                let x = e.e("vAlign", &[("val", v)]);
                insert(s, x, SECTPR_ORDER);
            }
        }
        let now = s.child("docGrid").map_or(0., |g| crate::typography::grid(&g.to_node()));
        if tw(now) != tw(d.grid) {
            if s.child("docGrid").is_none() {
                let x = e.e("docGrid", &[]);
                insert(s, x, SECTPR_ORDER);
            }
            let x = s.child_mut("docGrid").ok_or("sección no válida")?;
            if d.grid == 0. {
                x.remove_attr("type");
            } else {
                if now == 0. {
                    x.set_attr(&format!("{p}:type"), "lines");
                }
                x.set_attr(&format!("{p}:linePitch"), &tw(d.grid));
            }
        }
        Ok(())
    }

    /// Borders round the pages of the cursor's section, at `space` points from the text;
    /// `None` takes them away.
    pub fn page_borders(&mut self, sel: Selection, l: Option<Side>) -> R<Selection> {
        self.page_borders_of(sel, &[l; 4], true)
    }
    /// The border of each side: top, right, bottom and left. `from_text`: how far they are is
    /// measured from the text, not from the edge of the paper.
    pub fn page_borders_of(&mut self, sel: Selection, l: &[Option<Side>; 4], from_text: bool) -> R<Selection> {
        let now = self.doc.sections.get(self.section_of(sel.1.p)).map(|s| (s.borders, s.text_borders)).unwrap_or(([None; 4], true));
        self.in_section(sel, |e, s| {
            let mut b = s.child("pgBorders").cloned().unwrap_or_else(|| e.e("pgBorders", &[]));
            s.remove("pgBorders");
            if l.iter().all(Option::is_none) {
                return Ok(());
            }
            let p = e.pre.clone();
            if b.attr("offsetFrom").is_none() || now.1 != from_text {
                b.set_attr(&format!("{p}:offsetFrom"), if from_text { "text" } else { "page" });
            }
            for (i, k) in [(0, "top"), (3, "left"), (2, "bottom"), (1, "right")] {
                // One that does not change keeps whatever this program does not know of it.
                if now.0[i] == l[i] && (l[i].is_none() || b.child(k).is_some()) {
                    continue;
                }
                let x = l[i].map(|side| e.border(k, b.child(k), now.0[i], side));
                b.remove(k);
                let Some(x) = x else { continue };
                insert(&mut b, x, &["top", "left", "bottom", "right"]);
            }
            insert(s, b, SECTPR_ORDER);
            Ok(())
        })
    }

    /// A line between the columns of the cursor's section.
    pub fn column_line(&mut self, sel: Selection, on: bool) -> R<Selection> {
        self.in_section(sel, |e, s| {
            if s.child("cols").is_none() {
                let c = e.e("cols", &[("space", "708")]);
                insert(s, c, SECTPR_ORDER);
            }
            let p = e.pre.clone();
            let c = s.child_mut("cols").ok_or("sección no válida")?;
            c.remove_attr("sep");
            if on {
                c.set_attr(&format!("{p}:sep"), "1");
            }
            Ok(())
        })
    }

    /// Puts or takes away a setting that is on just by being there; `before` says which ones go before it.
    fn switch_setting(&mut self, part: usize, name: &str, on: bool, before: fn(&str) -> bool) {
        self.not_recorded();
        let r = &self.others[part].tree.root;
        let id = r.id;
        if let Some(i) = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is(name))) {
            self.subst(id, i, 1, vec![]);
        }
        if on {
            let r = &self.others[part].tree.root;
            let k = r.children.iter().position(|h| matches!(h, Child::E(x) if !before(x.local()))).unwrap_or(r.children.len());
            let x = self.e(name, &[]);
            self.subst(id, k, 0, vec![Child::E(x)]);
        }
    }
    /// Left and right margins that change places on even pages, in the whole document.
    pub fn mirror_margins(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let settings = self.setup_settings_part()?;
        self.step(sel, false, |e| {
            e.switch_setting(settings, "mirrorMargins", on, |n| super::typography_edit::BEFORE_HYPHENATION.iter().take_while(|x| **x != "mirrorMargins").any(|x| *x == n));
            e.pending.all = true;
            Ok(sel)
        })
    }
    /// Different headers and footers on even pages, in the whole document. If there are none yet for
    /// them, turning it on gives them a copy of the usual ones, as LibreOffice does.
    pub fn even_and_odd_headers(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let settings = self.setup_settings_part()?;
        let mut new_items = vec![];
        for footer in [false, true] {
            if !on || self.doc.sections.iter().any(|s| (if footer { &s.footers } else { &s.headers })[2].is_some()) {
                continue;
            }
            for (k, p) in self.section_starts().into_iter().enumerate() {
                // One that takes the usual ones from the section before takes these too.
                let rel = match self.usual_story(p, footer) {
                    Some(r) => self.copied_story(footer, &r)?,
                    None if k == 0 => self.empty_story(footer)?,
                    None => continue,
                };
                new_items.push((p, footer, rel));
            }
        }
        self.as_one(|e| {
            e.step(sel, false, |e| {
                e.switch_setting(settings, "evenAndOddHeaders", on, |n| !AFTER_EVEN_AND_ODD.contains(&n));
                Ok(sel)
            })?;
            for (p, footer, rel) in new_items {
                let at = TextPos { p, i: 0 };
                e.in_section((at, at), |e, s| {
                    let kind = if footer { "footer" } else { "header" };
                    let x = e.xml(&format!("<w:{kind}Reference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"even\" r:id=\"{rel}\"/>"));
                    s.children.insert(0, Child::E(x));
                    Ok(())
                })?;
            }
            Ok(sel)
        })
    }
    /// The relation of the usual header or footer that the section of a paragraph has of its own.
    fn usual_story(&self, p: u32, footer: bool) -> Option<String> {
        let from = self.tree.root.path(self.of_body(p))?.get(1).copied()?;
        let body = self.tree.root.child("body")?;
        let s = body.children.iter().skip(from).find_map(|h| match h {
            Child::E(x) if x.is("sectPr") => Some(x),
            Child::E(x) if x.is("p") => x.child("pPr")?.child("sectPr"),
            _ => None,
        })?;
        let which = if footer { "footerReference" } else { "headerReference" };
        s.elems().find(|x| x.is(which) && matches!(x.attr("type").as_deref(), None | Some("default")))?.attr("id")
    }
    /// A new header or footer part with all that another one has; returns its relation.
    pub(super) fn copied_story(&mut self, footer: bool, rel: &str) -> R<String> {
        let part = self.part.clone();
        let from = self.q.relationships(&part).get(rel).filter(|r| !r.external).map(|r| r.target.clone()).ok_or("no se encuentra el encabezado")?;
        let i = self.load_part(&from).ok_or("no se puede leer el encabezado")?;
        let x = self.others[i].tree.write();
        let rels = self.q.part(&ooxml::parts::rels_path(&from)).ok().map(|b| b.to_vec());
        self.new_story(footer, x, rels)
    }

    /// The tab stops of the chosen paragraphs become exactly `tabs` (those of the style that
    /// are not wanted are cleared).
    pub fn tab_stops(&mut self, sel: Selection, tabs: &[TabStop]) -> R<Selection> {
        self.paragraphs_with(sel, &ParaFormat::Change(Box::new(ParaChange { tabs: Some(tabs.to_vec()), ..Default::default() })))
    }

    /// Restarts the list of the paragraph at the cursor at `start`, or with `None` makes it
    /// go on from the previous list of the same kind. The paragraphs below in the same list
    /// follow it, as in Word; to go on, also those above, or nothing would be seen to change.
    pub fn restart_list(&mut self, sel: Selection, start: Option<u32>) -> R<Selection> {
        let p = sel.1.p;
        let Some((num, level)) = self.paragraph(p).and_then(|x| x.prop.num).filter(|n| n.0 > 0) else {
            return Err("el párrafo no está en una lista".into());
        };
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"/>");
        let (part, mut a) = self.read_part("numbering", "numbering", &is_blank)?;
        let abs_of = |a: &Tree, n: i64| {
            let n = n.to_string();
            a.root.elems().find(|x| x.is("num") && x.attr("numId").as_deref() == Some(n.as_str())).and_then(|x| x.child("abstractNumId")?.attr("val"))
        };
        let abs = abs_of(&a, num).ok_or("la lista no está en el documento")?;
        let mut k = *self.order.get(&p).ok_or("el párrafo no está en el documento")?;
        if start.is_none() {
            k = self.ids[..k].iter().position(|q| self.paragraph(*q).and_then(|x| x.prop.num).is_some_and(|n| n.0 == num)).unwrap_or(k);
        }
        let new = match start {
            Some(v) => {
                let v = v.min(99_999);
                let n = ooxml::parts::free_number(a.root.elems().filter(|x| x.is("num")).filter_map(|x| x.attr("numId")?.parse().ok()), 1, i32::MAX as i64);
                let x = a.from_text(&format!("<w:num xmlns:w=\"{W}\" w:numId=\"{n}\"><w:abstractNumId w:val=\"{abs}\"/><w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{v}\"/></w:lvlOverride></w:num>"));
                insert(&mut a.root, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
                n
            }
            None => self.ids[..k]
                .iter()
                .rev()
                .filter_map(|q| self.paragraph(*q)?.prop.num)
                .map(|n| n.0)
                .find(|n| *n != num && *n > 0 && abs_of(&a, *n) == Some(abs.clone()))
                .ok_or("no hay una lista anterior que seguir")?,
        };
        let follow: Vec<u32> = self.ids[k..].iter().copied().filter(|q| self.paragraph(*q).and_then(|x| x.prop.num).is_some_and(|n| n.0 == num)).collect();
        self.step(sel, false, |e| {
            if start.is_some() {
                e.q.set(&part, a.write());
            }
            for q in follow {
                let l = e.paragraph(q).and_then(|x| x.prop.num).map_or(0, |n| n.1);
                let (pp, i, mut x) = e.place(q)?;
                if x.child("pPr").is_none() {
                    let k = e.e("pPr", &[]);
                    x.children.insert(0, Child::E(k));
                }
                let old = x.child("pPr").cloned();
                let mut k = e.e("numPr", &[]);
                let il = e.e("ilvl", &[("val", &l.to_string())]);
                let m = e.e("numId", &[("val", &new.to_string())]);
                k.children = vec![Child::E(il), Child::E(m)];
                let Some(pr) = x.child_mut("pPr") else { continue };
                pr.remove("numPr");
                insert(pr, k, PPR_ORDER);
                if e.doc.track_changes && !e.is_new(&x) {
                    if let (Some(pr), Some(old)) = (x.child_mut("pPr"), old) {
                        e.note_format(pr, old);
                    }
                }
                e.set_paragraph(pp, i, x);
            }
            e.pending.all = true;
            Ok(sel)
        })
    }

    /// The watermark of the whole document: in every header, like Word; `None` takes it away.
    pub fn watermark(&mut self, sel: Selection, m: Option<&Watermark>) -> R<Selection> {
        if let Some(m) = m {
            if m.text.trim().is_empty() {
                return Err("escribe el texto de la marca de agua".into());
            }
        }
        // Without a header there is nowhere to put it: one, empty, in the first section.
        let mut fresh = None;
        if m.is_some() && self.doc.sections.first().is_some_and(|s| s.headers[0].is_none()) {
            fresh = Some(self.empty_story(false)?);
        }
        let first_line = self.first_section();
        if let Some(rel) = &fresh {
            self.in_section((first_line, first_line), |e, s| {
                let x = e.xml(&format!("<w:headerReference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"default\" r:id=\"{rel}\"/>"));
                s.children.insert(0, Child::E(x));
                Ok(())
            })?;
        }
        let parts = self.header_parts();
        let mut n = 0;
        self.step(sel, false, |e| {
            e.not_recorded();
            for k in parts {
                // Out with the old one.
                let mut remove = vec![];
                e.others[k].tree.root.walk(&mut |x| {
                    for (i, h) in x.children.iter().enumerate() {
                        if let Child::E(r) = h {
                            if r.is("r") && is_watermark(r) {
                                remove.push((x.id, i));
                            }
                        }
                    }
                });
                for (parent, i) in remove.into_iter().rev() {
                    e.subst(parent, i, 1, vec![]);
                }
                let Some(m) = m else { continue };
                n += 1;
                let r = e.watermark_run(m, n);
                let root = &e.others[k].tree.root;
                let id = root.id;
                let p = root.elems().find(|x| x.is("p")).map(|p| (p.id, p.children.iter().position(|h| matches!(h, Child::E(x) if !x.is("pPr"))).unwrap_or(p.children.len())));
                match p {
                    Some((id, i)) => e.subst(id, i, 0, vec![Child::E(r)]),
                    None => {
                        let mut p = e.e("p", &[]);
                        p.children.push(Child::E(r));
                        e.subst(id, 0, 0, vec![Child::E(p)]);
                    }
                }
            }
            Ok(sel)
        })?;
        if fresh.is_some() {
            self.merge_undo_steps();
        }
        Ok(sel)
    }

    /// The watermark in the document, if it has one.
    pub fn current_watermark(&self) -> Option<Watermark> {
        let mut r = None;
        for s in &self.doc.sections {
            for z in s.headers.iter().flatten() {
                paragraphs(z, &mut |p| {
                    for t in &p.chunks {
                        if let RunContent::Object(o) = &t.content {
                            if let Drawing::Label(x) = &o.drawing {
                                if x.watermark && r.is_none() {
                                    r = Some(Watermark { text: x.text.clone(), font: x.font.to_string(), color: x.color, opacity: x.opacity, diagonal: x.rotation.abs() > 1. });
                                }
                            }
                        }
                    }
                });
            }
        }
        r
    }

    /// The run with Word's watermark shape (VML), as Word writes it.
    fn watermark_run(&mut self, m: &Watermark, n: usize) -> Elem {
        let s = self.doc.sections.first();
        let width = s.map_or(451., |s| s.width - s.margin[1] - s.margin[3]).max(50.);
        let (w, h) = if m.diagonal { (width, width / 4.) } else { (width, width / 5.) };
        let text = ooxml::tree::escape(&m.text.chars().filter(|c| !c.is_control()).take(200).collect::<String>());
        let font = ooxml::tree::escape(&m.font.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(60).collect::<String>());
        let rotation = if m.diagonal { "rotation:315;" } else { "" };
        let opacity = format!("{:.2}", m.opacity.clamp(0., 1.));
        self.xml(&format!(
            "<w:r><w:rPr><w:noProof/></w:rPr><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">\
<v:shapetype id=\"_x0000_t136\" coordsize=\"21600,21600\" o:spt=\"136\" adj=\"10800\" path=\"m@7,l@8,m@5,21600l@6,21600e\"><v:path textpathok=\"t\" o:connecttype=\"custom\"/><v:textpath on=\"t\" fitshape=\"t\"/><o:lock v:ext=\"edit\" text=\"t\" shapetype=\"t\"/></v:shapetype>\
<v:shape id=\"PowerPlusWaterMarkObject{n}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t136\" style=\"position:absolute;margin-left:0;margin-top:0;width:{w:.1}pt;height:{h:.1}pt;{rotation}z-index:-251657216;mso-wrap-edited:f;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" o:allowincell=\"f\" fillcolor=\"#{:06X}\" stroked=\"f\">\
<v:fill opacity=\"{opacity}\"/><v:textpath style=\"font-family:&quot;{font}&quot;;font-size:1pt\" string=\"{text}\"/></v:shape></w:pict></w:r>",
            2049 + n,
            m.color & 0xFFFFFF
        ))
    }

    /// Header parts that some section uses, loaded for editing.
    pub(super) fn header_parts(&mut self) -> Vec<usize> {
        let rels = self.q.relationships(&self.part);
        let mut names = vec![];
        self.tree.root.walk(&mut |x| {
            if x.is("headerReference") {
                if let Some(r) = x.attr("id").and_then(|i| rels.get(&i)) {
                    names.push(r.target.clone());
                }
            }
        });
        names.light_sort();
        names.dedup();
        names.iter().filter_map(|n| self.load_part(n)).collect()
    }

    /// The cursor at the start of the first section, to change it.
    pub(super) fn first_section(&self) -> TextPos {
        self.start()
    }

    /// A new, empty header or footer part; returns its relation.
    pub(super) fn empty_story(&mut self, footer: bool) -> R<String> {
        let root = if footer { "ftr" } else { "hdr" };
        let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{root} xmlns:w=\"{W}\"><w:p/></w:{root}>");
        self.new_story(footer, x.into_bytes(), None)
    }
    /// A new header or footer part with this XML and its relations; returns that of the document with it.
    fn new_story(&mut self, footer: bool, x: Vec<u8>, rels: Option<Vec<u8>>) -> R<String> {
        let (name, kind) = if footer { ("pie", "footer") } else { ("encabezado", "header") };
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| !self.q.exists(&format!("{dir}/{name}{n}.xml"))).unwrap_or(1);
        self.q.refresh();
        let part = self.part.clone();
        let mime = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml");
        let name = format!("{dir}/{name}{n}.xml");
        if let Some(r) = rels {
            self.q.set(&ooxml::parts::rels_path(&name), r);
        }
        let rel = ooxml::parts::add_part(&mut self.q, &part, &name, x, kind, &mime).map_err(err)?;
        self.load_part(&name);
        Ok(rel)
    }

    pub(super) fn setup_settings_part(&mut self) -> R<usize> {
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\"/>");
        let p = match self.part_of("settings") {
            Some(p) => p,
            None => self.read_part("settings", "settings", &is_blank)?.0,
        };
        let i = self.load_part(&p).ok_or("no se pueden leer los ajustes")?;
        if self.others[i].tree.root.prefix() != self.pre {
            return Err("el documento usa una variante de formato que no se puede ampliar".into());
        }
        Ok(i)
    }
}

/// A run that holds a watermark made by Word or LibreOffice.
fn is_watermark(r: &Elem) -> bool {
    let mut on = false;
    r.walk(&mut |x| {
        if x.local() == "shape" && x.attr("id").is_some_and(|i| i.starts_with("PowerPlusWaterMarkObject") || i.starts_with("WordPictureWatermark")) {
            on = true;
        }
    });
    on
}
