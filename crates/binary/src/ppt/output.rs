//! Writes the presentation read from a .ppt as PPTX: one master with its layout for each
//! legacy master, slides with explicit shapes (not inheriting from placeholders) and notes.
use super::extras;
use super::links::{self, Click};
use super::table::Table;
use super::{rgb, Cf, Doc, Styles, Shape, Pf, Fill, Text};
use crate::art;
use crate::doc::image::blip_;
use crate::write::{xml_escape, Zip};
use crate::reading::{u16_, u32_};
use crate::{Converted, ConvResult};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const GROUP: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
const CLR_MAP: &str = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;

type Rels = Vec<(&'static str, String)>;

struct Writer<'d, 'a> {
    d: &'d Doc<'a>,
    /// Image from the store already written: its name in `media`, or `None` if it cannot be shown.
    media: HashMap<u32, Option<String>>,
    /// The same for those that a shape keeps, by where they are in the file: a footer is on every slide.
    own: HashMap<(usize, usize), Option<String>>,
    /// How many are written.
    pictures: usize,
    z: Zip,
    warnings: Vec<String>,
    fields: usize,
    /// The clicks of this slide already written: many letters may share a long address.
    clicks: HashMap<Click, String>,
    /// Language of the text that does not say its own.
    usual: Cow<'static, str>,
}

pub fn pptx(d: &Doc) -> ConvResult {
    let usual: Cow<'static, str> = d.language.map_or_else(|| ooxml::text_language().to_string().into(), Cow::Borrowed);
    let mut e = Writer { d, media: HashMap::new(), own: HashMap::new(), pictures: 0, z: Zip::new(), warnings: d.warnings.clone(), fields: 0, clicks: HashMap::new(), usual };
    let mut kinds = String::from(HEADER);
    kinds.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="bmp" ContentType="image/bmp"/><Default Extension="emf" ContentType="image/x-emf"/><Default Extension="wmf" ContentType="image/x-wmf"/><Default Extension="tiff" ContentType="image/tiff"/>"#);
    let kind = |t: &mut String, p: &str, c: &str| {
        let _ = write!(t, "<Override PartName=\"/ppt/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.{c}+xml\"/>");
    };
    kind(&mut kinds, "presentation.xml", "presentationml.presentation.main");
    kind(&mut kinds, "theme/theme1.xml", "theme");
    e.z.set("ppt/theme/theme1.xml", theme(&d.masters[0].outline).as_bytes())?;
    let mut prels: Rels = vec![];
    let mut master_ids = String::new();
    for (k, p) in d.masters.iter().enumerate() {
        let n = k + 1;
        kind(&mut kinds, &format!("slideMasters/slideMaster{n}.xml"), "presentationml.slideMaster");
        kind(&mut kinds, &format!("slideLayouts/slideLayout{n}.xml"), "presentationml.slideLayout");
        e.clicks.clear();
        let mut r: Rels = vec![("slideLayout", format!("../slideLayouts/slideLayout{n}.xml")), ("theme", "../theme/theme1.xml".into())];
        let mut o = format!("{HEADER}<p:sldMaster {NS}><p:cSld>");
        e.background(&mut o, &mut r, Some(&p.background), &p.outline);
        let _ = write!(o, "<p:spTree>{GROUP}");
        let mut id = 2;
        for f in p.shapes.iter().filter(|f| f.placeholder.is_none()) {
            e.shape(&mut o, &mut r, f, &p.styles, &p.outline, &mut id);
        }
        let _ = write!(o, "</p:spTree></p:cSld>{CLR_MAP}<p:sldLayoutIdLst><p:sldLayoutId id=\"{}\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>", 2147483649u64 + 2 * k as u64);
        e.z.set(&format!("ppt/slideMasters/slideMaster{n}.xml"), o.as_bytes())?;
        put_rels(&mut e.z, &format!("ppt/slideMasters/_rels/slideMaster{n}.xml.rels"), &r)?;
        let called = ooxml::word("En blanco");
        e.z.set(&format!("ppt/slideLayouts/slideLayout{n}.xml"), format!("{HEADER}<p:sldLayout {NS} type=\"blank\"><p:cSld name=\"{called}\"><p:spTree>{GROUP}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>").as_bytes())?;
        put_rels(&mut e.z, &format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"), &vec![("slideMaster", format!("../slideMasters/slideMaster{n}.xml"))])?;
        prels.push(("slideMaster", format!("slideMasters/slideMaster{n}.xml")));
        let _ = write!(master_ids, "<p:sldMasterId id=\"{}\" r:id=\"rId{}\"/>", 2147483648u64 + 2 * k as u64, prels.len());
    }
    let mut ids = String::new();
    let mut who = links::Authors::default();
    for (k, s) in d.slides.iter().enumerate() {
        let n = k + 1;
        kind(&mut kinds, &format!("slides/slide{n}.xml"), "presentationml.slide");
        let p = &d.masters[s.master];
        e.clicks.clear();
        let mut r: Rels = vec![("slideLayout", format!("../slideLayouts/slideLayout{}.xml", s.master + 1))];
        let mut o = format!("{HEADER}<p:sld {NS}{}{}><p:cSld>", if s.hidden { " show=\"0\"" } else { "" }, if s.show_master { "" } else { " showMasterSp=\"0\"" });
        e.background(&mut o, &mut r, s.background.as_ref(), &s.outline);
        let _ = write!(o, "<p:spTree>{GROUP}");
        let mut id = 2;
        for f in s.shapes.iter().chain(&s.footers) {
            e.shape(&mut o, &mut r, f, &p.styles, &s.outline, &mut id);
        }
        let _ = write!(o, "</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>{}</p:sld>", transition(s.show));
        if !s.notes.is_empty() {
            kind(&mut kinds, &format!("notesSlides/notesSlide{n}.xml"), "presentationml.notesSlide");
            r.push(("notesSlide", format!("../notesSlides/notesSlide{n}.xml")));
            let called = ooxml::word("Notas");
            let mut x = format!("{HEADER}<p:notes {NS}><p:cSld><p:spTree>{GROUP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"{called}\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>");
            for l in s.notes.lines() {
                let _ = write!(x, "<a:p><a:r><a:rPr lang=\"{}\"/><a:t>", e.usual);
                xml_escape(&mut x, l);
                x.push_str("</a:t></a:r></a:p>");
            }
            x.push_str("</p:txBody></p:sp></p:spTree></p:cSld></p:notes>");
            e.z.set(&format!("ppt/notesSlides/notesSlide{n}.xml"), x.as_bytes())?;
            put_rels(&mut e.z, &format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"), &vec![("slide", format!("../slides/slide{n}.xml")), ("notesMaster", "../notesMasters/notesMaster1.xml".into())])?;
        }
        if !s.comments.is_empty() {
            kind(&mut kinds, &format!("comments/comment{n}.xml"), "presentationml.comments");
            r.push(("comments", format!("../comments/comment{n}.xml")));
            e.z.set(&format!("ppt/comments/comment{n}.xml"), links::comments_xml(HEADER, &s.comments, &mut who).as_bytes())?;
        }
        e.z.set(&format!("ppt/slides/slide{n}.xml"), o.as_bytes())?;
        put_rels(&mut e.z, &format!("ppt/slides/_rels/slide{n}.xml.rels"), &r)?;
        prels.push(("slide", format!("slides/slide{n}.xml")));
        let _ = write!(ids, "<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + k, prels.len());
    }
    prels.push(("theme", "theme/theme1.xml".into()));
    if !who.list.is_empty() {
        kind(&mut kinds, "commentAuthors.xml", "presentationml.commentAuthors");
        prels.push(("commentAuthors", "commentAuthors.xml".into()));
        e.z.set("ppt/commentAuthors.xml", links::authors_xml(HEADER, &who).as_bytes())?;
    }
    // PowerPoint repairs a presentation with notes and without their master.
    let mut notes = String::new();
    if d.slides.iter().any(|s| !s.notes.is_empty()) {
        kind(&mut kinds, "notesMasters/notesMaster1.xml", "presentationml.notesMaster");
        kind(&mut kinds, "theme/theme2.xml", "theme");
        e.z.set("ppt/theme/theme2.xml", theme(&d.masters[0].outline).as_bytes())?;
        let place = |x, y, w, h| format!("<p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>");
        let (slide, body) = (ooxml::word("Imagen de la diapositiva"), ooxml::word("Notas"));
        let x = format!(
            "{HEADER}<p:notesMaster {NS}><p:cSld><p:spTree>{GROUP}\
<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"{slide}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\" idx=\"2\"/></p:nvPr></p:nvSpPr>{}</p:sp>\
<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"{body}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr>{}<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"{}\"/></a:p></p:txBody></p:sp>\
</p:spTree></p:cSld>{CLR_MAP}<p:notesStyle><a:lvl1pPr><a:defRPr sz=\"1200\"/></a:lvl1pPr></p:notesStyle></p:notesMaster>",
            place(685_800, 1_143_000, 5_486_400, 3_086_100),
            place(685_800, 4_400_550, 5_486_400, 3_600_450),
            e.usual
        );
        e.z.set("ppt/notesMasters/notesMaster1.xml", x.as_bytes())?;
        put_rels(&mut e.z, "ppt/notesMasters/_rels/notesMaster1.xml.rels", &vec![("theme", "../theme/theme2.xml".into())])?;
        prels.push(("notesMaster", "notesMasters/notesMaster1.xml".into()));
        notes = format!("<p:notesMasterIdLst><p:notesMasterId r:id=\"rId{}\"/></p:notesMasterIdLst>", prels.len());
    }
    let list = if ids.is_empty() { String::new() } else { format!("<p:sldIdLst>{ids}</p:sldIdLst>") };
    let x = format!("{HEADER}<p:presentation {NS}><p:sldMasterIdLst>{master_ids}</p:sldMasterIdLst>{notes}{list}<p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>", d.width, d.height);
    e.z.set("ppt/presentation.xml", x.as_bytes())?;
    put_rels(&mut e.z, "ppt/_rels/presentation.xml.rels", &prels)?;
    kinds.push_str("</Types>");
    e.z.set("[Content_Types].xml", kinds.as_bytes())?;
    e.z.set("_rels/.rels", format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>").as_bytes())?;
    let Writer { z, warnings, .. } = e;
    Ok(Converted { bytes: z.end()?, warnings })
}

fn put_rels(z: &mut Zip, n: &str, r: &Rels) -> Result<(), String> {
    let mut o = format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (k, (t, d)) in r.iter().enumerate() {
        let _ = write!(o, "<Relationship Id=\"rId{}\" Type=\"{REL}{t}\" Target=\"", k + 1);
        xml_escape(&mut o, d);
        o.push_str(if *t == "hyperlink" { "\" TargetMode=\"External\"/>" } else { "\"/>" });
    }
    o.push_str("</Relationships>");
    z.set(n, o.as_bytes())
}

fn warning(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

fn theme(e: &[u32; 8]) -> String {
    let c = |n: &str, v: u32| format!("<a:{n}><a:srgbClr val=\"{v:06X}\"/></a:{n}>");
    let outline = [c("dk1", e[1]), c("lt1", e[0]), c("dk2", e[3]), c("lt2", e[2]), c("accent1", e[4]), c("accent2", e[5]), c("accent3", e[6]), c("accent4", e[7]), c("accent5", 0x4BACC6), c("accent6", 0xF79646), c("hlink", e[6]), c("folHlink", e[7])].concat();
    let plain = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = "<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>";
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!("{HEADER}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Office\"><a:themeElements><a:clrScheme name=\"PowerPoint 97\">{outline}</a:clrScheme><a:fontScheme name=\"Office\"><a:majorFont><a:latin typeface=\"Arial\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Arial\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Office\"><a:fillStyleLst>{0}{0}{0}</a:fillStyleLst><a:lnStyleLst>{1}{1}{1}</a:lnStyleLst><a:effectStyleLst>{2}{2}{2}</a:effectStyleLst><a:bgFillStyleLst>{0}{0}{0}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>", plain, line, effect)
}

/// Master paragraph and character properties for a text type and level.
fn from_master(e: &Styles, kind: u32, level: u16) -> (Pf, Cf) {
    let title = matches!(kind, 0 | 6);
    let body = matches!(kind, 1 | 5 | 7 | 8);
    let size = if title { 44 } else if body { [32, 28, 24, 20, 20][level as usize % 5] } else { 18 };
    let mut pf = Pf { align: Some(if title { 1 } else { 0 }), ..Default::default() };
    let mut cf = Cf { size: Some(size), font: Some(0), color: Some(0x0800_0000 | if title { 3 } else { 1 }), ..Default::default() };
    let parent = match kind {
        6 => Some(0),
        5 | 7 | 8 => Some(1),
        _ => None,
    };
    for t in parent.into_iter().chain([kind]) {
        if let Some(Some((p, c))) = e.get(t as usize).and_then(|n| n.get(level as usize)) {
            pf.overlay(p);
            cf.overlay(c);
        }
    }
    (pf, cf)
}

/// A colour that may let what is behind be seen.
fn see_through(o: &mut String, c: Option<u32>, alpha: Option<f64>) {
    match (c, alpha.filter(|a| *a < 0.999)) {
        (Some(c), Some(a)) => {
            let _ = write!(o, "<a:solidFill><a:srgbClr val=\"{c:06X}\"><a:alpha val=\"{}\"/></a:srgbClr></a:solidFill>", (a.max(0.) * 100_000.) as u32);
        }
        _ => fill_color(o, c),
    }
}

fn fill_color(o: &mut String, c: Option<u32>) {
    if let Some(c) = c {
        let _ = write!(o, "<a:solidFill><a:srgbClr val=\"{c:06X}\"/></a:solidFill>");
    }
}

/// PowerPoint spacing: positive, percentage; negative, master units (8 per point).
fn space(o: &mut String, et: &str, v: Option<i16>) {
    match v {
        Some(v) if v > 0 => {
            let _ = write!(o, "<a:{et}><a:spcPct val=\"{}\"/></a:{et}>", v as i32 * 1000);
        }
        Some(v) if v < 0 => {
            let _ = write!(o, "<a:{et}><a:spcPts val=\"{}\"/></a:{et}>", -(v as i32) * 100 / 8);
        }
        _ => {}
    }
}

impl Writer<'_, '_> {
    /// Name in `media` of an image from the store (1 = the first), writing it the first time.
    fn middle(&mut self, pib: u32) -> Option<String> {
        if let Some(m) = self.media.get(&pib) {
            return m.clone();
        }
        let d = self.d;
        let n = self.save(d.blips.get((pib as usize).wrapping_sub(1)).ok_or("una imagen no se encontró").and_then(|&(pos, fbse)| {
            let p = pos as usize;
            if pos != u32::MAX && p + 8 <= d.photos.len() {
                let end = p.saturating_add(8 + u32_(d.photos, p + 4) as usize).min(d.photos.len());
                blip_(&d.photos[p..end])
            } else {
                blip_(fbse.get(36 + *fbse.get(33).unwrap_or(&0) as usize..).unwrap_or(&[]))
            }
        }));
        self.media.insert(pib, n.clone());
        n
    }
    /// What a click does, or nothing if it is not kept.
    fn click(&mut self, r: &mut Rels, c: Option<Click>) -> String {
        let Some(c) = c else { return String::new() };
        if let Some(x) = self.clicks.get(&c) {
            return x.clone();
        }
        let d = self.d;
        let made = links::xml(c, &d.links, &d.places, &mut |kind, target| {
            r.push((kind, target));
            r.len()
        });
        let x = made.unwrap_or_else(|()| {
            warning(&mut self.warnings, "algunas acciones de los enlaces se pierden (al pasar el ratón, macros, programas o pases personalizados)");
            String::new()
        });
        self.clicks.insert(c, x.clone());
        x
    }
    fn save(&mut self, r: Result<(Vec<u8>, &'static str), &'static str>) -> Option<String> {
        match r {
            Ok((b, ext)) => {
                self.pictures += 1;
                let n = format!("imagen{}.{ext}", self.pictures);
                self.z.set(&format!("ppt/media/{n}"), &b).ok().map(|_| n)
            }
            Err(a) => {
                warning(&mut self.warnings, a);
                None
            }
        }
    }

    fn blip(&mut self, o: &mut String, r: &mut Rels, pib: u32, et: &str) -> bool {
        let Some(n) = self.middle(pib) else { return false };
        Self::blip_of(o, r, &n, et);
        true
    }
    fn blip_of(o: &mut String, r: &mut Rels, n: &str, et: &str) {
        r.push(("image", format!("../media/{n}")));
        let _ = write!(o, "<{et}><a:blip r:embed=\"rId{}\"/><a:stretch><a:fillRect/></a:stretch></{et}>", r.len());
    }

    fn background(&mut self, o: &mut String, r: &mut Rels, f: Option<&Fill>, scheme: &[u32; 8]) {
        let mut x = String::new();
        match f {
            Some(Fill::Color(c)) => fill_color(&mut x, rgb(*c, scheme).or(Some(scheme[0]))),
            Some(f @ (Fill::Image(..) | Fill::Own(..))) => _ = self.picture_fill(&mut x, r, f, None),
            Some(Fill::Pattern(p)) => pattern(&mut x, p, scheme),
            Some(Fill::Gradient(p)) => x = art::fill(p, &|v| rgb(v, scheme), scheme[0]),
            _ => {}
        }
        if !x.is_empty() {
            let _ = write!(o, "<p:bg><p:bgPr>{x}<a:effectLst/></p:bgPr></p:bg>");
        }
    }

    fn shape(&mut self, o: &mut String, r: &mut Rels, f: &Shape, styles: &Styles, scheme: &[u32; 8], id: &mut usize) {
        let n = *id;
        *id += 1;
        if let Some(t) = &f.table {
            return self.table(o, r, f, t, styles, scheme, n);
        }
        // What a click does goes inside what it is called.
        let click = self.click(r, f.click);
        let end = if click.is_empty() { "/>".into() } else { format!(">{click}</p:cNvPr>") };
        let mut xfrm = String::from("<a:xfrm");
        if f.rotation != 0 {
            let _ = write!(xfrm, " rot=\"{}\"", f.rotation);
        }
        if f.flips.0 {
            xfrm.push_str(" flipH=\"1\"");
        }
        if f.flips.1 {
            xfrm.push_str(" flipV=\"1\"");
        }
        let _ = write!(xfrm, "><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", f.x, f.y, f.w.max(0), f.h.max(0));
        if let Some(pib) = f.image {
            let mut b = String::new();
            if self.blip(&mut b, r, pib, "p:blipFill") {
                // What is cropped goes between the picture and how it fills the frame.
                let mut b = b.replacen("<a:stretch>", &format!("{}<a:stretch>", art::crop(&f.art)), 1);
                let level = |id| f.art.get(id).map(|v| v as i32 as i64);
                let mut look = art::light(level(0x108), level(0x109));
                if f.art.flag(0x13F, 4) == Some(true) {
                    look.insert_str(0, "<a:grayscl/>");
                } else if f.art.flag(0x13F, 2) == Some(true) {
                    look.insert_str(0, "<a:biLevel thresh=\"50000\"/>");
                }
                in_blip(&mut b, &look);
                let _ = write!(o, "<p:pic><p:nvPicPr><p:cNvPr id=\"{n}\"{}{end}<p:cNvPicPr/><p:nvPr/></p:nvPicPr>{b}<p:spPr>{xfrm}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>", called(f, ooxml::word("Imagen"), n));
                self.line(o, f, scheme);
                o.push_str(&art::shadow(&f.art, &|v| rgb(v, scheme)));
                o.push_str("</p:spPr></p:pic>");
            }
            return;
        }
        let geom = art::geometry(f.kind, &f.art);
        let _ = write!(o, "<p:sp><p:nvSpPr><p:cNvPr id=\"{n}\"{}{end}<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{xfrm}{geom}", called(f, ooxml::word("Forma"), n));
        self.fill(o, r, f, scheme);
        self.line(o, f, scheme);
        o.push_str(&art::shadow(&f.art, &|v| rgb(v, scheme)));
        o.push_str("</p:spPr>");
        if f.text.as_ref().is_some_and(|t| !t.chars.is_empty()) {
            self.body(o, r, f, styles, scheme, "p:txBody");
        }
        o.push_str("</p:sp>");
    }

    fn fill(&mut self, o: &mut String, r: &mut Rels, f: &Shape, scheme: &[u32; 8]) {
        match &f.fill {
            Fill::Nothing => o.push_str("<a:noFill/>"),
            Fill::Color(c) => see_through(o, rgb(*c, scheme).or(Some(scheme[4])), f.art.fixed(0x182)),
            Fill::Gradient(p) => o.push_str(&art::fill(p, &|v| rgb(v, scheme), scheme[4])),
            Fill::Pattern(p) => pattern(o, p, scheme),
            Fill::Image(..) | Fill::Own(..) => {
                if !self.picture_fill(o, r, &f.fill, f.art.fixed(0x182)) {
                    o.push_str("<a:noFill/>");
                }
            }
        }
    }
    fn picture_fill(&mut self, o: &mut String, r: &mut Rels, f: &Fill, alpha: Option<f64>) -> bool {
        let mut x = String::new();
        let tile = match f {
            Fill::Image(p, tile) if self.blip(&mut x, r, *p, "a:blipFill") => *tile,
            Fill::Own(b, tile) => {
                let place = (b.as_ptr() as usize, b.len());
                let n = match self.own.get(&place) {
                    Some(n) => n.clone(),
                    None => {
                        let n = self.save(blip_(b));
                        self.own.insert(place, n.clone());
                        n
                    }
                };
                let Some(n) = n else { return false };
                Self::blip_of(&mut x, r, &n, "a:blipFill");
                *tile
            }
            _ => return false,
        };
        if tile {
            // A texture is repeated from the corner at its own size.
            let end = x.rfind("<a:stretch>").unwrap_or(x.len());
            x.replace_range(end.., "<a:tile tx=\"0\" ty=\"0\" sx=\"100000\" sy=\"100000\" flip=\"none\" algn=\"tl\"/></a:blipFill>");
        }
        if let Some(a) = alpha.filter(|a| *a < 0.999) {
            in_blip(&mut x, &format!("<a:alphaModFix amt=\"{}\"/>", (a.max(0.) * 100_000.) as u32));
        }
        o.push_str(&x);
        true
    }

    /// The text of a shape or of a cell, with its margins and place.
    fn body(&mut self, o: &mut String, r: &mut Rels, f: &Shape, styles: &Styles, scheme: &[u32; 8], tag: &str) {
        let (anchor, center) = anchor(f);
        let m = f.margins;
        let _ = write!(o, "<{tag}><a:bodyPr wrap=\"{}\" lIns=\"{}\" tIns=\"{}\" rIns=\"{}\" bIns=\"{}\" anchor=\"{anchor}\"{}{} rtlCol=\"0\"><a:noAutofit/></a:bodyPr><a:lstStyle/>", if f.no_wrap { "none" } else { "square" }, m[0], m[1], m[2], m[3], if center { " anchorCtr=\"1\"" } else { "" }, if tag == "p:txBody" { vertical(f) } else { "" });
        match &f.text {
            Some(t) => self.text(o, r, t, styles, scheme),
            None => o.push_str("<a:p/>"),
        }
        let _ = write!(o, "</{tag}>");
    }

    #[allow(clippy::too_many_arguments)]
    fn table(&mut self, o: &mut String, r: &mut Rels, f: &Shape, t: &Table, styles: &Styles, scheme: &[u32; 8], n: usize) {
        let called = ooxml::word("Tabla");
        let _ = write!(
            o,
            "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{n}\" name=\"{called} {n}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></p:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr/><a:tblGrid>",
            f.x, f.y, f.w, f.h
        );
        t.columns.iter().for_each(|w| { let _ = write!(o, "<a:gridCol w=\"{w}\"/>"); });
        o.push_str("</a:tblGrid>");
        for (i, h) in t.rows.iter().enumerate() {
            let _ = write!(o, "<a:tr h=\"{h}\">");
            for j in 0..t.columns.len() {
                let empty = "<a:txBody><a:bodyPr/><a:lstStyle/><a:p/></a:txBody><a:tcPr/></a:tc>";
                let Some(c) = t.grid[i * t.columns.len() + j].map(|k| &t.cells[k]) else {
                    let _ = write!(o, "<a:tc>{empty}");
                    continue;
                };
                o.push_str("<a:tc");
                for (k, v, first) in [("gridSpan", c.columns, j == c.column), ("rowSpan", c.rows, i == c.row)] {
                    if v > 1 && first {
                        let _ = write!(o, " {k}=\"{v}\"");
                    }
                }
                if (i, j) != (c.row, c.column) {
                    let _ = write!(o, "{}{}>{empty}", if j > c.column { " hMerge=\"1\"" } else { "" }, if i > c.row { " vMerge=\"1\"" } else { "" });
                    continue;
                }
                o.push('>');
                let s = &c.shape;
                self.body(o, r, s, styles, scheme, "a:txBody");
                let (anchor, center) = anchor(s);
                let m = s.margins;
                let _ = write!(o, "<a:tcPr marL=\"{}\" marR=\"{}\" marT=\"{}\" marB=\"{}\"{} anchor=\"{anchor}\"{}>", m[0], m[2], m[1], m[3], vertical(s), if center { " anchorCtr=\"1\"" } else { "" });
                for (tag, b) in ["lnL", "lnR", "lnT", "lnB"].iter().zip(c.borders.into_iter().zip(c.dashes)) {
                    match b {
                        (Some((c, w)), dash) => {
                            let _ = write!(o, "<a:{tag} w=\"{}\">", w.clamp(0, 20_116_800));
                            fill_color(o, rgb(c, scheme).or(Some(scheme[1])));
                            let _ = write!(o, "{}</a:{tag}>", art::dash(dash));
                        }
                        (None, _) => { let _ = write!(o, "<a:{tag}><a:noFill/></a:{tag}>"); }
                    }
                }
                self.fill(o, r, s, scheme);
                o.push_str("</a:tcPr></a:tc>");
            }
            o.push_str("</a:tr>");
        }
        o.push_str("</a:tbl></a:graphicData></a:graphic></p:graphicFrame>");
    }

    fn line(&self, o: &mut String, f: &Shape, scheme: &[u32; 8]) {
        match f.line {
            Some((c, w)) => {
                let _ = write!(o, "<a:ln w=\"{}\">", w.clamp(0, 20_116_800));
                see_through(o, rgb(c, scheme).or(Some(scheme[1])), f.art.fixed(0x1C1));
                o.push_str(&art::line_ends(&f.art, f.kind != 0 || matches!(f.fill, Fill::Nothing)));
                o.push_str("</a:ln>");
            }
            None => o.push_str("<a:ln><a:noFill/></a:ln>"),
        }
    }

    fn text(&mut self, o: &mut String, r: &mut Rels, t: &Text, styles: &Styles, scheme: &[u32; 8]) {
        let d = self.d;
        let font = |i: Option<u16>| i.and_then(|i| d.fonts.get(i as usize)).filter(|f| !f.is_empty());
        let n = t.chars.len();
        // Paragraph and character span of each position, advancing both together.
        let (mut ip, mut fp) = (0usize, t.pf.first().map_or(u32::MAX, |p| p.0));
        let (mut ic, mut fc) = (0usize, t.cf.first().map_or(u32::MAX, |c| c.0));
        let (mut il, mut fl) = (0usize, t.languages.first().map_or(u32::MAX, |l| l.0));
        // Its links, with the one that comes next.
        let mut at = 0;
        let mut i = 0;
        while i <= n {
            // A paragraph: from `i` to the next mark (or to the end).
            let end = t.chars[i..].iter().position(|&c| c == 13).map_or(n, |k| i + k);
            while i as u32 >= fp && ip + 1 < t.pf.len() {
                ip += 1;
                fp = fp.saturating_add(t.pf[ip].0);
            }
            let (level, own) = t.pf.get(ip).map_or((0, Pf::default()), |p| (p.1, p.2.clone()));
            let (mut pf, base) = from_master(styles, t.kind, level);
            pf.overlay(&own);
            if let Some((margin, indent)) = t.ruler.get(level as usize) {
                pf.margin = own.margin.or(*margin).or(pf.margin);
                pf.indent = own.indent.or(*indent).or(pf.indent);
            }
            let number = t.number_at(i as u32);
            o.push_str("<a:p><a:pPr");
            if level > 0 {
                let _ = write!(o, " lvl=\"{level}\"");
            }
            let emu = |v: i16| (v as f64 * super::EMU) as i64;
            if let Some(m) = pf.margin {
                let _ = write!(o, " marL=\"{}\"", emu(m));
            }
            if let Some(s) = pf.indent {
                let _ = write!(o, " indent=\"{}\"", emu(s) - pf.margin.map_or(0, emu));
            }
            let align = ["l", "ctr", "r", "just", "dist", "thaiDist", "justLow"].get(pf.align.unwrap_or(0) as usize).copied().unwrap_or("l");
            let _ = write!(o, " algn=\"{align}\">");
            space(o, "lnSpc", pf.line_spacing);
            space(o, "spcBef", pf.before);
            space(o, "spcAft", pf.after);
            if pf.bullet == Some(true) && end > i {
                if pf.own_bullet_color == Some(true) {
                    if let Some(c) = pf.color.and_then(|c| rgb(c, scheme)) {
                        let _ = write!(o, "<a:buClr><a:srgbClr val=\"{c:06X}\"/></a:buClr>");
                    }
                }
                if let Some(s) = pf.size.filter(|s| *s > 0 && pf.own_bullet_size == Some(true)) {
                    let _ = write!(o, "<a:buSzPct val=\"{}\"/>", (s as i32 * 1000).clamp(25000, 400000));
                }
                if let Some(f) = font(pf.font).filter(|_| pf.bullet_font == Some(true)) {
                    o.push_str("<a:buFont typeface=\"");
                    xml_escape(o, f);
                    o.push_str("\"/>");
                }
                if let Some((scheme, start)) = number {
                    let _ = write!(o, "<a:buAutoNum type=\"{}\"{}/>", NUMBERS[scheme as usize % NUMBERS.len()], if start > 1 { format!(" startAt=\"{}\"", start.min(32_767)) } else { String::new() });
                } else {
                let c = char::from_u32(pf.character.unwrap_or(0x2022) as u32).filter(|c| *c >= ' ').unwrap_or('•');
                o.push_str("<a:buChar char=\"");
                xml_escape(o, c.encode_utf8(&mut [0; 4]));
                o.push_str("\"/>");
                }
            } else {
                o.push_str("<a:buNone/>");
            }
            o.push_str("</a:pPr>");
            let mut last = base.clone();
            let mut lang = self.usual.to_string();
            let mut k = i;
            while k < end {
                while k as u32 >= fc && ic + 1 < t.cf.len() {
                    ic += 1;
                    fc = fc.saturating_add(t.cf[ic].0);
                }
                while k as u32 >= fl && il + 1 < t.languages.len() {
                    il += 1;
                    fl = fl.saturating_add(t.languages[il].0);
                }
                let mut cf = base.clone();
                if let Some(c) = t.cf.get(ic) {
                    cf.overlay(&c.1);
                }
                // The last span goes on to the end.
                let same = if il + 1 < t.languages.len() { fl as usize } else { usize::MAX };
                while t.links.get(at).is_some_and(|l| l.1 as usize <= k) {
                    at += 1;
                }
                let link = t.links.get(at);
                let inside = link.is_some_and(|l| l.0 as usize <= k);
                let change = link.map_or(usize::MAX, |l| if inside { l.1 } else { l.0 } as usize);
                let until = (fc as usize).min(same).min(change).min(end).max(k + 1);
                let click = self.click(r, link.filter(|_| inside).map(|l| l.2));
                lang = t.languages.get(il).and_then(|l| l.1).unwrap_or(&self.usual).to_string();
                let mut rpr = format!("<a:rPr lang=\"{lang}\"");
                if let Some(s) = cf.size.filter(|s| (1..=4000).contains(s)) {
                    let _ = write!(rpr, " sz=\"{}\"", s as u32 * 100);
                }
                for (v, a) in [(cf.bold, "b"), (cf.italic, "i")] {
                    if let Some(v) = v {
                        let _ = write!(rpr, " {a}=\"{}\"", v as u8);
                    }
                }
                if cf.underline == Some(true) {
                    rpr.push_str(" u=\"sng\"");
                }
                if let Some(p) = cf.pos.filter(|p| *p != 0) {
                    let _ = write!(rpr, " baseline=\"{}\"", (p as i32 * 1000).clamp(-100_000, 100_000));
                }
                rpr.push('>');
                fill_color(&mut rpr, cf.color.and_then(|c| rgb(c, scheme)));
                if let Some(f) = font(cf.font) {
                    rpr.push_str("<a:latin typeface=\"");
                    xml_escape(&mut rpr, f);
                    rpr.push_str("\"/>");
                }
                rpr.push_str(&click);
                rpr.push_str("</a:rPr>");
                // Inside the span: line breaks and fields go separately.
                let mut s = String::new();
                let loose = |o: &mut String, s: &mut String| {
                    if !s.is_empty() {
                        let _ = write!(o, "<a:r>{rpr}<a:t>{s}</a:t></a:r>");
                        s.clear();
                    }
                };
                let mut j = k;
                while j < until {
                    let c = t.chars[j];
                    if let Some(&(_, field)) = t.fields.iter().find(|x| x.0 as usize == j) {
                        loose(o, &mut s);
                        let field = if field == extras::DATE { "datetime" } else { field };
                        if matches!(field, extras::HEADER | extras::FOOTER) {
                            j += 1;
                            continue;
                        }
                        self.fields += 1;
                        let _ = write!(o, "<a:fld id=\"{{00000000-0000-4000-8000-{:012X}}}\" type=\"{field}\">{rpr}<a:t>{}</a:t></a:fld>", self.fields, if field == "slidenum" { "‹#›" } else { "" });
                    } else if c == 11 {
                        loose(o, &mut s);
                        let _ = write!(o, "<a:br>{rpr}</a:br>");
                    } else if (0xD800..0xDC00).contains(&c) {
                        if let Some(ch) = t.chars.get(j + 1).and_then(|&b| char::decode_utf16([c, b]).next()).and_then(|r| r.ok()) {
                            xml_escape(&mut s, ch.encode_utf8(&mut [0; 4]));
                            j += 1;
                        }
                    } else if c == 9 || c >= 0x20 {
                        if let Some(ch) = char::from_u32(c as u32).filter(|_| !(0xDC00..0xE000).contains(&c)) {
                            xml_escape(&mut s, ch.encode_utf8(&mut [0; 4]));
                        }
                    }
                    j += 1;
                }
                loose(o, &mut s);
                last = cf;
                k = j;
            }
            let _ = write!(o, "<a:endParaRPr lang=\"{lang}\"{}/></a:p>", last.size.filter(|s| (1..=4000).contains(s)).map_or(String::new(), |s| format!(" sz=\"{}\"", s as u32 * 100)));
            i = end + 1;
            if end == n {
                break;
            }
        }
    }
}

/// `TextAutoNumberSchemeEnum`, in its order.
const NUMBERS: [&str; 41] = [
    "alphaLcPeriod", "alphaUcPeriod", "arabicParenR", "arabicPeriod", "romanLcParenBoth", "romanLcParenR", "romanLcPeriod", "romanUcPeriod", "alphaLcParenBoth", "alphaLcParenR",
    "alphaUcParenBoth", "alphaUcParenR", "arabicParenBoth", "arabicPlain", "romanUcParenBoth", "romanUcParenR", "ea1ChsPlain", "ea1ChsPeriod", "circleNumDbPlain", "circleNumWdWhitePlain",
    "circleNumWdBlackPlain", "ea1ChtPlain", "ea1ChtPeriod", "arabic1Minus", "arabic2Minus", "hebrew2Minus", "ea1JpnKorPlain", "ea1JpnKorPeriod", "arabicDbPlain", "arabicDbPeriod",
    "thaiAlphaPeriod", "thaiAlphaParenR", "thaiAlphaParenBoth", "thaiNumPeriod", "thaiNumParenR", "thaiNumParenBoth", "hindiAlphaPeriod", "hindiNumPeriod", "ea1JpnChsDbPeriod", "hindiNumParenR",
    "hindiAlpha1Period",
];

/// What a picture looks like goes inside its `a:blip`.
fn in_blip(x: &mut String, look: &str) {
    if let Some(k) = x.find("/>").filter(|_| !look.is_empty()) {
        x.replace_range(k..k + 2, &format!(">{look}</a:blip>"));
    }
}
/// The one of this format is a picture of eight by eight; only its two colours are kept.
fn pattern(o: &mut String, p: &art::Props, scheme: &[u32; 8]) {
    let c = |id, d| p.get(id).and_then(|v| rgb(v, scheme)).unwrap_or(d);
    let _ = write!(o, "<a:pattFill prst=\"pct50\"><a:fgClr><a:srgbClr val=\"{:06X}\"/></a:fgClr><a:bgClr><a:srgbClr val=\"{:06X}\"/></a:bgClr></a:pattFill>", c(0x181, scheme[4]), c(0x183, 0xFFFFFF));
}
/// Which way its text goes.
fn vertical(f: &Shape) -> &'static str {
    match f.art.get(0x88) {
        Some(1 | 3) => " vert=\"vert\"",
        Some(2) => " vert=\"vert270\"",
        Some(5) => " vert=\"wordArtVert\"",
        _ => "",
    }
}
/// The name, the description and whether it is hidden, as attributes.
fn called(f: &Shape, kind: &str, n: usize) -> String {
    let text = |id| {
        let v: Vec<u16> = f.art.data(id).chunks_exact(2).map(|c| u16_(c, 0)).take_while(|c| *c != 0).take(4000).collect();
        let mut o = String::new();
        xml_escape(&mut o, &String::from_utf16_lossy(&v));
        o
    };
    let (name, about) = (text(0x380), text(0x381));
    let name = if name.is_empty() { format!("{kind} {n}") } else { name };
    let about = if about.is_empty() { about } else { format!(" descr=\"{about}\"") };
    format!(" name=\"{name}\"{about}{}", if f.art.flag(0x3BF, 2) == Some(true) { " hidden=\"1\"" } else { "" })
}
/// Vertical place of the text, and whether it is also centred as a block.
fn anchor(f: &Shape) -> (&'static str, bool) {
    match f.anchor {
        1 | 4 | 7 => ("ctr", f.anchor == 4),
        2 | 5 | 8 => ("b", f.anchor == 5),
        a => ("t", a == 3),
    }
}

/// How a slide comes in, and when it leaves by itself (`SSSlideInfoAtom`).
fn transition(s: &[u8]) -> String {
    let (Some(&[dir, effect]), Some(&speed)) = (s.get(8..10), s.get(12)) else { return String::new() };
    let flags = crate::reading::u16_(s, 10);
    let side = |n: usize| ["l", "u", "r", "d", "lu", "ru", "ld", "rd"][(dir as usize).min(n - 1)];
    let two = |a, b| if dir == 0 { a } else { b };
    let (name, extra) = match effect {
        // A cut, which is also what the slides without a transition have.
        0 => ("", String::new()),
        1 => ("random", String::new()),
        2 => ("blinds", format!(" dir=\"{}\"", two("vert", "horz"))),
        3 => ("checker", format!(" dir=\"{}\"", two("horz", "vert"))),
        4 => ("cover", format!(" dir=\"{}\"", side(8))),
        5 => ("dissolve", String::new()),
        6 => ("fade", " thruBlk=\"1\"".into()),
        7 => ("pull", format!(" dir=\"{}\"", side(8))),
        8 => ("randomBar", format!(" dir=\"{}\"", two("horz", "vert"))),
        9 => ("strips", format!(" dir=\"{}\"", ["lu", "ru", "ld", "rd"][dir.clamp(4, 7) as usize - 4])),
        10 => ("wipe", format!(" dir=\"{}\"", side(4))),
        11 => ("zoom", format!(" dir=\"{}\"", two("out", "in"))),
        13 => ("split", format!(" orient=\"{}\" dir=\"{}\"", if dir < 2 { "horz" } else { "vert" }, if dir & 1 == 0 { "out" } else { "in" })),
        17 => ("diamond", String::new()),
        18 => ("plus", String::new()),
        19 => ("wedge", String::new()),
        20 => ("push", format!(" dir=\"{}\"", side(4))),
        21 => ("comb", format!(" dir=\"{}\"", two("horz", "vert"))),
        22 => ("newsflash", String::new()),
        26 => ("wheel", format!(" spokes=\"{}\"", dir.clamp(1, 8))),
        27 => ("circle", String::new()),
        _ => ("fade", String::new()),
    };
    let time = (flags & 0x400 != 0).then(|| u32_(s, 0).min(86_399_000));
    if name.is_empty() && time.is_none() {
        return String::new();
    }
    let mut o = format!("<p:transition spd=\"{}\"", ["slow", "med", "fast"][speed.min(2) as usize]);
    if flags & 1 == 0 {
        o.push_str(" advClick=\"0\"");
    }
    if let Some(t) = time {
        let _ = write!(o, " advTm=\"{t}\"");
    }
    if name.is_empty() {
        return o + "/>";
    }
    let _ = write!(o, "><p:{name}{extra}/></p:transition>");
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn with(props: &[(u16, u32, &'static [u8])]) -> Shape<'static> {
        let mut f = Shape::default();
        props.iter().for_each(|p| f.art.set(p.0, p.1, p.2));
        f
    }
    #[test]
    fn a_shape_keeps_its_name_and_whether_it_is_seen() {
        let f = with(&[(0x380, 6, b"A\0&\0\0\0"), (0x381, 4, b"B\0\0\0"), (0x3BF, 0x2_0002, &[])]);
        assert_eq!(called(&f, "Forma", 3), " name=\"A&amp;\" descr=\"B\" hidden=\"1\"");
        assert_eq!(called(&with(&[(0x3BF, 0x2_0000, &[])]), "Forma", 3), " name=\"Forma 3\"");
        assert_eq!((vertical(&with(&[(0x88, 2, &[])])), vertical(&f)), (" vert=\"vert270\"", ""));
    }
    #[test]
    fn patterns_and_the_look_of_pictures() {
        let mut o = String::new();
        pattern(&mut o, &with(&[(0x181, 0x0000FF, &[]), (0x183, 0x00FF00, &[])]).art, &[0; 8]);
        assert!(o.contains("<a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr><a:bgClr><a:srgbClr val=\"00FF00\"/>"), "{o}");
        let mut b = String::from("<p:blipFill><a:blip r:embed=\"rId1\"/><a:stretch/></p:blipFill>");
        in_blip(&mut b, "<a:grayscl/>");
        assert_eq!(b, "<p:blipFill><a:blip r:embed=\"rId1\"><a:grayscl/></a:blip><a:stretch/></p:blipFill>");
    }
    /// The picture of a footer is on every slide, and it is stored only once.
    #[test]
    fn a_picture_of_its_own_is_stored_once() {
        let mut b = vec![0x00, 0x6E, 0x1E, 0xF0, 20, 0, 0, 0];
        b.extend([7; 20]);
        let d = Doc { width: 1, height: 1, fonts: vec![], blips: vec![], photos: &[], masters: vec![], slides: vec![], links: HashMap::new(), places: HashMap::new(), warnings: vec![], language: None };
        let mut e = Writer { d: &d, media: HashMap::new(), own: HashMap::new(), pictures: 0, z: Zip::new(), warnings: vec![], fields: 0, clicks: HashMap::new(), usual: "en-US".into() };
        for _ in 0..3 {
            let (mut o, mut r) = (String::new(), vec![]);
            assert!(e.picture_fill(&mut o, &mut r, &Fill::Own(&b, true), Some(0.5)));
            assert_eq!(r, [("image", "../media/imagen1.png".to_string())]);
            assert!(o.contains("<a:alphaModFix amt=\"50000\"/></a:blip><a:tile "), "{o}");
        }
        assert_eq!(e.pictures, 1);
    }
}
