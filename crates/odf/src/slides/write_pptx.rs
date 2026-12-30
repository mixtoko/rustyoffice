//! Model to PPTX.
use super::dom::Xml;
use super::model::*;
use super::ppt_kept;
use super::Zip;
use ooxml::theme::Theme;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

pub mod in_sheet;
pub mod in_text;

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument.presentationml";
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Layouts created for each master, in this order.
const LAYOUTS: [(&str, &str); 4] = [("title", "Diapositiva de título"), ("obj", "Título y objetos"), ("titleOnly", "Solo el título"), ("blank", "En blanco")];

/// Relationships of a part being written.
#[derive(Default)]
struct Rels(Vec<(String, String, bool)>);
impl Rels {
    fn set(&mut self, kind: &str, target: &str, external: bool) -> String {
        if let Some(i) = self.0.iter().position(|r| r.0 == kind && r.1 == target) {
            return format!("rId{}", i + 1);
        }
        self.0.push((kind.into(), target.into(), external));
        format!("rId{}", self.0.len())
    }
    fn xml(&self) -> String {
        let mut o = format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (i, (t, d, e)) in self.0.iter().enumerate() {
            let kind = if t.starts_with("http") { t.clone() } else { format!("{REL}/{t}") };
            let _ = write!(o, "<Relationship Id=\"rId{}\" Type=\"{kind}\" Target=\"{}\"{}/>", i + 1, super::dom::xml_escape(d), if *e { " TargetMode=\"External\"" } else { "" });
        }
        o + "</Relationships>"
    }
}

struct Output {
    w: zip::ZipWriter<Cursor<Vec<u8>>>,
    kinds: Vec<(String, String)>,
}
impl Output {
    fn binary(&mut self, n: &str, b: &[u8]) -> Result<(), String> {
        let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        self.w.start_file(n, op).map_err(|e| e.to_string())?;
        self.w.write_all(b).map_err(|e| e.to_string())
    }
    fn part(&mut self, n: &str, kind: Option<&str>, b: &str) -> Result<(), String> {
        let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(3));
        self.w.start_file(n, op).map_err(|e| e.to_string())?;
        self.w.write_all(b.as_bytes()).map_err(|e| e.to_string())?;
        if let Some(t) = kind {
            self.kinds.push((format!("/{n}"), t.into()));
        }
        Ok(())
    }
}

pub fn write(p: &Pres, z: &mut Zip) -> Result<Vec<u8>, String> {
    let mut s = Output { w: zip::ZipWriter::new(Cursor::new(Vec::with_capacity(1 << 20))), kinds: vec![] };
    let mut pres_rels = Rels::default();
    let n_master = p.masters.len().max(1);
    // Images: copied without decompressing.
    let mut media = vec![];
    let mut exts = std::collections::BTreeSet::new();
    for (i, m) in p.media.iter().enumerate() {
        let target = format!("ppt/media/imagen{}.{}", i + 1, m.ext);
        // A pattern is said by its name, which is what is kept of it.
        if Medium::pattern(&m.origin).is_some() {
            media.push(m.origin.clone());
            continue;
        }
        if z.copy(&m.origin, &target, &mut s.w) {
            exts.insert(m.ext.clone());
        }
        media.push(format!("../media/imagen{}.{}", i + 1, m.ext));
    }
    for (i, c) in p.charts.iter().enumerate() {
        for (n, kind, b) in crate::chart::written(i + 1, c.xml.clone(), c.book.clone(), c.modern.clone(), c.link.as_deref()) {
            match std::str::from_utf8(&b) {
                Ok(x) if n.starts_with("charts/") => s.part(&format!("ppt/{n}"), kind, x)?,
                _ => s.binary(&format!("ppt/{n}"), &b)?,
            }
        }
    }
    for (i, o) in p.objects.iter().enumerate() {
        let n = format!("ppt/embeddings/{}", o.part(i));
        s.binary(&n, &o.data)?;
        s.kinds.push((format!("/{n}"), o.content_type().into()));
    }
    let mut master_ids = String::new();
    let mut layout_id = 2_147_483_648u64 + n_master as u64 * 20;
    for (i, master_def) in p.masters.iter().enumerate() {
        let k = i + 1;
        let mut rels = Rels::default();
        let mut list = String::new();
        for (j, (kind, name)) in LAYOUTS.iter().enumerate() {
            let n = i * LAYOUTS.len() + j + 1;
            let r = rels.set("slideLayout", &format!("../slideLayouts/slideLayout{n}.xml"), false);
            layout_id += 1;
            let _ = write!(list, "<p:sldLayoutId id=\"{layout_id}\" r:id=\"{r}\"/>");
            let mut lr = Rels::default();
            lr.set("slideMaster", &format!("../slideMasters/slideMaster{k}.xml"), false);
            s.part(&format!("ppt/slideLayouts/slideLayout{n}.xml"), Some(&format!("{CT}.slideLayout+xml")), &layout(master_def, kind, name, p))?;
            s.part(&format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"), None, &lr.xml())?;
        }
        rels.set("theme", &format!("../theme/theme{k}.xml"), false);
        let mut ctx = Ctx::new(rels, &media);
        ctx.charts = &p.charts;
        ctx.equations = &p.equations;
        ctx.slides = p.slides.len();
        ctx.names = &p.media;
        let x = master(master_def, &list, &mut ctx, p);
        s.part(&format!("ppt/slideMasters/slideMaster{k}.xml"), Some(&format!("{CT}.slideMaster+xml")), &x)?;
        s.part(&format!("ppt/slideMasters/_rels/slideMaster{k}.xml.rels"), None, &ctx.rels.xml())?;
        s.part(&format!("ppt/theme/theme{k}.xml"), Some("application/vnd.openxmlformats-officedocument.theme+xml"), &theme(master_def, p))?;
        let r = pres_rels.set("slideMaster", &format!("slideMasters/slideMaster{k}.xml"), false);
        let _ = write!(master_ids, "<p:sldMasterId id=\"{}\" r:id=\"{r}\"/>", 2_147_483_648u64 + i as u64 * 20);
    }
    let (nw, nh) = p.notes_master.as_ref().map_or((6_858_000, 9_144_000), |m| m.size);
    let has_notes = p.slides.iter().any(|l| !l.notes.is_empty());
    let mut notes_ids = String::new();
    // Its header, footer, date and number are also those of the handouts, with notes or without.
    if has_notes || p.notes_master.as_ref().is_some_and(|m| super::notes_master::says_something(m) || super::notes_master::is_dressed(m)) {
        let k = n_master + 1;
        s.part("ppt/notesMasters/notesMaster1.xml", Some(&format!("{CT}.notesMaster+xml")), &notes_master(p))?;
        let mut r = Rels::default();
        r.set("theme", &format!("../theme/theme{k}.xml"), false);
        s.part("ppt/notesMasters/_rels/notesMaster1.xml.rels", None, &r.xml())?;
        s.part(&format!("ppt/theme/theme{k}.xml"), Some("application/vnd.openxmlformats-officedocument.theme+xml"), &theme(p.masters.first().unwrap_or(&Master::default()), p))?;
        let r = pres_rels.set("notesMaster", "notesMasters/notesMaster1.xml", false);
        notes_ids = format!("<p:notesMasterIdLst><p:notesMasterId r:id=\"{r}\"/></p:notesMasterIdLst>");
    }
    let mut handout_ids = String::new();
    if let Some(h) = p.notes_master.as_ref().and_then(|m| m.handout.as_deref()) {
        let k = n_master + 2;
        s.part("ppt/handoutMasters/handoutMaster1.xml", Some(&format!("{CT}.handoutMaster+xml")), &handout_master(h, p))?;
        let mut r = Rels::default();
        r.set("theme", &format!("../theme/theme{k}.xml"), false);
        s.part("ppt/handoutMasters/_rels/handoutMaster1.xml.rels", None, &r.xml())?;
        s.part(&format!("ppt/theme/theme{k}.xml"), Some("application/vnd.openxmlformats-officedocument.theme+xml"), &theme(p.masters.first().unwrap_or(&Master::default()), p))?;
        let r = pres_rels.set("handoutMaster", "handoutMasters/handoutMaster1.xml", false);
        handout_ids = format!("<p:handoutMasterIdLst><p:handoutMasterId r:id=\"{r}\"/></p:handoutMasterIdLst>");
    }
    let (authors, comments) = super::comments::to_pptx(p.slides.iter().map(|l| &l.comments[..]));
    if !authors.is_empty() {
        pres_rels.set("commentAuthors", "commentAuthors.xml", false);
        s.part("ppt/commentAuthors.xml", Some(&format!("{CT}.commentAuthors+xml")), &authors)?;
    }
    let mut ids = String::new();
    let mut rids = vec![];
    for (i, l) in p.slides.iter().enumerate() {
        let k = i + 1;
        let master_def = l.master.min(n_master - 1);
        let d = pick_layout(l);
        let mut ctx = Ctx::new(Rels::default(), &media);
        ctx.charts = &p.charts;
        ctx.equations = &p.equations;
        ctx.slides = p.slides.len();
        ctx.names = &p.media;
        ctx.theme.colors = p.masters.get(master_def).and_then(|m| m.colors).unwrap_or(THEME.map(|t| t.2));
        ctx.rels.set("slideLayout", &format!("../slideLayouts/slideLayout{}.xml", master_def * LAYOUTS.len() + d + 1), false);
        if !l.notes.is_empty() {
            ctx.rels.set("notesSlide", &format!("../notesSlides/notesSlide{k}.xml"), false);
            let mut r = Rels::default();
            r.set("notesMaster", "../notesMasters/notesMaster1.xml", false);
            r.set("slide", &format!("../slides/slide{k}.xml"), false);
            let x = notes(l, p, &mut r);
            s.part(&format!("ppt/notesSlides/notesSlide{k}.xml"), Some(&format!("{CT}.notesSlide+xml")), &x)?;
            s.part(&format!("ppt/notesSlides/_rels/notesSlide{k}.xml.rels"), None, &r.xml())?;
        }
        if let Some(c) = comments.get(i).and_then(|c| c.as_ref()) {
            ctx.rels.set("comments", &format!("../comments/comment{k}.xml"), false);
            s.part(&format!("ppt/comments/comment{k}.xml"), Some(&format!("{CT}.comments+xml")), c)?;
        }
        let x = slide(l, d, &mut ctx, p);
        s.part(&format!("ppt/slides/slide{k}.xml"), Some(&format!("{CT}.slide+xml")), &x)?;
        s.part(&format!("ppt/slides/_rels/slide{k}.xml.rels"), None, &ctx.rels.xml())?;
        let r = pres_rels.set("slide", &format!("slides/slide{k}.xml"), false);
        let _ = write!(ids, "<p:sldId id=\"{}\" r:id=\"{r}\"{}", 256 + i, super::page_sizes::to_pptx(l.size.filter(|t| *t != (p.width, p.height))));
        rids.push(r);
    }
    pres_rels.set("presProps", "presProps.xml", false);
    pres_rels.set("tableStyles", "tableStyles.xml", false);
    let show_pr = super::show::pptx_show_pr(&p.show, p.slides.len());
    let mut props = if show_pr.is_empty() { format!("{HEADER}<p:presentationPr {NS}/>") } else { format!("{HEADER}<p:presentationPr {NS}>{show_pr}</p:presentationPr>") };
    ppt_kept::put(&ppt_kept::PROPERTIES, &p.own[1], HEADER.len(), &mut props, &mut |_| None);
    s.part("ppt/presProps.xml", Some(&format!("{CT}.presProps+xml")), &props)?;
    if p.own[2].is_some() {
        let mut view = format!("{HEADER}<p:viewPr {NS}/>");
        ppt_kept::put(&ppt_kept::VIEW, &p.own[2], HEADER.len(), &mut view, &mut |_| None);
        pres_rels.set("viewProps", "viewProps.xml", false);
        s.part("ppt/viewProps.xml", Some(&format!("{CT}.viewProps+xml")), &view)?;
    }
    // LibreOffice only knows the styles that the file says.
    let mut known = std::collections::BTreeSet::new();
    p.slides.iter().map(|s| &s.shapes).chain(p.masters.iter().map(|m| &m.shapes)).for_each(|s| table_styles(s, &mut known));
    let known: String = known.iter().filter_map(|id| ooxml::table_styles::definition(id)).collect();
    s.part("ppt/tableStyles.xml", Some("application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"), &format!("{HEADER}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\">{known}</a:tblStyleLst>"))?;
    let mut default = Xml(String::new(), p.lang, None);
    if let Some(master_def) = p.masters.first() {
        level_style(&mut default, "a:lvl1pPr", &with_tab(&master_def.other, p), &mut Ctx::new(Rels::default(), &[]));
        if let Some(t) = p.tab.filter(|t| *t != super::tabs::OF_POWERPOINT) {
            (2..10).for_each(|i| _ = write!(default.0, "<a:lvl{i}pPr defTabSz=\"{t}\"/>"));
        }
    }
    for (i, f) in p.fonts.iter().enumerate() {
        s.binary(&format!("ppt/fonts/font{}.fntdata", i + 1), &fontfile::to_eot(&f.data, &f.family, f.bold, f.italic))?;
    }
    let styles = |ext: String, rels: &mut Rels| {
        // From this part, the pictures are in another place.
        let media: Vec<String> = media.iter().map(|m| m.strip_prefix("../").unwrap_or(m).to_string()).collect();
        let mut ctx = Ctx::new(std::mem::take(rels), &media);
        ctx.theme.colors = p.masters.first().and_then(|m| m.colors).unwrap_or(THEME.map(|t| t.2));
        let ext = super::object_styles::with_ext(ext, &p.object_styles, |f| {
            let mut x = Xml(String::new(), p.lang, None);
            shape(&mut x, f, &mut ctx, Role::Normal);
            x.0
        });
        *rels = ctx.rels;
        ext
    };
    let ext = styles(super::extras::with_marks(super::extras::layers_ext(&p.layers, p.scale), [p.font_lines, p.greatest_gap, p.from_odf]), &mut pres_rels);
    let fonts = super::embedded::to_pptx(&p.fonts, |i| pres_rels.set("font", &format!("fonts/font{}.fntdata", i + 1), false));
    let mut x = format!(
        "{HEADER}<p:presentation {NS} saveSubsetFonts=\"1\"{}><p:sldMasterIdLst>{master_ids}</p:sldMasterIdLst>{notes_ids}{handout_ids}<p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"{nw}\" cy=\"{nh}\"/>{fonts}{}<p:defaultTextStyle>{}</p:defaultTextStyle>{}</p:presentation>",
        p.first.map_or(String::new(), |n| format!(" firstSlideNum=\"{n}\"")), p.width, p.height, super::show::pptx_custom_shows(&p.show, &rids), default.0, sections(p, super::guides::with_ext(super::extras::with_margins(ext, p.margins), &p.guides))
    );
    ppt_kept::put(&ppt_kept::PRESENTATION, &p.own[0], HEADER.len(), &mut x, &mut |_| None);
    s.part("ppt/presentation.xml", Some(&format!("{CT}.presentation.main+xml")), &x)?;
    s.part("ppt/_rels/presentation.xml.rels", None, &pres_rels.xml())?;
    let mut own_rels = String::new();
    for (k, (path, kind, rel, x)) in p.about.parts().into_iter().enumerate() {
        s.part(path, Some(kind), &x)?;
        let _ = write!(own_rels, "<Relationship Id=\"rId{}\" Type=\"{rel}\" Target=\"{path}\"/>", k + 3);
    }
    s.part("docProps/app.xml", Some("application/vnd.openxmlformats-officedocument.extended-properties+xml"), &format!("{HEADER}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>RustyOffice</Application><Slides>{}</Slides>{}</Properties>", p.slides.len(), p.about.app()))?;
    s.part("_rels/.rels", None, &format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"ppt/presentation.xml\"/><Relationship Id=\"rId2\" Type=\"{REL}/extended-properties\" Target=\"docProps/app.xml\"/>{own_rels}</Relationships>"))?;
    let mut ct = format!("{HEADER}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    if p.charts.iter().any(|c| c.book.is_some() || c.modern.is_some()) {
        ct += crate::chart::BOOK_TYPE;
    }
    if !p.fonts.is_empty() {
        ct += "<Default Extension=\"fntdata\" ContentType=\"application/x-fontdata\"/>";
    }
    for e in &exts {
        let _ = write!(ct, "<Default Extension=\"{e}\" ContentType=\"{}\"/>", image_kind(e));
    }
    for (n, t) in &s.kinds {
        let _ = write!(ct, "<Override PartName=\"{n}\" ContentType=\"{t}\"/>");
    }
    ct += "</Types>";
    let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    s.w.start_file("[Content_Types].xml", op).map_err(|e| e.to_string())?;
    s.w.write_all(ct.as_bytes()).map_err(|e| e.to_string())?;
    Ok(s.w.finish().map_err(|e| e.to_string())?.into_inner())
}

pub fn image_kind(e: &str) -> &'static str {
    match e {
        "png" => "image/png",
        "jpeg" | "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "wmf" => "image/x-wmf",
        "emf" => "image/x-emf",
        "webp" => "image/webp",
        "svm" => "image/x-svm",
        _ => super::media::mime(e).unwrap_or("application/octet-stream"),
    }
}

struct Ctx<'m> {
    rels: Rels,
    media: &'m [String],
    /// Their names.
    names: &'m [Medium],
    charts: &'m [super::model::ChartPart],
    /// Pictures of the equations, and those that have been written in the shape: how, and what is seen without it.
    equations: &'m super::equations::Pictures,
    written: Vec<(String, String)>,
    id: u32,
    /// Model id of the slide's shapes (`Shape::id`) to their id in the file.
    ids: HashMap<u32, u32>,
    /// Clips of the slide that say how they play, by their id in the file.
    clips: Vec<(u32, super::media::Clip)>,
    /// Shapes with text, by model id: the effects on them go in the build list.
    texts: HashSet<u32>,
    /// Site in the file of each connection (shape and point), when it is not the same number.
    sites: HashMap<(u32, u32), u32>,
    used: std::collections::HashSet<u32>,
    /// How many slides there are, for the links to them.
    slides: usize,
    /// Colours of the theme of the slide.
    theme: Theme,
    /// Size of what the next fill is for.
    area: Option<[Emu; 2]>,
}
impl Ctx<'_> {
    fn new<'m>(rels: Rels, media: &'m [String]) -> Ctx<'m> {
        Ctx { rels, media, names: &[], charts: &[], equations: super::equations::none(), written: vec![], id: 1, ids: HashMap::new(), clips: vec![], texts: HashSet::new(), sites: HashMap::new(), used: Default::default(), slides: 0, theme: Default::default(), area: None }
    }
    fn next(&mut self) -> String {
        self.id += 1;
        self.id.to_string()
    }
    /// Reserves ids for the shapes that others point to, so a connector can name a
    /// shape that comes after it.
    fn reserve(&mut self, v: &[Shape]) {
        for f in v {
            if let Some(k) = f.id {
                if !self.ids.contains_key(&k) {
                    self.id += 1;
                    self.ids.insert(k, self.id);
                }
                if super::glue::sites(f).is_some() {
                    self.sites.extend((0..4).map(|s| ((k, s), super::glue::site(f, s))));
                    self.sites.extend((0..f.glue.len()).filter_map(|n| super::glue::connection(&f.glue, n)).map(|s| ((k, s), super::glue::site(f, s))));
                }
            }
            if let Kind::Group(h) = &f.kind {
                self.reserve(h);
            }
        }
    }
    /// Id of a shape: the one reserved for its model id (only once) or a new one.
    fn id_of(&mut self, f: &Shape) -> String {
        match f.id.and_then(|k| self.ids.get(&k).copied().filter(|_| self.used.insert(k))) {
            Some(i) => i.to_string(),
            None => self.next(),
        }
    }
    fn sound(&mut self, m: usize) -> String {
        let d = self.media.get(m).cloned().unwrap_or_default();
        self.rels.set("audio", &d, false)
    }
    /// An `a:hlinkClick`.
    fn click(&mut self, link: &str) -> Option<String> {
        let x = super::links::to_pptx(link, self.slides, |k, t, e| self.rels.set(k, t, e))?;
        let Some(m) = super::links::sound(link).filter(|m| *m < self.media.len()) else { return Some(x) };
        let name = self.names.get(m).and_then(|m| m.name.as_deref()).unwrap_or("");
        Some(format!("{}><a:snd r:embed=\"{}\" name=\"{}\"/></a:hlinkClick>", x.strip_suffix("/>")?, self.sound(m), super::dom::xml_escape(name)))
    }
    fn image(&mut self, m: usize) -> String {
        let d = self.media.get(m).cloned().unwrap_or_default();
        self.rels.set("image", &d, false)
    }
}

/// Layout that matches a slide according to its placeholders.
fn pick_layout(l: &Slide) -> usize {
    let has = |c: &[Class]| l.shapes.iter().any(|f| f.placeholder.is_some_and(|m| c.contains(&m.class)));
    if has(&[Class::Subtitle]) {
        0
    } else if has(&[Class::Body, Class::Object, Class::Image, Class::Chart, Class::Table]) {
        1
    } else if has(&[Class::Title, Class::CenteredTitle]) {
        2
    } else {
        3
    }
}

fn tree_start(x: &mut Xml) {
    x.raw("<p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>");
}

fn background(x: &mut Xml, f: &Fill, ctx: &mut Ctx, p: &Pres) {
    x.raw("<p:bg><p:bgPr>");
    ctx.area = Some([p.width, p.height]);
    fill(x, f, ctx);
    ctx.area = None;
    x.raw("<a:effectLst/>");
    if let Fill::Trama(h) = f {
        x.raw(&super::extras::ext(&format!(" hatch=\"{}\"", super::hatch::spec(h))));
    }
    x.raw("</p:bgPr></p:bg>");
}

fn master(master_def: &Master, list: &str, ctx: &mut Ctx, p: &Pres) -> String {
    let mut x = Xml(format!("{HEADER}<p:sldMaster {NS}><p:cSld name=\"{}\">", super::dom::xml_escape(&master_def.name)), p.lang, None);
    background(&mut x, master_def.background.as_ref().filter(|f| **f != Fill::Nothing).unwrap_or(&Fill::Solid(Color::from_rgb(0xFFFFFF))), ctx, p);
    tree_start(&mut x);
    // PowerPoint needs a title and a body in the master.
    let mut shapes = master_def.shapes.clone();
    let any = |c: Class, v: &[Shape]| v.iter().any(|f| f.placeholder.is_some_and(|m| m.class == c));
    if !any(Class::Title, &shapes) {
        shapes.push(new_placeholder(Class::Title, default_pos(Class::Title, p)));
    }
    if !any(Class::Body, &shapes) {
        shapes.push(new_placeholder(Class::Body, default_pos(Class::Body, p)));
    }
    let mut views = vec![];
    for f in &shapes {
        // The subtitle and the notes have no place in the slide master.
        if let Some(m) = f.placeholder {
            if matches!(m.class, Class::Subtitle | Class::Notes | Class::SlideImage | Class::Header) || views.contains(&m.class) {
                continue;
            }
            views.push(m.class);
            let mut g = f.clone();
            g.empty = true;
            if matches!(m.class, Class::Date | Class::Footer | Class::Number) {
                g.empty = false;
            }
            let begin = x.0.len();
            shape(&mut x, &g, ctx, Role::Master);
            // The date and the foot that are put later on a slide are as the one here.
            let foot = matches!(m.class, Class::Date | Class::Footer | Class::Number).then(|| f.text.as_ref()?.paragraphs.first()).flatten();
            if let (Some(one), Some(i)) = (foot, x.0[begin..].find("<a:lstStyle/>")) {
                let mut own = Xml("<a:lstStyle>".into(), x.1, None);
                level_style(&mut own, "a:lvl1pPr", &with_tab(&Level { end: Char { link: None, ..one.end.clone() }, runs: vec![], ..one.clone() }, p), ctx);
                own.raw("</a:lstStyle>");
                x.0.replace_range(begin + i..begin + i + "<a:lstStyle/>".len(), &own.0);
            }
            // Its levels, to be chosen there: nothing else says how they are.
            if matches!(m.class, Class::Body | Class::Title | Class::CenteredTitle) {
                let text = if m.class == Class::Body { ooxml::body_levels() } else { ooxml::title_line() };
                let mut empty = Xml(String::new(), x.1, None);
                empty_paragraph(&mut empty);
                if let Some(i) = x.0[begin..].rfind(&empty.0) {
                    x.0.replace_range(begin + i..begin + i + empty.0.len(), &ooxml::in_text_language(text));
                }
            }
        } else {
            shape(&mut x, f, ctx, Role::Normal);
        }
    }
    x.raw("</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>");
    let _ = write!(x.0, "<p:sldLayoutIdLst>{list}</p:sldLayoutIdLst><p:txStyles><p:titleStyle>");
    level_style(&mut x, "a:lvl1pPr", &with_tab(&master_def.title, p), ctx);
    x.raw("</p:titleStyle><p:bodyStyle>");
    for (i, n) in master_def.body.iter().enumerate().take(9) {
        level_style(&mut x, &format!("a:lvl{}pPr", i + 1), &with_tab(n, p), ctx);
    }
    x.raw("</p:bodyStyle><p:otherStyle>");
    level_style(&mut x, "a:lvl1pPr", &with_tab(&master_def.other, p), ctx);
    x.raw("</p:otherStyle></p:txStyles></p:sldMaster>");
    ppt_kept::put(&ppt_kept::MASTER, &master_def.own, HEADER.len(), &mut x.0, &mut |_| None);
    x.0
}

/// The `extLst` of the presentation with its sections.
fn sections(p: &Pres, ext: String) -> String {
    if p.slides.iter().all(|s| s.section.is_none()) && p.empty_sections.is_empty() {
        return ext;
    }
    let mut v = String::new();
    let mut open = false;
    let begin = |v: &mut String, open: &mut bool, of: u32, n: &str, k: usize| {
        let _ = write!(v, "{}<p14:section name=\"{}\" id=\"{{5EC71011-0000-4000-{of}-{:012X}}}\">", if std::mem::take(open) { "</p14:sldIdLst></p14:section>" } else { "" }, super::dom::xml_escape(n), k + 1);
    };
    let mut left = p.empty_sections.iter().enumerate().peekable();
    for k in 0..=p.slides.len() {
        while let Some((i, (_, n))) = left.next_if(|e| e.1 .0 <= k || k == p.slides.len()) {
            begin(&mut v, &mut open, 8001, n, i);
            v += "<p14:sldIdLst/></p14:section>";
        }
        let Some(s) = p.slides.get(k) else { break };
        // Every slide has to be in one.
        if let Some(n) = s.section.as_deref().or((!open).then_some("")) {
            begin(&mut v, &mut open, 8000, n, k);
            v += "<p14:sldIdLst>";
            open = true;
        }
        let _ = write!(v, "<p14:sldId id=\"{}\"/>", 256 + k);
    }
    if open {
        v += "</p14:sldIdLst></p14:section>";
    }
    let v = format!("<p:ext uri=\"{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}\"><p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">{v}</p14:sectionLst></p:ext></p:extLst>");
    match ext.strip_suffix("</p:extLst>") {
        Some(e) => e.to_string() + &v,
        None => format!("<p:extLst>{v}"),
    }
}
fn default_pos(c: Class, p: &Pres) -> Rect {
    let (w, h) = (p.width, p.height);
    match c {
        Class::Title | Class::CenteredTitle => Rect { x: w / 20, y: h / 25, w: w * 9 / 10, h: h / 6, ..Default::default() },
        Class::Subtitle => Rect { x: w / 10, y: h / 2, w: w * 8 / 10, h: h / 4, ..Default::default() },
        _ => Rect { x: w / 20, y: h / 4, w: w * 9 / 10, h: h * 2 / 3, ..Default::default() },
    }
}

fn new_placeholder(c: Class, bbox: Rect) -> Shape {
    let mut f = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
    f.placeholder = Some(Bookmark { class: c, idx: None });
    f.bbox = bbox;
    f.empty = true;
    f
}

/// Where the title of the master goes in a title slide with that subtitle.
fn title_over(title: Rect, sub: Rect) -> Rect {
    Rect { y: (sub.y - title.h).max(0), ..title }
}
/// And over a text. The master of a title slide has its title in the middle of the page, where the text goes.
fn title_above(title: Rect, body: Rect, p: &Pres) -> Rect {
    let middle = title.y + title.h / 2;
    if middle > body.y && middle < body.y + body.h {
        let h = default_pos(Class::Title, p).h;
        return Rect { y: (body.y - h).max(0), h: h.min(body.y), ..title };
    }
    title
}
/// Whether the title of a layout is where `layout` puts it, which the master of an ODP does not say.
pub fn placed_by_us(title: Rect, of_master: Rect, sub: Option<Rect>, body: Option<Rect>, p: &Pres) -> bool {
    sub.is_some_and(|s| title == title_over(of_master, s)) || body.is_some_and(|b| title == title_above(of_master, b, p))
}

fn layout(master_def: &Master, kind: &str, name: &'static str, p: &Pres) -> String {
    let mut x = Xml(format!("{HEADER}<p:sldLayout {NS} type=\"{kind}\" preserve=\"1\"><p:cSld name=\"{}\">", ooxml::word(name)), p.lang, None);
    tree_start(&mut x);
    let mut ctx = Ctx::new(Rels::default(), &[]);
    let from_master = |c: Class| master_def.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == c)).map(|f| f.bbox);
    let title = from_master(Class::Title).unwrap_or_else(|| default_pos(Class::Title, p));
    match kind {
        "title" => {
            // Title slide: title somewhat lower and centred subtitle, without bullets.
            let sub = master_def.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == Class::Subtitle)).map(|f| f.bbox).unwrap_or_else(|| default_pos(Class::Subtitle, p));
            let mut t = new_placeholder(Class::CenteredTitle, title_over(title, sub));
            t.empty = true;
            shape(&mut x, &t, &mut ctx, Role::Layout);
            // No bullets and centred, unless the master says otherwise.
            x.raw("<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Subtítulo\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"subTitle\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr>");
            xfrm(&mut x, &sub, "a:xfrm");
            x.raw("</p:spPr><p:txBody><a:bodyPr/><a:lstStyle>");
            let mut n = master_def.subtitle.clone();
            if n.bullet.is_none() {
                n.bullet = Some(Bullet::Nothing);
                n.margin_left = Some(0);
                n.indent = Some(0);
            }
            level_style(&mut x, "a:lvl1pPr", &n, &mut ctx);
            // The others would take the bullets of the text, and a subtitle of an ODP has none.
            if n.bullet == Some(Bullet::Nothing) {
                for (i, b) in master_def.body.iter().enumerate().take(9).skip(1) {
                    let left = b.margin_left.map(|m| (m + b.indent.unwrap_or(0)).max(0));
                    let deeper = Paragraph { align: n.align, bullet: Some(Bullet::Nothing), margin_left: left, indent: Some(0), ..Default::default() };
                    level_style(&mut x, &format!("a:lvl{}pPr", i + 1), &deeper, &mut ctx);
                }
            }
            x.raw("</a:lstStyle>");
            empty_paragraph(&mut x);
            x.raw("</p:txBody></p:sp>");
        }
        "obj" => {
            let c = from_master(Class::Body).unwrap_or_else(|| default_pos(Class::Body, p));
            shape(&mut x, &new_placeholder(Class::Title, title_above(title, c, p)), &mut ctx, Role::Layout);
            shape(&mut x, &new_placeholder(Class::Body, c), &mut ctx, Role::Layout);
        }
        "titleOnly" => shape(&mut x, &new_placeholder(Class::Title, title), &mut ctx, Role::Layout),
        _ => {}
    }
    x.raw("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>");
    x.0
}

fn slide(l: &Slide, d: usize, ctx: &mut Ctx, p: &Pres) -> String {
    let mut x = Xml(format!("{HEADER}<p:sld {NS}{}{}><p:cSld{}>", if l.hidden { " show=\"0\"" } else { "" }, if l.show_master_shapes { "" } else { " showMasterSp=\"0\"" }, l.name.as_ref().map(|n| format!(" name=\"{}\"", super::dom::xml_escape(n))).unwrap_or_default()), p.lang, None);
    if let Some(f) = &l.background {
        background(&mut x, f, ctx, p);
    }
    tree_start(&mut x);
    ctx.reserve(&l.shapes);
    let mut bodies = 0;
    for f in &l.shapes {
        let mut f = f.clone();
        if let Some(m) = &mut f.placeholder {
            if d == 0 && m.class == Class::Title {
                m.class = Class::CenteredTitle;
            }
            if d != 0 && m.class == Class::CenteredTitle {
                m.class = Class::Title;
            }
            if matches!(m.class, Class::Body | Class::Object | Class::Subtitle) {
                bodies += 1;
                m.idx = Some(bodies);
            }
            // An empty picture or chart placeholder adds nothing outside PowerPoint.
            if f.empty && matches!(m.class, Class::Image | Class::Chart | Class::Table | Class::Object) {
                continue;
            }
            if matches!(f.kind, Kind::Image { .. } | Kind::Table(_) | Kind::Chart(_)) {
                f.placeholder = None;
            }
        }
        shape(&mut x, &f, ctx, Role::Normal);
    }
    let _ = p;
    x.raw("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>");
    if let Some(t) = &l.transition {
        let speed = match t.dur_ms {
            Some(d) if d >= 1000 => " spd=\"slow\"",
            Some(d) if d >= 700 => " spd=\"med\"",
            Some(_) => " spd=\"fast\"",
            None => "",
        };
        let adv = if t.no_click { " advClick=\"0\"" } else { "" }.to_string() + &t.auto_ms.map(|a| format!(" advTm=\"{a}\"")).unwrap_or_default();
        let attrs: String = t.attrs.iter().map(|(k, v)| format!(" {k}=\"{}\"", super::dom::xml_escape(v))).collect();
        let effect = if t.name.is_empty() { String::new() } else { format!("<p:{}{attrs}/>", t.name) };
        let sound = t.sound.as_ref().map(|(m, name)| format!("<p:sndAc><p:stSnd{}><p:snd r:embed=\"{}\" name=\"{}\"/></p:stSnd></p:sndAc>", if t.sound_loops { " loop=\"1\"" } else { "" }, ctx.sound(*m), super::dom::xml_escape(name))).unwrap_or_else(|| if t.sound_ends { "<p:sndAc><p:endSnd/></p:sndAc>".into() } else { String::new() });
        let later = t.smil.as_ref().and_then(|s| super::LATER.iter().find(|l| (l.2, l.3, l.4) == (&*s[0], &*s[1], &*s[3])));
        let kept = t.smil.as_ref().map(|s| super::extras::ext(&format!(" smil=\"{}\"", super::dom::xml_escape(&s.join("|"))))).unwrap_or_default();
        let body = format!("{adv}>{effect}{sound}{kept}</p:transition>");
        // PowerPoint 2007 only knows three lengths; the exact one goes in an alternative.
        if t.name == "morph" {
            // Of 2016: who does not know it sees a fade.
            let dur = t.dur_ms.map(|d| format!(" p14:dur=\"{d}\"")).unwrap_or_default();
            let _ = write!(x.0, "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:p159=\"http://schemas.microsoft.com/office/powerpoint/2015/09/main\" Requires=\"p159\"><p:transition xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\"{speed}{dur}{adv}><p159:morph{attrs}/>{sound}</p:transition></mc:Choice><mc:Fallback><p:transition{speed}{adv}><p:fade/>{sound}</p:transition></mc:Fallback></mc:AlternateContent>");
        }
        match t.dur_ms.filter(|d| !t.name.is_empty() && !matches!(d, 500 | 750 | 1000)) {
            _ if t.name == "morph" => {}
            d if later.is_some() => {
                let (name, attrs, ..) = later.unwrap();
                let (pre, year) = if name.starts_with("p15") { ("p15", 2012) } else { ("p14", 2010) };
                let p15 = if pre == "p15" { format!(" xmlns:p15=\"http://schemas.microsoft.com/office/powerpoint/{year}/main\"") } else { String::new() };
                let dur = d.map(|d| format!(" p14:dur=\"{d}\"")).unwrap_or_default();
                let _ = write!(x.0, "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\"{p15} Requires=\"{pre}\"><p:transition{speed}{dur}{adv}><{name}{attrs}/>{sound}{kept}</p:transition></mc:Choice><mc:Fallback><p:transition{speed}{body}</mc:Fallback></mc:AlternateContent>");
            }
            Some(d) => _ = write!(x.0, "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" Requires=\"p14\"><p:transition{speed} p14:dur=\"{d}\"{body}</mc:Choice><mc:Fallback><p:transition{speed}{body}</mc:Fallback></mc:AlternateContent>"),
            None => _ = write!(x.0, "<p:transition{speed}{body}"),
        }
    }
    let ids = std::mem::take(&mut ctx.ids);
    let clips = std::mem::take(&mut ctx.clips);
    let texts = std::mem::take(&mut ctx.texts);
    x.0 += &super::animations::to_pptx(&l.animations, &clips, (&ids, &texts), &mut |m| ctx.sound(m));
    ctx.ids = ids;
    x.0 += &l.transition.as_ref().map_or(String::new(), |t| super::media::clicks_ext(&t.clicks));
    x.raw("</p:sld>");
    ppt_kept::put(&ppt_kept::SLIDE, &l.own, HEADER.len(), &mut x.0, &mut |_| None);
    x.0
}

fn handout_master(h: &super::notes_master::NotesMaster, p: &Pres) -> String {
    let mut x = Xml(format!("{HEADER}<p:handoutMaster {NS}><p:cSld>"), p.lang, None);
    tree_start(&mut x);
    let (shapes, hf) = super::notes_master::to_pptx(h, &x.lang(None));
    x.raw(&shapes);
    x.raw("</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>");
    x.raw(&hf);
    x.raw("</p:handoutMaster>");
    x.0
}

fn notes_master(p: &Pres) -> String {
    let mut x = Xml(format!("{HEADER}<p:notesMaster {NS}><p:cSld>"), p.lang, None);
    tree_start(&mut x);
    let mut ctx = Ctx::new(Rels::default(), &[]);
    let nm = p.notes_master.as_ref();
    let (w, h) = nm.map_or((6_858_000, 9_144_000), |m| m.size);
    let mini = |c: Class, bbox: Rect| {
        let mut f = new_placeholder(c, bbox);
        f.empty = true;
        f
    };
    let height = (w as f64 * 0.8 * p.height as f64 / p.width.max(1) as f64) as Emu;
    let (slide, body) = super::notes_master::boxes(p, Rect { x: w / 10, y: h / 12, w: w * 8 / 10, h: height, ..Default::default() }, Rect { x: w / 10, y: h / 2, w: w * 8 / 10, h: h * 4 / 10, ..Default::default() });
    shape(&mut x, &mini(Class::SlideImage, slide), &mut ctx, Role::Master);
    shape(&mut x, &mini(Class::Notes, body), &mut ctx, Role::Master);
    let (shapes, hf) = nm.map(|m| super::notes_master::to_pptx(m, &x.lang(None))).unwrap_or_default();
    x.raw(&shapes);
    x.raw("</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>");
    x.raw(&hf);
    let font = nm.and_then(|m| m.font.as_ref()).map(|f| format!("<a:latin typeface=\"{}\"/>", super::dom::xml_escape(f))).unwrap_or_default();
    x.raw(&format!("<p:notesStyle><a:lvl1pPr><a:defRPr sz=\"{}\">{font}</a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>", nm.map_or(1200, |m| m.letters)));
    x.0
}

fn notes(l: &Slide, p: &Pres, rels: &mut Rels) -> String {
    let mut x = Xml(format!("{HEADER}<p:notes {NS}><p:cSld>"), p.lang, None);
    tree_start(&mut x);
    let mut ctx = Ctx::new(std::mem::take(rels), &[]);
    ctx.slides = p.slides.len();
    let mut m = new_placeholder(Class::SlideImage, Rect::default());
    m.bbox = Rect::default();
    shape(&mut x, &m, &mut ctx, Role::Layout);
    let mut n = new_placeholder(Class::Notes, Rect::default());
    n.empty = false;
    n.text = Some(Box::new(Body { paragraphs: l.notes.clone(), ..Default::default() }));
    shape(&mut x, &n, &mut ctx, Role::Layout);
    *rels = ctx.rels;
    x.raw("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>");
    x.0
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Normal,
    Master,
    /// In layouts and notes: with no position of its own, it is inherited.
    Layout,
}

fn ph(c: Class, idx: Option<u32>) -> String {
    let (t, i) = match c {
        Class::Title => ("title", None),
        Class::CenteredTitle => ("ctrTitle", None),
        Class::Subtitle => ("subTitle", Some(idx.unwrap_or(1))),
        Class::Body | Class::Object => ("", Some(idx.unwrap_or(1))),
        Class::Notes => ("body", Some(1)),
        Class::Date => ("dt", Some(10)),
        Class::Footer => ("ftr", Some(11)),
        Class::Number => ("sldNum", Some(12)),
        Class::Header => ("hdr", Some(13)),
        Class::SlideImage => ("sldImg", None),
        Class::Image => ("pic", Some(idx.unwrap_or(1))),
        Class::Chart => ("chart", Some(idx.unwrap_or(1))),
        Class::Table => ("tbl", Some(idx.unwrap_or(1))),
    };
    let t = if t.is_empty() { String::new() } else { format!(" type=\"{t}\"") };
    let i = i.map(|i| format!(" idx=\"{i}\"")).unwrap_or_default();
    format!("<p:ph{t}{i}/>")
}

/// The part of a picture that is not seen.
fn src_rect(clip: &[f64; 4]) -> String {
    if clip.iter().all(|v| *v == 0.) {
        return String::new();
    }
    let v = clip.map(|v| (v * 100_000.).round() as i64);
    format!("<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", v[0], v[1], v[2], v[3])
}
fn xfrm(x: &mut Xml, c: &Rect, tag: &str) {
    let rot = ((c.rot % 360. + 360.) % 360. * 60_000.).round() as i64;
    let mut a = String::new();
    if rot != 0 && rot != 21_600_000 {
        let _ = write!(a, " rot=\"{rot}\"");
    }
    if c.fh {
        a += " flipH=\"1\"";
    }
    if c.fv {
        a += " flipV=\"1\"";
    }
    let _ = write!(x.0, "<{tag}{a}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></{tag}>", c.x, c.y, c.w.max(0), c.h.max(0));
}

fn srgb(x: &mut Xml, c: &Color) {
    if c.auto {
        let _ = write!(x.0, "<a:sysClr val=\"{}\" lastClr=\"{:06X}\"/>", if c.rgb == 0 { "windowText" } else { "window" }, c.rgb & 0xFFFFFF);
    } else {
        let see = if c.alpha < 1. { format!("<a:alpha val=\"{}\"/>", (c.alpha * 100_000.).round() as i64) } else { String::new() };
        x.raw(&ooxml::theme::picked::dml("a:", c.rgb, &see));
    }
}

/// A picture as a fill; `area` is the size of what it fills.
pub(super) fn blip_fill(rid: &str, tile: Option<&Tile>, alpha: f32, area: Option<[Emu; 2]>) -> String {
    let see = if alpha < 0.999 { format!("<a:alphaModFix amt=\"{}\"/>", (alpha.max(0.) * 100_000.).round()) } else { String::new() };
    format!("<a:blipFill rotWithShape=\"0\"><a:blip r:embed=\"{rid}\">{see}</a:blip>{}</a:blipFill>", super::pictures::to_pptx(tile, area))
}

pub(crate) fn gradient(x: &mut Xml, g: &Gradient) {
    let _ = write!(x.0, "<a:gradFill rotWithShape=\"{}\"><a:gsLst>", !g.stays as u8);
    for (p, c) in &g.stops {
        let _ = write!(x.0, "<a:gs pos=\"{}\">", (p.clamp(0., 1.) * 100_000.).round() as i64);
        srgb(x, c);
        x.raw("</a:gs>");
    }
    x.raw("</a:gsLst>");
    if g.radial {
        let (l, t) = ((g.center.0.clamp(0., 1.) * 100_000.).round() as i64, (g.center.1.clamp(0., 1.) * 100_000.).round() as i64);
        let _ = write!(x.0, "<a:path path=\"{}\"><a:fillToRect l=\"{l}\" t=\"{t}\" r=\"{}\" b=\"{}\"/></a:path>", if g.square { "rect" } else { "circle" }, 100_000 - l, 100_000 - t);
    } else {
        let _ = write!(x.0, "<a:lin ang=\"{}\" scaled=\"0\"/>", ((g.angle as f64 % 360. + 360.) % 360. * 60_000.).round() as i64);
    }
    x.raw("</a:gradFill>");
}
/// A hatch as the pattern it is known to be, or as the nearest one.
pub(crate) fn pattern(x: &mut Xml, h: &Hatch, prst: Option<&str>) {
    let _ = write!(x.0, "<a:pattFill prst=\"{}\"><a:fgClr>", prst.unwrap_or(super::hatch::preset(h)));
    srgb(x, &h.color);
    x.raw("</a:fgClr><a:bgClr>");
    srgb(x, &h.background.unwrap_or(Color { rgb: 0xFFFFFF, alpha: 0., auto: false }));
    x.raw("</a:bgClr></a:pattFill>");
}
fn fill(x: &mut Xml, f: &Fill, ctx: &mut Ctx) {
    match f {
        Fill::Nothing => x.raw("<a:noFill/>"),
        Fill::Solid(c) => {
            x.raw("<a:solidFill>");
            srgb(x, c);
            x.raw("</a:solidFill>");
        }
        Fill::Gradient(g) => gradient(x, g),
        Fill::Trama(h) => pattern(x, h, None),
        Fill::Image { middle, alpha, .. } if ctx.media.get(*middle).is_some_and(|m| m.starts_with('\0')) => {
            let Some((prst, front, behind)) = Medium::pattern(&ctx.media[*middle]) else { return };
            let c = |rgb, alpha| Color { rgb, alpha, auto: false };
            let _ = write!(x.0, "<a:pattFill prst=\"{prst}\"><a:fgClr>");
            srgb(x, &c(front, *alpha));
            x.raw("</a:fgClr><a:bgClr>");
            srgb(x, &behind.map_or(c(0xFF_FFFF, 0.), |b| c(b, *alpha)));
            x.raw("</a:bgClr></a:pattFill>");
        }
        Fill::Image { middle, tile, alpha } => {
            let r = ctx.image(*middle);
            x.raw(&blip_fill(&r, tile.as_ref(), *alpha, ctx.area.take()));
        }
    }
}

fn line(x: &mut Xml, l: &Line, tag: &str) {
    let Some(c) = &l.color else {
        let _ = write!(x.0, "<{tag}><a:noFill/></{tag}>");
        return;
    };
    let cap = l.cap.map_or(String::new(), |c| format!(" cap=\"{}\"", CAPS[c as usize % 3].0));
    let double = if l.double { " cmpd=\"dbl\"" } else { "" };
    let _ = write!(x.0, "<{tag} w=\"{}\"{cap}{double}><a:solidFill>", l.width.max(0));
    srgb(x, c);
    x.raw("</a:solidFill>");
    if let Some(d) = DASHES.iter().find(|d| d.0 == l.dash) {
        let _ = write!(x.0, "<a:prstDash val=\"{}\"/>", d.1);
    } else if let DashStyle::Own(a, b) = l.dash {
        x.raw(&ooxml::dash::own_xml("a", (a, b)));
    }
    match l.join {
        Some(2) => x.raw("<a:miter lim=\"800000\"/>"),
        Some(j) => _ = write!(x.0, "<a:{}/>", JOINS[j as usize % 3]),
        None => {}
    }
    for (k, p, size) in [("a:headEnd", l.begin, l.heads[0]), ("a:tailEnd", l.end, l.heads[1])] {
        if let Some(p) = p {
            let t = match p {
                ArrowHead::Triangle => "triangle",
                ArrowHead::Arrow => "arrow",
                ArrowHead::Stealth => "stealth",
                ArrowHead::Oval => "oval",
                ArrowHead::Diamond => "diamond",
            };
            let size: String = [" w", " len"].iter().zip(size).filter(|s| s.1 != 0).map(|(a, s)| format!("{a}=\"{}\"", if s < 0 { "sm" } else { "lg" })).collect();
            let _ = write!(x.0, "<{k} type=\"{t}\"{size}/>");
        }
    }
    let _ = write!(x.0, "</{tag}>");
}

pub(super) fn geometry(x: &mut Xml, t: &Kind) {
    match t {
        Kind::Geom { prst, aj } => {
            let _ = write!(x.0, "<a:prstGeom prst=\"{}\"><a:avLst>", super::dom::xml_escape(prst));
            for (n, v) in aj {
                let _ = write!(x.0, "<a:gd name=\"{}\" fmla=\"val {v}\"/>", super::dom::xml_escape(n));
            }
            x.raw("</a:avLst></a:prstGeom>");
        }
        Kind::Connector(p) => {
            let _ = write!(x.0, "<a:prstGeom prst=\"{p}\"><a:avLst/></a:prstGeom>");
        }
        Kind::Custom(v) => {
            x.raw("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><a:pathLst>");
            for c in v {
                let r = |v: f64| v.round() as i64;
                let _ = write!(x.0, "<a:path w=\"{}\" h=\"{}\"{}{}>", r(c.w).max(1), r(c.h).max(1), if c.fill { super::outlines::fill_of(c.shade) } else { " fill=\"none\"".into() }, if c.line { "" } else { " stroke=\"0\"" });
                for m in &c.cmds {
                    let pt = |x: f64, y: f64| format!("<a:pt x=\"{}\" y=\"{}\"/>", r(x), r(y));
                    let _ = match m {
                        Cmd::M(a, b) => write!(x.0, "<a:moveTo>{}</a:moveTo>", pt(*a, *b)),
                        Cmd::L(a, b) => write!(x.0, "<a:lnTo>{}</a:lnTo>", pt(*a, *b)),
                        Cmd::C(p) => write!(x.0, "<a:cubicBezTo>{}{}{}</a:cubicBezTo>", pt(p[0], p[1]), pt(p[2], p[3]), pt(p[4], p[5])),
                        Cmd::Q(p) => write!(x.0, "<a:quadBezTo>{}{}</a:quadBezTo>", pt(p[0], p[1]), pt(p[2], p[3])),
                        Cmd::Z => write!(x.0, "<a:close/>"),
                    };
                }
                x.raw("</a:path>");
            }
            x.raw("</a:pathLst></a:custGeom>");
        }
        _ => x.raw("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>"),
    }
}

/// The geometry of a shape; that of a connector, bent where it is.
fn outline(x: &mut Xml, f: &Shape) {
    match (&f.kind, super::extras::get(&f.extras, "bend")) {
        (Kind::Connector(p), Some(v)) => geometry(x, &Kind::Geom { prst: p.clone(), aj: vec![("adj1".into(), v.parse().unwrap_or(50_000))] }),
        (Kind::Connector(p), None) if super::extras::get(&f.extras, "bends").is_some() => {
            let v = super::extras::get(&f.extras, "bends").unwrap_or("");
            geometry(x, &Kind::Geom { prst: p.clone(), aj: v.split(',').enumerate().filter_map(|(k, v)| Some((format!("adj{}", k + 1), v.parse().ok()?))).collect() });
        }
        _ => {
            let begin = x.0.len();
            geometry(x, &f.kind);
            if let (Kind::Custom(_), Some(&[l, t, r, b])) = (&f.kind, f.area.as_deref()) {
                let v = [("wa", "w", l), ("ha", "h", t), ("we", "w", 1. - r), ("he", "h", 1. - b)].map(|(n, of, v)| format!("<a:gd name=\"{n}\" fmla=\"*/ {of} {} 100000\"/>", (v * 100_000.).round() as i64)).concat();
                let area = x.0.split_off(begin).replacen("<a:gdLst/>", &format!("<a:gdLst>{v}</a:gdLst>"), 1).replacen("<a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/>", "<a:rect l=\"wa\" t=\"ha\" r=\"we\" b=\"he\"/>", 1);
                x.0 += &area;
            }
        }
    }
}

/// The styles of the tables among some shapes.
fn table_styles<'a>(shapes: &'a [Shape], o: &mut std::collections::BTreeSet<&'a str>) {
    for f in shapes {
        match &f.kind {
            Kind::Table(t) => o.extend(t.style.as_deref()),
            Kind::Group(h) => table_styles(h, o),
            _ => {}
        }
    }
}

/// Links from a connector to other shapes on the same slide, in `p:cNvCxnSpPr`.
fn cxn(f: &Shape, ctx: &Ctx) -> String {
    let e = f.link.unwrap_or(Link { begin: None, end: None });
    let mut o = String::new();
    for (k, l) in [("a:stCxn", e.begin), ("a:endCxn", e.end)] {
        if let Some((id, idx)) = l {
            if let Some(i) = ctx.ids.get(&id) {
                let idx = ctx.sites.get(&(id, idx)).copied().unwrap_or(if super::glue::own(idx).is_some() { idx % 1000 } else { idx });
                let _ = write!(o, "<{k} id=\"{i}\" idx=\"{idx}\"/>");
            }
        }
    }
    let held = super::look::pptx_ratio(&f.look).to_string() + &super::look::pptx_locks(&f.look);
    if !held.is_empty() {
        o.insert_str(0, &format!("<a:cxnSpLocks{held}/>"));
    }
    if o.is_empty() { "<p:cNvCxnSpPr/>".into() } else { format!("<p:cNvCxnSpPr>{o}</p:cNvCxnSpPr>") }
}

fn shape(x: &mut Xml, f: &Shape, ctx: &mut Ctx, role: Role) {
    if !super::equations::has(f) {
        return as_it_is(x, f, ctx, role);
    }
    let begin = x.0.len();
    ctx.written.clear();
    as_it_is(x, f, ctx, role);
    let s = x.0.split_off(begin);
    let written = std::mem::take(&mut ctx.written);
    let picture = super::equations::stand_in(f, ctx.equations).map(|(m, place)| {
        let id = s.split_once(" id=\"").and_then(|x| x.1.split_once('"')).map_or("0", |x| x.0);
        let said = f.text.iter().flat_map(|t| &t.paragraphs).map(|p| p.text()).collect::<String>();
        let mut o = Xml::default();
        let _ = write!(o.0, "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"{}\" descr=\"{}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>", super::dom::xml_escape(&f.name), super::dom::xml_escape(said.trim()), ctx.image(m));
        xfrm(&mut o, &place, "a:xfrm");
        o.raw("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>");
        o.0
    });
    super::equations::pair(x, &s, &written, picture);
}
const GROUP_ENDS: &str = "</p:grpSp>";
fn as_it_is(x: &mut Xml, f: &Shape, ctx: &mut Ctx, role: Role) {
    let begin = x.0.len();
    without_own(x, f, ctx, role);
    if x.0.len() > begin && !matches!(f.kind, Kind::Group(_)) {
        with_own(x, f, ctx, begin);
    }
}
/// What only a PPTX says of it, over what is written from there on.
fn with_own(x: &mut Xml, f: &Shape, ctx: &mut Ctx, begin: usize) {
    if let Some(own) = super::extras::get(&f.extras, super::extras::OWN) {
        ppt_kept::put_object(&Some(own.into()), begin, &mut x.0, &mut |to| ppt_kept::over(ctx.click(to), false));
    }
}
fn without_own(x: &mut Xml, f: &Shape, ctx: &mut Ctx, role: Role) {
    let id = ctx.id_of(f);
    let name = if f.name.is_empty() { ooxml::numbered("Forma", &id) } else { f.name.clone() };
    let description = f.description.as_ref().map(|d| format!(" descr=\"{}\"", super::dom::xml_escape(d))).unwrap_or_default();
    let title = super::extras::get(&f.extras, "title").map(|t| format!(" title=\"{}\"", super::dom::xml_escape(t))).unwrap_or_default();
    let click = f.click.as_ref().filter(|_| f.clip.is_none()).and_then(|c| ctx.click(c));
    let cnv = format!("<p:cNvPr id=\"{id}\" name=\"{}\"{description}{title}{}{}", super::dom::xml_escape(&name), if f.hidden { " hidden=\"1\"" } else { "" }, {
        let map = f.map.as_ref().filter(|_| f.clip.is_none());
        let list = if f.look.decorative { ooxml::decorative::ext_list(&map.map_or(String::new(), |m| m.one())) } else { map.map_or(String::new(), |m| m.ext_list()) };
        let inside = click.unwrap_or_default() + &list;
        if inside.is_empty() { "/>".into() } else { format!(">{inside}</p:cNvPr>") }
    });
    let mut extras = super::glue::to_extras(f);
    if let Some(e) = f.link.as_ref().filter(|_| f.text.is_some()) {
        // With a label it is not a `p:cxnSp`, which has no text.
        let v = [e.begin, e.end].map(|l| l.and_then(|(id, k)| Some(format!("{}:{}", ctx.ids.get(&id)?, if super::glue::own(k).is_some() { k % 4 } else { k }))).unwrap_or_default());
        if v.iter().any(|v| !v.is_empty()) {
            extras.push(("ends".into(), v.join(",")));
        }
    }
    let ext = super::extras::shape_ext(&extras);
    let mut nvpr = match f.placeholder {
        Some(m) => format!("<p:nvPr>{}{ext}</p:nvPr>", ph(m.class, m.idx)),
        None if ext.is_empty() => "<p:nvPr/>".into(),
        None => format!("<p:nvPr>{ext}</p:nvPr>"),
    };
    let mut cnv = cnv;
    if let (Some(c), Kind::Image { .. }) = (&f.clip, &f.kind) {
        if c.play != Default::default() {
            ctx.clips.extend(id.parse().ok().map(|id| (id, (**c).clone())));
        }
        let d = ctx.media.get(c.middle).cloned().unwrap_or_default();
        let link = ctx.rels.set(if c.video { "video" } else { "audio" }, &d, false);
        let media = ctx.rels.set(super::media::REL_MEDIA, &d, false);
        // One extLst: the carried ODF attributes go next to the media's own extension.
        let carried = ext.strip_prefix("<p:extLst>").and_then(|e| e.strip_suffix("</p:extLst>")).unwrap_or("");
        nvpr = format!("<p:nvPr>{}</p:nvPr>", super::media::pptx_nvpr(c, &link, &media, &mut |i, kind| ctx.rels.set(kind, ctx.media.get(i).map_or("", |m| m.as_str()), false)).replacen("</p:extLst>", &format!("{carried}</p:extLst>"), 1));
        cnv = match cnv.strip_suffix("</p:cNvPr>").and_then(|c| c.split_once('>')) {
            // Before the extensions.
            Some((tag, inside)) => format!("{tag}>{}{inside}</p:cNvPr>", super::media::PPTX_CLICK),
            None => cnv.replacen("/>", &format!(">{}</p:cNvPr>", super::media::PPTX_CLICK), 1),
        };
    }
    let position = |x: &mut Xml| {
        if role != Role::Layout || f.bbox.w > 0 {
            xfrm(x, &f.bbox, "a:xfrm");
        }
    };
    let held = super::look::pptx_locks(&f.look);
    match &f.kind {
        Kind::Image { middle, clip } if f.object.is_some() => {
            let Some((i, o)) = &f.object else { return };
            let r = ctx.image(*middle);
            let data = ctx.rels.set(o.relationship(), &format!("../embeddings/{}", o.part(*i)), false);
            let b = Rect { rot: 0., fh: false, fv: false, ..f.bbox };
            let _ = write!(x.0, "<p:graphicFrame><p:nvGraphicFramePr>{cnv}<p:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"{held}/></p:cNvGraphicFramePr>{nvpr}</p:nvGraphicFramePr>");
            xfrm(x, &b, "p:xfrm");
            let _ = write!(x.0, "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/presentationml/2006/ole\"><p:oleObj name=\"\" r:id=\"{data}\" imgW=\"{}\" imgH=\"{}\" progId=\"{}\"><p:embed/><p:pic><p:nvPicPr><p:cNvPr id=\"0\" name=\"\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{r}\">{}</a:blip>{}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>", b.w.max(0), b.h.max(0), super::dom::xml_escape(&o.prog), f.look.seen.xml(), src_rect(clip));
            // The frame cannot be turned nor have a line: its picture can.
            xfrm(x, &f.bbox, "a:xfrm");
            x.raw("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>");
            if let Some(r) = &f.fill {
                ctx.area = Some(super::pictures::around(&f.bbox));
                fill(x, r, ctx);
            }
            if let Some(l) = &f.line {
                line(x, l, "a:ln");
            }
            x.raw(&super::look::pptx_effects(&f.look));
            x.raw("</p:spPr></p:pic></p:oleObj></a:graphicData></a:graphic></p:graphicFrame>");
        }
        Kind::Image { middle, clip } => {
            let r = ctx.image(*middle);
            let _ = write!(x.0, "<p:pic><p:nvPicPr>{cnv}<p:cNvPicPr><a:picLocks noChangeAspect=\"{}\"{held}/></p:cNvPicPr>{nvpr}</p:nvPicPr><p:blipFill>", (f.look.ratio != Some(false)) as u8);
            let _ = write!(x.0, "<a:blip r:embed=\"{r}\">{}</a:blip>", f.look.seen.xml());
            x.raw(&src_rect(clip));
            x.raw("<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>");
            position(x);
            x.raw(&super::look::pptx_outline(&f.look));
            if let Some(r) = &f.fill {
                ctx.area = Some(super::pictures::around(&f.bbox));
                fill(x, r, ctx);
            }
            if let Some(l) = &f.line {
                line(x, l, "a:ln");
            }
            x.raw(&super::look::pptx_effects(&f.look));
            x.raw("</p:spPr></p:pic>");
        }
        Kind::Table(t) => {
            let _ = write!(x.0, "<p:graphicFrame><p:nvGraphicFramePr>{cnv}<p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"{}{held}/></p:cNvGraphicFramePr>{nvpr}</p:nvGraphicFramePr>", super::look::pptx_ratio(&f.look));
            xfrm(x, &Rect { fh: false, fv: false, ..f.bbox }, "p:xfrm");
            x.raw("<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\">");
            let shadow = super::look::Look { shadow: f.look.shadow.clone(), ..Default::default() };
            table(x, t, &super::look::pptx_effects(&shadow), ctx);
            x.raw("</a:graphicData></a:graphic></p:graphicFrame>");
        }
        Kind::Chart(i) => {
            let mut at = Xml::default();
            xfrm(&mut at, &Rect { fh: false, fv: false, ..f.bbox }, "p:xfrm");
            let frame = |g: &str| format!("<p:graphicFrame><p:nvGraphicFramePr>{cnv}<p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"{held}/></p:cNvGraphicFramePr>{nvpr}</p:nvGraphicFramePr>{}{g}</p:graphicFrame>", at.0);
            let modern = ctx.charts.get(*i).and_then(|c| c.modern.as_deref());
            x.raw(&crate::chart::drawn(i + 1, modern, |k, t| ctx.rels.set(k, &format!("../{t}"), false), frame));
        }
        Kind::Group(v) => {
            let begin = x.0.len();
            let ratio = super::look::pptx_ratio(&f.look);
            let locks = if held.is_empty() && ratio.is_empty() { "<p:cNvGrpSpPr/>".into() } else { format!("<p:cNvGrpSpPr><a:grpSpLocks{ratio}{held}/></p:cNvGrpSpPr>") };
            let _ = write!(x.0, "<p:grpSp><p:nvGrpSpPr>{cnv}{locks}{nvpr}</p:nvGrpSpPr><p:grpSpPr>");
            let c = &f.bbox;
            let _ = write!(x.0, "<a:xfrm><a:off x=\"{0}\" y=\"{1}\"/><a:ext cx=\"{2}\" cy=\"{3}\"/><a:chOff x=\"{0}\" y=\"{1}\"/><a:chExt cx=\"{2}\" cy=\"{3}\"/></a:xfrm></p:grpSpPr>", c.x, c.y, c.w.max(0), c.h.max(0));
            // Before what is in it, that would be gone through again in each group.
            x.raw(GROUP_ENDS);
            with_own(x, f, ctx, begin);
            x.0.truncate(x.0.len() - GROUP_ENDS.len());
            for h in v {
                shape(x, h, ctx, Role::Normal);
            }
            x.raw(GROUP_ENDS);
        }
        Kind::Connector(_) if f.text.is_none() => {
            let _ = write!(x.0, "<p:cxnSp><p:nvCxnSpPr>{cnv}{}{nvpr}</p:nvCxnSpPr><p:spPr>", cxn(f, ctx));
            position(x);
            outline(x, f);
            if let Some(l) = &f.line {
                line(x, l, "a:ln");
            }
            x.raw(&super::look::pptx_effects(&f.look));
            x.raw("</p:spPr></p:cxnSp>");
        }
        _ => {
            let text_box = f.placeholder.is_none() && f.fill == Some(Fill::Nothing) && f.line.as_ref().is_none_or(|l| l.color.is_none()) && matches!(&f.kind, Kind::Geom { prst, .. } if prst == "rect");
            let locks = match (f.look.ratio == Some(true), &*held) {
                (false, "") => "/>".to_string(),
                (ratio, _) => format!("><a:spLocks{}{held}/></p:cNvSpPr>", if ratio { " noChangeAspect=\"1\"" } else { "" }),
            };
            let _ = write!(x.0, "<p:sp><p:nvSpPr>{cnv}<p:cNvSpPr{}{}{nvpr}</p:nvSpPr><p:spPr>", if text_box && f.text.is_some() { " txBox=\"1\"" } else { "" }, locks);
            if role != Role::Layout || f.bbox.w > 0 {
                position(x);
                if f.placeholder.is_none() || role == Role::Master || !matches!(&f.kind, Kind::Geom { prst, .. } if prst == "rect") {
                    outline(x, f);
                }
            }
            // A fontwork's fill, line and shadow are those of its letters.
            let warp = f.text.as_ref().is_some_and(|t| t.warp.is_some());
            let mut letters = Xml(String::new(), x.1, None);
            if warp {
                // In a run the outline goes before the fill.
                if let Some(l) = &f.line {
                    line(&mut letters, l, "a:ln");
                }
                if let Some(r) = &f.fill {
                    fill(&mut letters, r, ctx);
                }
            } else {
                if let Some(r) = &f.fill {
                    ctx.area = Some(super::pictures::around(&f.bbox));
                    fill(x, r, ctx);
                }
                if let Some(l) = &f.line {
                    line(x, l, "a:ln");
                }
            }
            if warp {
                letters.raw(&super::look::pptx_effects(&f.look));
                x.raw("<a:noFill/><a:ln><a:noFill/></a:ln>");
            } else {
                x.raw(&super::look::pptx_effects(&f.look));
            }
            x.raw("</p:spPr>");
            match &f.text {
                Some(t) if warp => {
                    let begin = x.0.len();
                    body(x, t, ctx, false);
                    let b = super::fontwork::paint_runs(&x.0[begin..], &letters.0);
                    x.0.truncate(begin);
                    x.0.push_str(&b);
                }
                Some(t) if !(f.empty && role == Role::Normal) => {
                    let begin = x.0.len();
                    x.2 = super::extras::get(&f.extras, super::extras::LETTERS).and_then(super::look::letters_glow);
                    body(x, t, ctx, f.placeholder.is_some() && role == Role::Normal);
                    x.2 = None;
                    // The box of a connector turns to leave its shapes; its label does not.
                    if let Some(i) = x.0[begin..].find("<a:bodyPr").filter(|_| !t.upright && f.bbox.rot != 0. && matches!(&f.kind, Kind::Connector(p) if p != "line")) {
                        x.0.insert_str(begin + i + 9, " upright=\"1\"");
                    }
                }
                Some(t) if role == Role::Normal && waiting_letters(f).is_some() => {
                    x.raw("<p:txBody>");
                    box_of(x, t, true, "a:bodyPr");
                    if let Some(p) = waiting_letters(f) {
                        paragraph(x, &p, ctx);
                    }
                    x.raw("</p:txBody>");
                }
                t if f.placeholder.is_some() && role != Role::Layout => {
                    x.raw("<p:txBody>");
                    // What is typed there later has the box that it says now.
                    match t {
                        Some(t) if role == Role::Normal => box_of(x, t, true, "a:bodyPr"),
                        _ => x.raw("<a:bodyPr/><a:lstStyle/>"),
                    }
                    // In the master, the text of the fields shows on every slide.
                    match f.placeholder.map(|m| m.class) {
                        Some(Class::Number) if role == Role::Master => {
                            let _ = write!(x.0, "<a:p><a:fld id=\"{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}\" type=\"slidenum\"><a:rPr{0}/><a:t>‹#›</a:t></a:fld><a:endParaRPr{0}/></a:p>", x.lang(None));
                        },
                        _ => empty_paragraph(x),
                    }
                    x.raw("</p:txBody>");
                }
                _ if f.placeholder.is_some() => {
                    x.raw("<p:txBody><a:bodyPr/><a:lstStyle/>");
                    empty_paragraph(x);
                    x.raw("</p:txBody>");
                }
                _ => {}
            }
            if let Some(k) = f.id.filter(|_| x.0.ends_with("</p:txBody>")) {
                ctx.texts.insert(k);
            }
            x.raw("</p:sp>");
        }
    }
}

fn empty_paragraph(x: &mut Xml) {
    let _ = write!(x.0, "<a:p><a:endParaRPr{}/></a:p>", x.lang(None));
}

fn body(x: &mut Xml, t: &Body, ctx: &mut Ctx, placeholder: bool) {
    x.raw("<p:txBody>");
    body_inner(x, t, ctx, placeholder, "a:bodyPr");
    x.raw("</p:txBody>");
}

fn body_inner(x: &mut Xml, t: &Body, ctx: &mut Ctx, placeholder: bool, bodypr: &str) {
    box_of(x, t, placeholder, bodypr);
    if t.paragraphs.is_empty() && t.waiting.is_none() {
        empty_paragraph(x);
    }
    for p in t.paragraphs.iter().chain(t.waiting.as_deref().filter(|_| t.paragraphs.is_empty())) {
        paragraph(x, p, ctx);
    }
}

/// How the box of a text is, without its paragraphs.
fn box_of(x: &mut Xml, t: &Body, placeholder: bool, bodypr: &str) {
    let mut a = String::new();
    if let Some([l, tt, r, b]) = t.margins {
        let _ = write!(a, " lIns=\"{}\" tIns=\"{}\" rIns=\"{}\" bIns=\"{}\"", l.max(0), tt.max(0), r.max(0), b.max(0));
    }
    if t.vertical {
        let _ = write!(a, " vert=\"{}\"", if t.upwards { "vert270" } else { t.way.unwrap_or("vert") });
    }
    a += &super::look::columns_to_pptx(t);
    match t.wrap {
        Some(false) => a += " wrap=\"none\"",
        Some(true) => a += " wrap=\"square\"",
        None => {}
    }
    if let Some(an) = t.anchor {
        a += match an {
            TextAnchor::Top => " anchor=\"t\"",
            TextAnchor::Medium => " anchor=\"ctr\"",
            TextAnchor::Bottom => " anchor=\"b\"",
        };
    }
    if t.centered {
        a += " anchorCtr=\"1\"";
    }
    if t.turn != 0. {
        let _ = write!(a, " rot=\"{}\"", (t.turn * 60_000.).round() as i64);
    }
    if t.upright {
        a += " upright=\"1\"";
    }
    let _ = write!(x.0, "<{bodypr}{a}>");
    if let Some(w) = &t.warp {
        x.raw(&super::fontwork::pptx(w));
    }
    match t.fitting {
        Some(Wrap::Shrink(e, l)) if e < 0.999 || l > 0.001 => {
            let line = if l > 0.001 { format!(" lnSpcReduction=\"{}\"", (l * 1000.).round() as i64 * 100) } else { String::new() };
            let _ = write!(x.0, "<a:normAutofit fontScale=\"{}\"{line}/>", (e * 1000.).round() as i64 * 100);
        }
        Some(Wrap::Shrink(..)) => x.raw("<a:normAutofit/>"),
        Some(Wrap::Shape) => x.raw("<a:spAutoFit/>"),
        Some(Wrap::Nothing) if !placeholder || t.never_shrinks => x.raw("<a:noAutofit/>"),
        _ => {}
    }
    let _ = write!(x.0, "</{bodypr}><a:lstStyle/>");
}

fn space(x: &mut Xml, k: &str, e: &Space) {
    let (kind, v) = space_value(e);
    let _ = write!(x.0, "<{k}><a:{kind} val=\"{v}\"/></{k}>");
}
fn space_value(e: &Space) -> (&'static str, i64) {
    match e {
        Space::Pct(p) => ("spcPct", (p * 100_000.).round().clamp(0., 13_200_000.) as i64),
        Space::Pt(p) | Space::Least(p) | Space::Added(p) => ("spcPts", (p * 100.).round().clamp(0., 158_400.) as i64),
    }
}

/// Paragraph properties (`a:pPr` or `a:lvlNpPr`) with their default font. `of` has the letters of its lines.
fn ppr(x: &mut Xml, tag: &str, p: &Paragraph, of: &Paragraph, def: Option<&Char>, letters: Option<f32>, mut ctx: Option<&mut Ctx>) {
    let mut a = String::new();
    if p.level > 0 && tag == "a:pPr" {
        let _ = write!(a, " lvl=\"{}\"", p.level.min(8));
    }
    if let Some(m) = p.margin_left {
        let _ = write!(a, " marL=\"{}\"", m.clamp(0, 51_206_400));
    }
    if let Some(m) = p.margin_right {
        let _ = write!(a, " marR=\"{}\"", m.clamp(0, 51_206_400));
    }
    if let Some(s) = p.indent {
        let _ = write!(a, " indent=\"{}\"", s.clamp(-51_206_400, 51_206_400));
    }
    if let Some(t) = p.tab {
        let _ = write!(a, " defTabSz=\"{t}\"");
    }
    if let Some(al) = p.align {
        a += match al {
            Align::Left => " algn=\"l\"",
            Align::Center => " algn=\"ctr\"",
            Align::Right => " algn=\"r\"",
            Align::Just => " algn=\"just\"",
        };
    }
    if let Some(r) = p.rtl {
        a += if r { " rtl=\"1\"" } else { " rtl=\"0\"" };
    }
    let begin = x.0.len();
    let _ = write!(x.0, "<{tag}{a}>");
    if let Some(e) = &p.line_spacing {
        space(x, "a:lnSpc", &e.plain(of));
    }
    if let Some(e) = &p.before {
        space(x, "a:spcBef", e);
    }
    if let Some(e) = &p.after {
        space(x, "a:spcAft", e);
    }
    match &p.bullet {
        Some(Bullet::Nothing) => x.raw("<a:buNone/>"),
        Some(Bullet::CharProps { c, font, color, size }) => {
            if let Some(col) = color {
                x.raw("<a:buClr>");
                srgb(x, col);
                x.raw("</a:buClr>");
            }
            if let Some(t) = size {
                x.raw(&t.pptx());
            }
            if let Some(f) = font {
                let _ = write!(x.0, "<a:buFont typeface=\"{}\"/>", super::dom::xml_escape(&office_font(f)));
            }
            let _ = write!(x.0, "<a:buChar char=\"{}\"/>", super::dom::xml_escape(&office_char(c)));
        }
        Some(b @ Bullet::Image { middle, .. }) => {
            if let Some(ctx) = ctx.as_deref_mut().filter(|c| c.media.get(*middle).is_some()) {
                let r = ctx.image(*middle);
                x.raw(&super::pictures::bullet_pptx(b, letters, p, &r));
            } else {
                x.raw("<a:buChar char=\"•\"/>");
            }
        }
        Some(Bullet::Num { kind, start, color, size }) => {
            if let Some(col) = color {
                x.raw("<a:buClr>");
                srgb(x, col);
                x.raw("</a:buClr>");
            }
            if let Some(t) = size {
                x.raw(&t.pptx());
            }
            let begin = if *start > 1 { format!(" startAt=\"{start}\"") } else { String::new() };
            // A number is in the letters of its text, and not in the font of the bullets of its level.
            let _ = write!(x.0, "<a:buFontTx/><a:buAutoNum type=\"{}\"{begin}/>", super::dom::xml_escape(kind));
        }
        None => {}
    }
    if let Some(tabs) = &p.tabs {
        x.raw("<a:tabLst>");
        for (at, kind) in tabs {
            let kind = match kind {
                TabKind::Left => "l",
                TabKind::Center => "ctr",
                TabKind::Right => "r",
                TabKind::Decimal => "dec",
            };
            let _ = write!(x.0, "<a:tab pos=\"{}\" algn=\"{kind}\"/>", (*at).clamp(0, 51_206_400));
        }
        x.raw("</a:tabLst>");
    }
    if let Some(d) = def {
        rpr(x, "a:defRPr", d, ctx);
    }
    let mut ext = super::tabs::to_pptx(p);
    // OOXML has no margins that go out.
    for (k, m) in [("left", p.margin_left), ("right", p.margin_right)] {
        if let Some(m) = m.filter(|m| *m < 0) {
            let _ = write!(ext, " {k}=\"{}\"", m.max(-51_206_399));
        }
    }
    // Hundredths of a point, as the rest of them.
    if let Some((k, v)) = match p.line_spacing {
        Some(Space::Least(v)) => Some(("least", v)),
        Some(Space::Added(v)) => Some(("added", v)),
        _ => None,
    } {
        let (kind, with) = p.line_spacing.map_or(("", 0), |s| space_value(&s.plain(of)));
        let with = ooxml::odf_lines::stamp(kind, &with.to_string());
        let _ = write!(ext, " {k}=\"{}\" with=\"{with}\"", (v * 100.).round().clamp(0., 158_400.) as i64);
    }
    if !ext.is_empty() {
        let _ = write!(x.0, "<a:extLst><a:ext uri=\"{0}\"><ro:odf xmlns:ro=\"{0}\"{ext}/></a:ext></a:extLst>", super::extras::URI);
    }
    let _ = write!(x.0, "</{tag}>");
    let rule = if matches!(p.bullet, Some(Bullet::Num { .. })) { &ppt_kept::NUMBERED } else { &ppt_kept::PARAGRAPH };
    ppt_kept::put(rule, &p.own, begin, &mut x.0, &mut |_| None);
}

/// OpenSymbol bullets do not exist in Office.
fn office_font(f: &str) -> String {
    match f {
        "OpenSymbol" | "StarSymbol" => "Arial".into(),
        f => f.into(),
    }
}
fn office_char(c: &str) -> String {
    match c {
        "●" => "•".into(),
        c => c.into(),
    }
}

/// With the distance between its tabs, which OOXML does not say for all of the presentation.
fn with_tab(n: &Level, p: &Pres) -> Level {
    Level { tab: n.tab.or(p.tab).filter(|t| *t != super::tabs::OF_POWERPOINT), ..n.clone() }
}
fn level_style(x: &mut Xml, tag: &str, n: &Level, ctx: &mut Ctx) {
    ppr(x, tag, n, n, Some(&n.end), n.end.size, Some(ctx));
}

fn rpr(x: &mut Xml, tag: &str, l: &Char, mut ctx: Option<&mut Ctx>) {
    let begin = x.0.len();
    letters(x, tag, l, ctx.as_deref_mut());
    ppt_kept::put(&ppt_kept::LETTERS, &l.own, begin, &mut x.0, &mut |to| ppt_kept::over(ctx.as_deref_mut()?.click(to), true));
}
fn letters(x: &mut Xml, tag: &str, l: &Char, ctx: Option<&mut Ctx>) {
    let hlink = ctx.as_ref().and_then(|c| c.theme.by_name("hlink"));
    let link = l.link.as_ref().zip(ctx).and_then(|(l, ctx)| ctx.click(l));
    // In ODF a link says how it looks. As links look by themselves here, it is not said: it would stay
    // once the link is taken away.
    let usual = link.is_some() && l.underline == Some(Under::SIMPLE) && l.color.as_ref().is_some_and(|c| !c.auto && c.alpha >= 1. && Some(c.rgb) == hlink);
    let plain = usual.then(|| Char { color: None, underline: None, ..l.clone() });
    let l = plain.as_ref().unwrap_or(l);
    let mut a = x.lang(l.lang);
    if let Some(t) = l.size {
        let _ = write!(a, " sz=\"{}\"", (t * 100.).round().clamp(100., 400_000.) as i64);
    }
    if let Some(b) = l.bold {
        a += if b { " b=\"1\"" } else { " b=\"0\"" };
    }
    if let Some(b) = l.italic {
        a += if b { " i=\"1\"" } else { " i=\"0\"" };
    }
    if let Some(b) = l.underline {
        let _ = write!(a, " u=\"{}\"", b.kind.unwrap_or("none"));
    }
    if let Some(b) = l.strike {
        let _ = write!(a, " strike=\"{}\"", ["noStrike", "sngStrike", "dblStrike"][b as usize % 3]);
    }
    if let Some(k) = l.caps {
        let _ = write!(a, " cap=\"{}\"", ["none", "all", "small"][k as usize % 3]);
    }
    if let Some(p) = l.spacing {
        let _ = write!(a, " spc=\"{}\"", (p.clamp(-200., 200.) * 100.).round() as i64);
    }
    if let Some(b) = l.base.filter(|b| *b != 0) {
        let _ = write!(a, " baseline=\"{}\"", b.clamp(-100, 100) * 1000);
    }
    let under = l.underline.and_then(|u| u.kind.and(u.color));
    let glow = x.2.as_ref().filter(|_| tag == "a:rPr").cloned();
    if l.more.is_none() && glow.is_none() && l.color.is_none() && l.font.is_none() && link.is_none() && l.fill.is_none() && under.is_none() && l.outline != Some(true) && l.shadow.is_none() && l.asian.is_none() && l.complex.is_none() {
        let _ = write!(x.0, "<{tag}{a}/>");
        return;
    }
    let _ = write!(x.0, "<{tag}{a}>");
    let hollow = l.outline == Some(true);
    if hollow || l.color.is_some() {
        x.raw(if hollow { "<a:ln w=\"9525\"><a:solidFill>" } else { "<a:solidFill>" });
        match &l.color {
            Some(c) => srgb(x, c),
            None => x.raw("<a:schemeClr val=\"tx1\"/>"),
        }
        x.raw(if hollow { "</a:solidFill></a:ln><a:noFill/>" } else { "</a:solidFill>" });
    }
    if glow.is_some() || l.shadow.is_some() {
        x.raw("<a:effectLst>");
        x.raw(glow.as_deref().unwrap_or(""));
        if l.shadow == Some(true) {
            x.raw(ooxml::letter_fx::SHADOW);
        }
        x.raw("</a:effectLst>");
    }
    if let Some(c) = l.fill {
        x.raw("<a:highlight>");
        srgb(x, &Color::from_rgb(c));
        x.raw("</a:highlight>");
    }
    if let Some(c) = under {
        x.raw("<a:uFill><a:solidFill>");
        srgb(x, &Color::from_rgb(c));
        x.raw("</a:solidFill></a:uFill>");
    }
    for (k, own) in [("latin", None), ("ea", l.asian.as_ref()), ("cs", l.complex.as_ref())] {
        if let Some(f) = own.or(l.font.as_ref()) {
            let _ = write!(x.0, "<a:{k} typeface=\"{}\"/>", super::dom::xml_escape(f));
        }
    }
    let link = link.unwrap_or_default();
    // PowerPoint would paint it with the colour of the theme for links.
    let own = if l.color.is_some() && !link.is_empty() { ooxml::link::keeps_colour("a") } else { Default::default() };
    match (link.strip_suffix("</a:hlinkClick>"), link.strip_suffix("/>")) {
        (Some(l), _) => x.raw(&format!("{l}{own}</a:hlinkClick>")),
        (_, Some(l)) if !own.is_empty() => x.raw(&format!("{l}>{own}</a:hlinkClick>")),
        _ => x.raw(&link),
    }
    x.raw(&super::letters::to_pptx(l));
    let _ = write!(x.0, "</{tag}>");
}

fn paragraph(x: &mut Xml, p: &Paragraph, ctx: &mut Ctx) {
    x.raw("<a:p>");
    let empty = Paragraph { level: p.level, ..Default::default() };
    let pp = Paragraph { runs: vec![], end: Char::default(), ..p.clone() };
    if pp != empty || p.level > 0 {
        let letters = p.runs.iter().find_map(|r| if let Run::Text(_, c) = r { c.size } else { None }).or(p.end.size);
        ppr(x, "a:pPr", &pp, p, None, letters, Some(ctx));
    }
    for t in &p.runs {
        match t {
            Run::Text(s, l) => {
                // Line breaks inside the text are `a:br`.
                for (i, chunk) in s.split('\n').enumerate() {
                    if i > 0 {
                        x.raw("<a:br>");
                        rpr(x, "a:rPr", l, None);
                        x.raw("</a:br>");
                    }
                    if !chunk.is_empty() {
                        let field = ppt_kept::field(&l.own);
                        match field {
                            Some(k) => _ = write!(x.0, "<a:fld id=\"{{0C1E7B52-6D0A-4B7E-9C5B-3A0D6E2F9B14}}\" type=\"{k}\">"),
                            None => x.raw("<a:r>"),
                        }
                        rpr(x, "a:rPr", l, Some(ctx));
                        x.raw("<a:t>");
                        x.text(chunk);
                        x.raw(if field.is_some() { "</a:t></a:fld>" } else { "</a:t></a:r>" });
                    }
                }
            }
            Run::Equation(e, l) => {
                let one = |s: equations::Style| {
                    use equations::Char::*;
                    let mut r = Xml(String::new(), x.1, None);
                    let own = Char { size: l.size, color: l.color, lang: l.lang, font: Some("Cambria Math".into()), bold: matches!(s.letter, Bold | BoldItalic).then_some(true), italic: Some(!s.normal && !matches!(s.letter, Upright | Bold)), ..Default::default() };
                    rpr(&mut r, "a:rPr", &own, None);
                    r.0
                };
                let m = super::equations::to_pptx(e, p.align, &one);
                let mut said = Xml("<a:r>".into(), x.1, None);
                rpr(&mut said, "a:rPr", l, None);
                said.raw("<a:t>");
                said.text(&super::equations::said(e));
                said.raw("</a:t></a:r>");
                x.raw(&m);
                ctx.written.push((m, said.0));
            }
            Run::Break(l) => {
                x.raw("<a:br>");
                rpr(x, "a:rPr", l, None);
                x.raw("</a:br>");
            }
            Run::Field(c, s, l) => {
                let date;
                let (kind, id) = match c {
                    Field::Number => ("slidenum", "{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}"),
                    Field::Count => ("slidecount", "{5D2C7A56-0C5B-4B0C-8E43-7B1C5E0F9D21}"),
                    Field::Date(n) | Field::Hour(n) => {
                        date = format!("datetime{n}");
                        (date.as_str(), if super::dates::is_time(*n) { "{2A0A8A44-6E6B-4F7D-9C43-2B1E0E5E1A3B}" } else { "{1D8BD707-D9CF-40AE-B4C6-C98DA3205C09}" })
                    }
                    Field::PageName => ("slidename", "{3B360DDE-403A-4F61-87CB-A24DFB672976}"),
                    Field::File(k) => (FILE_PARTS[*k].0, "{6F7A00F0-ECDB-4B11-B633-F725D1D13621}"),
                    Field::Author => ("author", "{25C4D441-E854-42F5-BAD9-8E8D633D9C50}"),
                };
                let kind = ppt_kept::field(&l.own).filter(|k| k.starts_with("datetime") && matches!(c, Field::Date(_) | Field::Hour(_))).unwrap_or(kind);
                let _ = write!(x.0, "<a:fld id=\"{id}\" type=\"{kind}\">");
                rpr(x, "a:rPr", l, None);
                x.raw("<a:t>");
                match c {
                    Field::Number if s.is_empty() => x.text("‹#›"),
                    // LibreOffice shows what is written in that of a footer, and nothing if there is nothing.
                    Field::Date(_) | Field::Hour(_) if s.is_empty() => x.text(&ooxml::shown_dates::shown(kind, &[l.lang.as_ref().map(|l| l.as_str())]).unwrap_or_default()),
                    _ => x.text(s),
                }
                x.raw("</a:t></a:fld>");
            }
        }
    }
    rpr(x, "a:endParaRPr", &p.end, None);
    x.raw("</a:p>");
}

fn table(x: &mut Xml, t: &Table, shadow: &str, ctx: &mut Ctx) {
    let _ = write!(x.0, "<a:tbl><a:tblPr{}>{}</a:tblPr><a:tblGrid>", super::table_style::FLAGS.iter().zip(t.parts).filter(|f| f.1).map(|f| format!(" {}=\"1\"", f.0 .0)).collect::<String>(), format_args!("{shadow}<a:tableStyleId>{}</a:tableStyleId>", super::dom::xml_escape(t.style.as_deref().unwrap_or(ooxml::table_styles::PLAIN))));
    // The cells say only what the style does not give.
    let style = t.style.as_ref().and_then(|s| super::table_style::definition(s, None));
    let ncols = t.cols.len();
    for c in &t.cols {
        let _ = write!(x.0, "<a:gridCol w=\"{}\"/>", c.max(&1));
    }
    x.raw("</a:tblGrid>");
    // Which cells each merged cell covers: (row, column) → (horizontal, vertical).
    let mut covered = std::collections::HashMap::new();
    for (r, (_, cells)) in t.rows.iter().enumerate() {
        for (c, ce) in cells.iter().enumerate() {
            if ce.covered || (ce.cols <= 1 && ce.rows <= 1) {
                continue;
            }
            for dr in 0..ce.rows.min(1000) as usize {
                for dc in 0..ce.cols.min(200) as usize {
                    if dr + dc > 0 {
                        covered.insert((r + dr, c + dc), (dc > 0, dr > 0));
                    }
                }
            }
        }
    }
    for (r, (height, cells)) in t.rows.iter().enumerate() {
        let _ = write!(x.0, "<a:tr h=\"{}\">", height.max(&1));
        for c in 0..ncols {
            let mut ce = cells.get(c).cloned().unwrap_or(Cell { cols: 1, rows: 1, ..Default::default() });
            if let Some(s) = style.as_ref().filter(|_| !ce.covered) {
                let end = (r + ce.rows.max(1) as usize, c + ce.cols.max(1) as usize);
                super::table_style::strip(&mut ce, &super::table_style::look(s, &ctx.theme, &t.parts, (t.rows.len(), ncols), (r, c), end));
            }
            let mut a = String::new();
            if !ce.covered {
                if ce.cols > 1 {
                    let _ = write!(a, " gridSpan=\"{}\"", ce.cols);
                }
                if ce.rows > 1 {
                    let _ = write!(a, " rowSpan=\"{}\"", ce.rows);
                }
            } else {
                let (h, v) = covered.get(&(r, c)).copied().unwrap_or((true, false));
                if h {
                    a += " hMerge=\"1\"";
                }
                if v {
                    a += " vMerge=\"1\"";
                }
            }
            let _ = write!(x.0, "<a:tc{a}>");
            x.raw("<a:txBody>");
            body_inner(x, &Body { margins: None, anchor: None, centered: false, vertical: false, ..ce.body.clone() }, ctx, false, "a:bodyPr");
            x.raw("</a:txBody>");
            let mut pa = String::new();
            if let Some([l, tt, rr, b]) = ce.body.margins {
                let _ = write!(pa, " marL=\"{l}\" marR=\"{rr}\" marT=\"{tt}\" marB=\"{b}\"");
            }
            if ce.body.vertical {
                let _ = write!(pa, " vert=\"{}\"", if ce.body.upwards { "vert270" } else { ce.body.way.unwrap_or("vert") });
            }
            match ce.body.anchor {
                Some(TextAnchor::Medium) => pa += " anchor=\"ctr\"",
                Some(TextAnchor::Bottom) => pa += " anchor=\"b\"",
                _ => {}
            }
            let begin = x.0.len();
            let _ = write!(x.0, "<a:tcPr{pa}>");
            for (i, k) in ["a:lnL", "a:lnR", "a:lnT", "a:lnB"].iter().enumerate() {
                if let Some(l) = &ce.borders[i] {
                    line(x, l, k);
                }
            }
            if let Some(r) = &ce.fill {
                fill(x, r, ctx);
            }
            x.raw(&ce.hatch().map(|h| super::extras::cell_ext(&h)).unwrap_or_default());
            x.raw("</a:tcPr>");
            ppt_kept::put(&ppt_kept::CELL, &ce.own, begin, &mut x.0, &mut |_| None);
            x.raw("</a:tc>");
        }
        x.raw("</a:tr>");
    }
    x.raw("</a:tbl>");
}

fn theme(master_def: &Master, p: &Pres) -> String {
    let defaults = p.new_shapes.map_or("<a:objectDefaults/>".into(), |n| n.to_pptx());
    let said = |k: usize| master_def.theme.as_ref().map(|t| &*t[k]).filter(|n| !n.is_empty());
    let [color_set, letter_set] = [0, 1].map(|k| super::dom::xml_escape(said(k).unwrap_or("Office")));
    let major = super::dom::xml_escape(said(2).or(master_def.title.end.font.as_deref()).unwrap_or("Calibri Light"));
    let minor = super::dom::xml_escape(said(3).or(master_def.body.first().and_then(|c| c.end.font.as_deref()).or(master_def.other.end.font.as_deref())).unwrap_or("Calibri"));
    let own = master_def.colors.unwrap_or(THEME.map(|t| t.2));
    let c: String = THEME.iter().zip(own).map(|((k, ..), v)| format!("<a:{k}><a:srgbClr val=\"{:06X}\"/></a:{k}>", v & 0xFF_FFFF)).collect();
    let solid = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let ln = |w: u32| format!("<a:ln w=\"{w}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/></a:ln>");
    format!(
        "{HEADER}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Office\"><a:themeElements><a:clrScheme name=\"{color_set}\">{c}</a:clrScheme><a:fontScheme name=\"{letter_set}\"><a:majorFont><a:latin typeface=\"{major}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"{minor}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Office\"><a:fillStyleLst>{solid}{solid}{solid}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{solid}{solid}{solid}</a:bgFillStyleLst></a:fmtScheme></a:themeElements>{defaults}<a:extraClrSchemeLst/></a:theme>",
        ln(6350),
        ln(12700),
        ln(19050)
    )
}
