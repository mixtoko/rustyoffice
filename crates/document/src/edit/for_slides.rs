//! The shapes of a document for a slide, a drawing or a sheet: with the names they have there, and
//! with the letters that their styles give them written in the text, since the styles stay behind.
use super::groups::namespaces;
use super::objects::{emu, figure, frame};
use super::*;
use std::fmt::Write as _;

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MAX_FIGURES: usize = 5000;
const MAX_DEPTH: usize = 30;

/// Shapes ready for a slide. Their XML has the prefixes `p`, `a` and `r`, and does not declare them.
pub struct SlideShapes {
    pub xml: String,
    /// Identifiers with the pictures they are of (extension and bytes) and with the links.
    pub pictures: Vec<(String, String, Vec<u8>)>,
    pub links: Vec<(String, String)>,
    /// Identifiers with the charts they are of (their part and their workbook).
    pub charts: Vec<(String, Vec<u8>, Vec<u8>)>,
    /// The part with the colours that they name.
    pub theme: Option<Vec<u8>>,
}
struct Making {
    ns: Vec<(String, String)>,
    count: usize,
    /// The numbers that the shapes had, and those they have now.
    numbers: Vec<(String, String)>,
    /// Those of the text, which are not relationships of the document.
    links: Vec<(String, String)>,
    theme: ooxml::theme::Theme,
}
/// One of DrawingML with what it has inside, with our prefixes. What is of others, which its readers
/// do not need, stays out.
fn drawing_ml(e: &Elem, ns: &[(String, String)]) -> Option<Elem> {
    let mut ns = std::borrow::Cow::Borrowed(ns);
    for (k, uri) in e.list().into_iter().filter(|a| a.0.starts_with("xmlns")) {
        ns.to_mut().retain(|x| x.0 != k);
        ns.to_mut().push((k.into(), uri.into()));
    }
    let of = |prefix: &str| {
        let k = if prefix.is_empty() { "xmlns".to_string() } else { format!("xmlns:{prefix}") };
        ns.iter().find(|n| n.0 == k).map(|n| n.1.as_str())
    };
    if of(e.prefix()) != Some(A) || e.is("extLst") {
        return None;
    }
    let mut o = Elem::new(0, &format!("a:{}", e.local()));
    attributes(e, &mut o, &of);
    o.children = e.children.iter().filter_map(|c| match c {
        Child::E(x) => drawing_ml(x, &ns).map(Child::E),
        c => Some(c.clone()),
    }).collect();
    Some(o)
}
fn attributes<'a>(e: &Elem, o: &mut Elem, of: &dyn Fn(&str) -> Option<&'a str>) {
    for (k, v) in e.attributes() {
        match k.split_once(':') {
            None if k != "xmlns" => o.set_attr(&k, &v),
            Some((p, n)) if p != "xmlns" && of(p) == Some(RNS) => o.set_attr(&format!("r:{n}"), &v),
            _ => {}
        }
    }
}
fn with(name: &str, children: Vec<Elem>) -> Elem {
    let mut o = Elem::new(0, name);
    o.children = children.into_iter().map(Child::E).collect();
    o
}

impl Editor {
    /// These drawings, each with its box on the page, as shapes of a slide. `None` if something of
    /// theirs would be lost, as a table in a text box: then they go as they look.
    pub fn for_slides(&mut self, v: &[(u32, [f32; 4])]) -> Option<SlideShapes> {
        self.shapes_for_slides(v, true)
    }
    /// One of them without its text, whatever it has.
    pub fn look_for_slides(&mut self, id: u32, size: (f32, f32)) -> Option<SlideShapes> {
        self.shapes_for_slides(&[(id, [0., 0., size.0, size.1])], false)
    }
    fn shapes_for_slides(&mut self, v: &[(u32, [f32; 4])], text: bool) -> Option<SlideShapes> {
        self.q.refresh();
        let part = self.part_at(v.first()?.0);
        let rels = self.q.relationships(&part);
        let mut m = Making { ns: vec![], count: 1, numbers: vec![], links: vec![], theme: self.theme() };
        let mut all = with("x", vec![]);
        for (id, bbox) in v {
            let root = self.root(*id);
            if self.part_at(*id) != part {
                return None;
            }
            let d = root.find(*id).filter(|d| d.is("drawing"))?;
            let holder = frame(d)?;
            let f = figure(holder)?;
            m.ns = namespaces(root, f.id);
            m.numbers.clear();
            let bare = (!text).then(|| {
                let mut f = f.clone();
                f.children.retain(|c| !matches!(c, Child::E(e) if matches!(e.local(), "txbx" | "linkedTxbx" | "bodyPr")));
                f
            });
            let mut o = self.figure_for_slides(bare.as_ref().unwrap_or(f), holder.child("docPr"), &mut m, 0)?;
            // The lines go on ending in the shapes that come with them.
            let numbers: std::collections::HashMap<String, String> = m.numbers.drain(..).collect();
            o.walk_mut(&mut |e| if e.is("cNvCxnSpPr") {
                e.children.retain_mut(|c| match c {
                    Child::E(e) => e.attr("id").and_then(|id| numbers.get(&id)).map(|id| e.set_attr("id", id)).is_some(),
                    _ => true,
                });
            });
            // Its place is that of the drawing.
            let x = o.elems_mut().find(|e| matches!(e.local(), "spPr" | "grpSpPr"))?;
            if x.child("xfrm").is_none() {
                x.children.insert(0, Child::E(Elem::new(0, "a:xfrm")));
            }
            let x = x.child_mut("xfrm")?;
            for (n, k, v) in [("a:ext", ["cx", "cy"], [bbox[2], bbox[3]]), ("a:off", ["x", "y"], [bbox[0], bbox[1]])] {
                x.remove(n.split_once(':')?.1);
                let mut e = Elem::new(0, n);
                e.set_attr(k[0], &emu(v[0]).to_string());
                e.set_attr(k[1], &emu(v[1]).to_string());
                x.children.insert(0, Child::E(e));
            }
            all.children.push(Child::E(o));
        }
        // Links inside the document lead nowhere in another place.
        let external = |id: &str| m.links.iter().any(|l| l.0 == id) || rels.get(id).is_some_and(|r| r.external && r.kind == "hyperlink");
        all.walk_mut(&mut |e| e.children.retain(|c| !matches!(c, Child::E(l) if l.local().starts_with("hlink") && !l.attr("r:id").is_some_and(|i| external(&i)))));
        let mut used: Vec<String> = vec![];
        all.walk(&mut |e| used.extend(e.attributes().into_iter().filter(|a| a.0.starts_with("r:") && !a.1.is_empty()).map(|a| a.1)));
        used.sort();
        used.dedup();
        let (mut pictures, mut links, mut charts) = (vec![], m.links, vec![]);
        for id in used.into_iter().filter(|id| !links.iter().any(|l| l.0 == *id)).collect::<Vec<_>>() {
            let r = rels.get(&id)?;
            match (r.kind.as_str(), r.external) {
                // A picture that is outside too: its `a:blip` says that it is one.
                ("hyperlink" | "image", true) => links.push((id, r.target.clone())),
                ("image", false) => {
                    let b = self.q.part(&r.target).ok()?;
                    // The picture of what only this program sees goes as anybody sees it.
                    let (ext, b) = match ooxml::stand_in::of(&b) {
                        Some(_) => ("png".to_string(), ooxml::stand_in::now(&b)?.to_vec()),
                        None => (r.target.rsplit_once('.')?.1.to_ascii_lowercase(), b),
                    };
                    pictures.push((id, ext, b));
                }
                ("chart" | "chartEx", false) => {
                    let (xml, book) = self.chart_alone(&r.target)?;
                    charts.push((id, xml, book));
                }
                _ => return None,
            }
        }
        let mut xml = String::new();
        all.elems().for_each(|e| e.write(&mut xml));
        let theme = self.q.relationships(&self.part).into_values().find(|r| r.kind == "theme" && !r.external).and_then(|r| self.q.part(&r.target).ok());
        Some(SlideShapes { xml, pictures, links, charts, theme })
    }
    fn figure_for_slides(&self, f: &Elem, who: Option<&Elem>, m: &mut Making, depth: usize) -> Option<Elem> {
        m.count += 1;
        if m.count > MAX_FIGURES || depth > MAX_DEPTH {
            return None;
        }
        let who = who.or_else(|| f.child("cNvPr")).or_else(|| f.child("nvPicPr").and_then(|n| n.child("cNvPr")));
        let mut named = Elem::new(0, "p:cNvPr");
        m.numbers.extend(who.and_then(|w| w.attr("id")).map(|id| (id, m.count.to_string())));
        named.set_attr("id", &m.count.to_string());
        named.set_attr("name", &who.and_then(|w| w.attr("name")).unwrap_or_default());
        for k in ["descr", "title", "hidden"] {
            if let Some(v) = who.and_then(|w| w.attr(k)) {
                named.set_attr(k, &v);
            }
        }
        named.children = who.into_iter().flat_map(|w| w.elems()).filter_map(|e| drawing_ml(e, &m.ns)).map(Child::E).collect();
        let head = |n: &str, own: Elem, named: Elem| with(n, vec![named, own, Elem::new(0, "p:nvPr")]);
        // The same one of theirs, with the name that it has in a slide.
        let same = |e: &Elem, n: &str| {
            let mut o = Elem::new(0, n);
            attributes(e, &mut o, &|_| None);
            o.children = e.elems().filter_map(|x| drawing_ml(x, &m.ns)).map(Child::E).collect();
            o
        };
        match f.local() {
            "pic" => Some(with("p:pic", vec![head("p:nvPicPr", Elem::new(0, "p:cNvPicPr"), named), same(f.child("blipFill")?, "p:blipFill"), same(f.child("spPr")?, "p:spPr")])),
            "graphicFrame" => {
                let chart = f.child("graphic")?.child("graphicData")?.child("chart")?.attr("id")?;
                let data = ooxml::chart::parts::data_of(&Default::default(), &chart);
                let read = Tree::read(format!("<x xmlns:a=\"{A}\"><a:graphic>{data}</a:graphic></x>").as_bytes()).ok()?;
                let mut o = with("p:graphicFrame", vec![head("p:nvGraphicFramePr", Elem::new(0, "p:cNvGraphicFramePr"), named), same(f.child("xfrm")?, "p:xfrm")]);
                o.children.extend(read.root.children);
                Some(o)
            }
            "wgp" | "grpSp" => {
                let mut o = with("p:grpSp", vec![head("p:nvGrpSpPr", Elem::new(0, "p:cNvGrpSpPr"), named), same(f.child("grpSpPr")?, "p:grpSpPr")]);
                for x in f.elems().filter(|x| !matches!(x.local(), "cNvPr" | "cNvGrpSpPr" | "grpSpPr" | "extLst")) {
                    o.children.push(Child::E(self.figure_for_slides(x, None, m, depth + 1)?));
                }
                Some(o)
            }
            "wsp" => {
                if f.child("linkedTxbx").is_some() || f.child("txbx").is_some_and(|t| t.attr("id").is_some()) {
                    return None;
                }
                let body = f.child("bodyPr");
                // The paint of its letters is not said here.
                if body.and_then(|b| b.child("prstTxWarp")).is_some_and(|w| w.attr("prst").as_deref() != Some("textNoShape")) {
                    return None;
                }
                let text = f.child("txbx").and_then(|t| t.child("txbxContent"));
                let line = f.child("cNvCnPr").is_some() && text.is_none();
                let (name, nv, own) = if line { ("p:cxnSp", "p:nvCxnSpPr", "p:cNvCxnSpPr") } else { ("p:sp", "p:nvSpPr", "p:cNvSpPr") };
                let mut own = Elem::new(0, own);
                if f.child("cNvSpPr").and_then(|c| c.attr("txBox")).as_deref() == Some("1") {
                    own.set_attr("txBox", "1");
                }
                if let Some(c) = f.child("cNvCnPr").filter(|_| line) {
                    own.children = c.elems().filter(|e| e.is("stCxn") || e.is("endCxn")).filter_map(|e| drawing_ml(e, &m.ns)).map(Child::E).collect();
                }
                let mut o = with(name, vec![head(nv, own, named), same(f.child("spPr")?, "p:spPr")]);
                if let Some(s) = f.child("style") {
                    o.children.push(Child::E(same(s, "p:style")));
                }
                if let Some(t) = text {
                    let mut b = with("p:txBody", vec![body.map_or_else(|| Elem::new(0, "a:bodyPr"), |b| same(b, "a:bodyPr")), Elem::new(0, "a:lstStyle")]);
                    let over = background(f, &m.theme);
                    let mut xml = String::new();
                    self.text_for_slides(t, over, m, &mut xml)?;
                    let read = Tree::read(format!("<x xmlns:a=\"{A}\" xmlns:r=\"{RNS}\">{xml}</x>").as_bytes()).ok()?;
                    b.children.extend(read.root.children);
                    o.children.push(Child::E(b));
                }
                Some(o)
            }
            _ => None,
        }
    }
    /// The paragraphs of a text box. `None` if there is something else than text in it.
    fn text_for_slides(&self, t: &Elem, over: Option<Color>, m: &mut Making, o: &mut String) -> Option<()> {
        let v: Vec<&Elem> = t.elems().filter(|x| !matches!(x.local(), "bookmarkStart" | "bookmarkEnd" | "proofErr")).collect();
        for x in &v {
            let p = Some(x).filter(|x| x.is("p")).and_then(|x| self.paragraph(x.id))?;
            let q = &p.prop;
            if q.drop_cap.is_some() || q.background.is_some() || q.borders.iter().any(Option::is_some) {
                return None;
            }
            let algn = match q.align {
                Align::Left => "l",
                Align::Center => "ctr",
                Align::Right => "r",
                Align::Justified | Align::JustifiedCenter => "just",
                Align::JustifiedAll => "dist",
            };
            let _ = write!(o, "<a:p><a:pPr marL=\"{}\" marR=\"{}\" indent=\"{}\" algn=\"{algn}\"{}>", emu(q.left.clamp(0., 4000.)), emu(q.right.clamp(0., 4000.)), emu(q.first_line.clamp(-4000., 4000.)), if q.rtl { " rtl=\"1\"" } else { "" });
            match q.line_spacing.as_multiple() {
                LineRule::Multiple(k) => write!(o, "<a:lnSpc><a:spcPct val=\"{}\"/></a:lnSpc>", (k.clamp(0.1, 100.) * 100_000.) as i64),
                LineRule::Exact(k) => write!(o, "<a:lnSpc><a:spcPts val=\"{}\"/></a:lnSpc>", (k.clamp(0., 1584.) * 100.) as i64),
                LineRule::AtLeast(_) | LineRule::Added(_) => write!(o, "<a:lnSpc><a:spcPct val=\"100000\"/></a:lnSpc>"),
            }.ok()?;
            for (n, k) in [("Bef", q.before), ("Aft", q.after)] {
                let _ = write!(o, "<a:spc{n}><a:spcPts val=\"{}\"/></a:spc{n}>", (k.clamp(0., 1584.) * 100.) as i64);
            }
            let mark = p.list_mark();
            // A bullet is one here too; a number is written, as it counts with those of the document.
            let bullet = mark.filter(|k| k.number.0 == k.number.1 && k.text.trim().chars().count() == 1);
            match bullet {
                Some(k) => write!(o, "<a:buFont typeface=\"{}\"/><a:buChar char=\"{}\"/>", ooxml::tree::escape(&k.prop.font), ooxml::tree::escape(k.text.trim())),
                None => write!(o, "<a:buNone/>"),
            }.ok()?;
            if !q.tabs.is_empty() {
                *o += "<a:tabLst>";
                for t in &q.tabs {
                    let _ = write!(o, "<a:tab pos=\"{}\" algn=\"l\"/>", emu(t.pos.clamp(0., 4000.)));
                }
                *o += "</a:tabLst>";
            }
            *o += "</a:pPr>";
            let color = |c: &PropC| c.color.unwrap_or_else(|| if c.background.or(over).is_some_and(is_dark) { 0xFF_FFFF } else { 0 });
            let run = |text: &str, c: &PropC, link: Option<&str>, o: &mut String| {
                let _ = write!(o, "<a:r>{}<a:t>{}</a:t></a:r>", letters(c, "rPr", color(c), link), ooxml::tree::escape(text));
            };
            if let (None, Some(k)) = (bullet, mark) {
                run(&format!("{}{}", k.text, if k.tab { "\t" } else if k.space { " " } else { "" }), &k.prop, None, o);
            }
            for r in &p.chunks {
                let c = &r.prop;
                if c.hidden || c.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted) {
                    continue;
                }
                match &r.content {
                    RunContent::Text(s) => {
                        let link = c.link.as_deref().filter(|l| l.contains(':') && !l.starts_with('#')).map(|l| {
                            m.links.iter().find(|k| k.0.starts_with("rIdText") && k.1 == l).map(|k| k.0.clone()).unwrap_or_else(|| {
                                m.links.push((format!("rIdText{}", m.links.len()), l.into()));
                                m.links.last().map(|k| k.0.clone()).unwrap_or_default()
                            })
                        });
                        run(s, c, link.as_deref(), o);
                    }
                    RunContent::Tab => run("\t", c, None, o),
                    RunContent::LineBreak => {
                        let _ = write!(o, "<a:br>{}</a:br>", letters(c, "rPr", color(c), None));
                    }
                    RunContent::Gone(_) => {}
                    _ => return None,
                }
            }
            let _ = write!(o, "{}</a:p>", letters(&p.end, "endParaRPr", color(&p.end), None));
        }
        Some(())
    }
}
/// The colour behind the text of a shape, if it is one.
fn background(f: &Elem, theme: &ooxml::theme::Theme) -> Option<Color> {
    let p = f.child("spPr")?;
    let own = p.elems().find(|x| matches!(x.local(), "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill"));
    match own {
        Some(c) => Some(c).filter(|c| c.is("solidFill")).and_then(|c| theme.color_dml(&c.to_node())),
        None => f.child("style")?.child("fillRef").filter(|r| r.attr("idx").as_deref() != Some("0")).and_then(|r| theme.color_dml(&r.to_node())),
    }
}
/// As the automatic colour of the letters looks at it.
fn is_dark(c: Color) -> bool {
    ooxml::shade::is_dark(c, 1.)
}
/// How the letters are, all said.
fn letters(c: &PropC, name: &str, color: Color, link: Option<&str>) -> String {
    let mut o = format!("<a:{name}");
    if let Some(l) = crate::lang::name(c.lang) {
        let _ = write!(o, " lang=\"{}\"", ooxml::tree::escape(&l));
    }
    let _ = write!(o, " sz=\"{}\" b=\"{}\" i=\"{}\" u=\"{}\" strike=\"{}\"", (c.size.clamp(1., 4000.) * 100.).round() as i64, c.bold as u8, c.italic as u8, c.underline.map_or("none", Underline::drawing_name), if c.double_strike { "dblStrike" } else if c.strike { "sngStrike" } else { "noStrike" });
    if c.caps || c.small_caps {
        o += if c.caps { " cap=\"all\"" } else { " cap=\"small\"" };
    }
    if c.char_spacing != 0. {
        let _ = write!(o, " spc=\"{}\"", (c.char_spacing.clamp(-400., 400.) * 100.) as i64);
    }
    let _ = write!(o, " baseline=\"{}\"><a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", match c.position { 1.. => 30_000, 0 => 0, _ => -25_000 }, color & 0xFF_FFFF);
    if let Some(b) = c.background {
        let _ = write!(o, "<a:highlight><a:srgbClr val=\"{:06X}\"/></a:highlight>", b & 0xFF_FFFF);
    }
    let _ = write!(o, "<a:latin typeface=\"{0}\"/><a:cs typeface=\"{1}\"/>", ooxml::tree::escape(&c.font), ooxml::tree::escape(c.cs_font.as_deref().unwrap_or(&c.font)));
    if let Some(l) = link {
        let _ = write!(o, "<a:hlinkClick r:id=\"{l}\"/>");
    }
    o + &format!("</a:{name}>")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:d="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;
    /// A shape whose DrawingML has another prefix, and what this makes of it.
    fn made(fill: &str, text: &str) -> Option<SlideShapes> {
        let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let part = q.primary().unwrap();
        let d = format!(r#"<w:drawing><wp:inline><wp:extent cx="1270000" cy="635000"/><wp:docPr id="7" name="A &amp; B" descr="About"/><d:graphic><d:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><d:xfrm rot="600000"><d:off x="5" y="5"/><d:ext cx="1" cy="1"/></d:xfrm><d:prstGeom prst="ellipse"><d:avLst/></d:prstGeom>{fill}</wps:spPr><wps:txbx><w:txbxContent>{text}</w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></d:graphicData></d:graphic></wp:inline></w:drawing>"#);
        q.set(&part, format!("<w:document {NS}><w:body><w:p><w:r>{d}</w:r></w:p></w:body></w:document>").into_bytes());
        let mut e = Editor::from_package(q).unwrap();
        let mut id = 0;
        e.tree.root.walk(&mut |x| if x.is("drawing") { id = x.id });
        e.for_slides(&[(id, [10., 20., 100., 50.])])
    }
    #[test]
    fn a_shape_says_all_that_its_text_is() {
        let text = r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val="40"/></w:rPr><w:t>big</w:t></w:r><w:r><w:br/><w:t>a &lt; b</w:t></w:r></w:p>"#;
        let s = made(r#"<d:solidFill><d:srgbClr val="000080"/></d:solidFill>"#, text).unwrap();
        let x = &s.xml;
        assert!(x.contains(r#"name="A &amp; B" descr="About""#) && !x.contains("<d:") && !x.contains("wps:"), "{x}");
        assert!(x.contains(r#"<a:xfrm rot="600000"><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm>"#), "{x}");
        assert!(x.contains(r#"algn="ctr""#) && x.contains(r#"sz="2000" b="1""#) && x.contains("<a:br>") && x.contains("a &lt; b"), "{x}");
        // An automatic colour is the one that is seen: white over what is dark.
        assert!(x.contains(r#"<a:srgbClr val="FFFFFF"/>"#));
        assert!(made(r#"<d:solidFill><d:srgbClr val="FFFFC0"/></d:solidFill>"#, text).unwrap().xml.contains(r#"<a:srgbClr val="000000"/>"#));
        // With what a slide would not have, it is a picture.
        assert!(made("", r#"<w:tbl><w:tblGrid><w:gridCol w:w="900"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>"#).is_none());
        assert!(made("", r#"<w:p><w:r><w:t>page </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#).is_none());
    }
    /// A line of a group is still glued to the shapes that go with it.
    #[test]
    fn a_line_glued_in_a_group() {
        let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let part = q.primary().unwrap();
        let one = |id: u32, nv: &str| format!(r#"<wps:wsp><wps:cNvPr id="{id}" name="s{id}"/>{nv}<wps:spPr><d:xfrm><d:off x="0" y="0"/><d:ext cx="9" cy="9"/></d:xfrm><d:prstGeom prst="rect"><d:avLst/></d:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp>"#);
        let line = one(23, r#"<wps:cNvCnPr><d:stCxn id="21" idx="3"/><d:endCxn id="99" idx="1"/></wps:cNvCnPr>"#);
        let d = format!(r#"<w:drawing><wp:inline><wp:extent cx="1270000" cy="635000"/><wp:docPr id="7" name="G"/><d:graphic><d:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:wgp xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:cNvGrpSpPr/><wpg:grpSpPr><d:xfrm><d:off x="0" y="0"/><d:ext cx="9" cy="9"/><d:chOff x="0" y="0"/><d:chExt cx="9" cy="9"/></d:xfrm></wpg:grpSpPr>{line}{}</wpg:wgp></d:graphicData></d:graphic></wp:inline></w:drawing>"#, one(21, "<wps:cNvSpPr/>"));
        q.set(&part, format!("<w:document {NS}><w:body><w:p><w:r>{d}</w:r></w:p></w:body></w:document>").into_bytes());
        let mut e = Editor::from_package(q).unwrap();
        let mut id = 0;
        e.tree.root.walk(&mut |x| if x.is("drawing") { id = x.id });
        let x = e.for_slides(&[(id, [0., 0., 100., 50.])]).unwrap().xml;
        let to = x.split("<a:stCxn id=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or_else(|| panic!("{x}"));
        assert!(x.contains(&format!("<p:cNvPr id=\"{to}\" name=\"s21\"")) && !x.contains("endCxn"), "{x}");
    }
}
