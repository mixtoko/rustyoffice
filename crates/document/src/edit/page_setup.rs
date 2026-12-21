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
    /// Top, right, bottom, left.
    pub margin: [f32; 4],
    pub header_dist: f32,
    pub footer_dist: f32,
    /// Word name of the format (`decimal`, `lowerRoman`…).
    pub page_num_format: String,
    /// `None` goes on from the section before.
    pub page_num_start: Option<i64>,
    pub vertical: Vertical,
}
impl PageSetup {
    pub fn from_section(s: &Section) -> PageSetup {
        PageSetup { width: s.width, height: s.height, margin: s.margin, header_dist: s.header_dist, footer_dist: s.footer_dist, page_num_format: s.page_num_format.clone(), page_num_start: s.page_num_start, vertical: s.vertical }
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
        if !(36. ..=3000.).contains(&d.width) || !(36. ..=3000.).contains(&d.height) {
            return Err("ese tamaño de papel no es válido".into());
        }
        if d.margin.iter().chain([&d.header_dist, &d.footer_dist]).any(|m| !(0. ..=1500.).contains(m)) || d.margin[1] + d.margin[3] > d.width - 20. || d.margin[0] + d.margin[2] > d.height - 20. {
            return Err("los márgenes no dejan sitio para el texto".into());
        }
        let d = d.clone();
        self.in_section(sel, |e, s| {
            let p = e.pre.clone();
            if s.child("pgSz").is_none() {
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
            if s.child("pgMar").is_none() {
                let m = e.e("pgMar", &[]);
                insert(s, m, SECTPR_ORDER);
            }
            let m = s.child_mut("pgMar").ok_or("sección no válida")?;
            for (k, v) in [("top", d.margin[0]), ("right", d.margin[1]), ("bottom", d.margin[2]), ("left", d.margin[3]), ("header", d.header_dist), ("footer", d.footer_dist), ("gutter", 0.)] {
                m.set_attr(&format!("{p}:{k}"), &tw(v));
            }
            // Page numbers: the attributes this dialog does not know stay.
            let mut n = s.child("pgNumType").cloned().unwrap_or_else(|| e.e("pgNumType", &[]));
            n.remove_attr("fmt");
            n.remove_attr("start");
            if d.page_num_format != "decimal" && !d.page_num_format.is_empty() {
                n.set_attr(&format!("{p}:fmt"), &d.page_num_format);
            }
            if let Some(i) = d.page_num_start {
                n.set_attr(&format!("{p}:start"), &i.clamp(0, 99_999).to_string());
            }
            s.remove("pgNumType");
            if ["fmt", "start", "chapStyle", "chapSep"].iter().any(|k| n.attr(k).is_some()) {
                insert(s, n, SECTPR_ORDER);
            }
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
            Ok(())
        })
    }

    /// Borders round the pages of the cursor's section, at `space` points from the text;
    /// `None` takes them away.
    pub fn page_borders(&mut self, sel: Selection, l: Option<Side>) -> R<Selection> {
        self.in_section(sel, |e, s| {
            s.remove("pgBorders");
            let Some(l) = l else { return Ok(()) };
            let style = match l.style {
                BorderStyle::Simple => "single",
                BorderStyle::Double => "double",
                BorderStyle::Points => "dotted",
                BorderStyle::Dashed => "dashed",
            };
            let mut b = e.e("pgBorders", &[("offsetFrom", "text")]);
            let sz = ((l.thickness * 8.).round() as i64).clamp(2, 96).to_string();
            let spacing = (l.space.round() as i64).clamp(0, 31).to_string();
            let color = format!("{:06X}", l.color & 0xFFFFFF);
            for k in ["top", "left", "bottom", "right"] {
                let x = e.e(k, &[("val", style), ("sz", &sz), ("space", &spacing), ("color", &color)]);
                b.children.push(Child::E(x));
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

    /// Different headers and footers on even pages, in the whole document. Turning it on makes
    /// empty even ones in the sections that have none, as LibreOffice and Word do.
    pub fn even_and_odd_headers(&mut self, sel: Selection, on: bool) -> R<Selection> {
        let settings = self.setup_settings_part()?;
        let mut new_items = vec![];
        if on && self.doc.sections.first().is_some_and(|s| s.headers[2].is_none() || s.footers[2].is_none()) {
            for footer in [false, true] {
                let is_missing = self.doc.sections.first().is_some_and(|s| (if footer { &s.footers } else { &s.headers })[2].is_none());
                if is_missing {
                    new_items.push((footer, self.empty_story(footer)?));
                }
            }
        }
        let first_line = self.first_section();
        self.step(sel, false, |e| {
            let r = &e.others[settings].tree.root;
            let id = r.id;
            let i = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is("evenAndOddHeaders")));
            if let Some(i) = i {
                e.subst(id, i, 1, vec![]);
            }
            if on {
                let r = &e.others[settings].tree.root;
                let k = r.children.iter().position(|h| matches!(h, Child::E(x) if AFTER_EVEN_AND_ODD.contains(&x.local()))).unwrap_or(r.children.len());
                let x = e.e("evenAndOddHeaders", &[]);
                e.subst(id, k, 0, vec![Child::E(x)]);
            }
            Ok(sel)
        })?;
        if !new_items.is_empty() {
            self.in_section((first_line, first_line), |e, s| {
                for (footer, rel) in new_items {
                    let kind = if footer { "footer" } else { "header" };
                    let x = e.xml(&format!("<w:{kind}Reference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"even\" r:id=\"{rel}\"/>"));
                    s.children.insert(0, Child::E(x));
                }
                Ok(())
            })?;
            self.merge_undo_steps();
        }
        Ok(sel)
    }

    /// The tab stops of the chosen paragraphs become exactly `tabs` (those of the style that
    /// are not wanted are cleared).
    pub fn tab_stops(&mut self, sel: Selection, tabs: &[TabStop]) -> R<Selection> {
        let v = self.spans(self.normalized(sel));
        if v.is_empty() {
            return Err("pon el cursor en un párrafo".into());
        }
        let mut tabs: Vec<TabStop> = tabs.iter().copied().filter(|t| (0. ..=1500.).contains(&t.pos)).take(64).collect();
        tabs.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        tabs.dedup_by(|a, b| (a.pos - b.pos).abs() < 0.5);
        self.step(sel, false, |e| {
            for p in v {
                let before = e.paragraph(p).map(|x| x.prop.tabs.clone()).unwrap_or_default();
                let (pp, i, mut x) = e.place(p)?;
                if x.child("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.children.insert(0, Child::E(q));
                }
                let mut t = e.e("tabs", &[]);
                for a in before.iter().filter(|a| !tabs.iter().any(|b| (a.pos - b.pos).abs() < 0.5)) {
                    let c = e.e("tab", &[("val", "clear"), ("pos", &tw(a.pos))]);
                    t.children.push(Child::E(c));
                }
                for b in &tabs {
                    let val = match (b.decimal, b.kind) {
                        (true, _) => "decimal",
                        (_, Align::Center) => "center",
                        (_, Align::Right) => "right",
                        _ => "left",
                    };
                    let leader = match b.leader {
                        Some('.') => Some("dot"),
                        Some('-') => Some("hyphen"),
                        Some('_') => Some("underscore"),
                        _ => None,
                    };
                    let pos = tw(b.pos);
                    let mut c = e.e("tab", &[("val", val), ("pos", &pos)]);
                    if let Some(l) = leader {
                        let pre = e.pre.clone();
                        c.set_attr(&format!("{pre}:leader"), l);
                    }
                    t.children.push(Child::E(c));
                }
                let Some(q) = x.child_mut("pPr") else { continue };
                q.remove("tabs");
                if !t.children.is_empty() {
                    insert(q, t, PPR_ORDER);
                }
                e.set_paragraph(pp, i, x);
            }
            Ok(sel)
        })
    }

    /// Restarts the list of the paragraph at the cursor at `start`, or with `None` makes it
    /// go on from the previous list of the same kind. The paragraphs below in the same list
    /// follow it, as in Word.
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
        let k = *self.order.get(&p).ok_or("el párrafo no está en el documento")?;
        let new = match start {
            Some(v) => {
                let v = v.min(99_999);
                let n = a.root.elems().filter(|x| x.is("num")).filter_map(|x| x.attr("numId")?.parse::<i64>().ok()).max().unwrap_or(0) + 1;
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
                let mut k = e.e("numPr", &[]);
                let il = e.e("ilvl", &[("val", &l.to_string())]);
                let m = e.e("numId", &[("val", &new.to_string())]);
                k.children = vec![Child::E(il), Child::E(m)];
                let Some(pr) = x.child_mut("pPr") else { continue };
                pr.remove("numPr");
                insert(pr, k, PPR_ORDER);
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
        names.sort();
        names.dedup();
        names.iter().filter_map(|n| self.load_part(n)).collect()
    }

    /// The cursor at the start of the first section, to change it.
    pub(super) fn first_section(&self) -> TextPos {
        self.start()
    }

    /// A new, empty header or footer part; returns its relation.
    pub(super) fn empty_story(&mut self, footer: bool) -> R<String> {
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
