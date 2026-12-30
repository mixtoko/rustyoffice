//! Model to ODP.
use ooxml::drawing_scale::MeasureLook;
use crate::theme_color::{as_elements, said};
use super::dom::xml_escape;
use super::geometry;
use super::model::*;
use super::ppt_kept;
use super::{smil_from_transition, Zip};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

pub mod in_text;

const NS: &str = concat!(
    r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" "#,
    r#"xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" "#,
    r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" "#,
    r#"xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" "#,
    r#"xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" "#,
    r#"xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0" xmlns:anim="urn:oasis:names:tc:opendocument:xmlns:animation:1.0" "#,
    r#"xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0" xmlns:dom="http://www.w3.org/2001/xml-events" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:drawooo="http://openoffice.org/2010/draw" xmlns:ro="urn:rustyoffice:odf" office:version="1.3""#
);
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

/// Where the slide and its notes go in LibreOffice's notes pages.
const NOTES_SLIDE: Rect = Rect { x: 1_107_000, y: 812_520, w: 5_345_280, h: 3_006_000, rot: 0., fh: false, fv: false };
const NOTES_BODY: Rect = Rect { x: 756_000, y: 5_078_520, w: 6_047_640, h: 4_811_040, rot: 0., fh: false, fv: false };

pub(super) fn cm(v: Emu) -> String {
    let s = format!("{:.4}", v as f64 / CM);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}cm", if s.is_empty() || s == "-" { "0" } else { s })
}
fn pt(v: f32) -> String {
    let s = format!("{v:.2}");
    format!("{}pt", s.trim_end_matches('0').trim_end_matches('.'))
}
pub(crate) fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xFFFFFF)
}

/// Automatic styles without repeats: same family and same properties, same name.
#[derive(Default)]
struct Auto {
    v: Vec<(String, String, String)>,
    mapping: HashMap<(String, String), String>,
    prefix: &'static str,
    /// How many there are of each family.
    count: HashMap<String, usize>,
    /// Formats of dates and times in use.
    dates: std::collections::BTreeSet<u8>,
    /// The styles of letters that keep a lot of a PPTX, by where that is and by the rest: many have the same.
    letters: HashMap<(usize, String), (ppt_kept::Own, String)>,
}
impl Auto {
    /// The style of some letters, with what they keep apart from what they say.
    fn letters(&mut self, said: String, own: &ppt_kept::Own) -> String {
        let set = |a: &mut Self, tp: &str| a.set("text", "T", format!("><style:text-properties{tp}/>"));
        let Some(k) = own.as_ref() else { return set(self, &said) };
        let k = (k.as_ptr() as usize, said);
        if let Some(n) = self.letters.get(&k) {
            return n.1.clone();
        }
        let n = set(self, &(k.1.clone() + &ppt_kept::attr(own)));
        self.letters.insert(k, (own.clone(), n.clone()));
        n
    }
    fn set(&mut self, family: &str, letter: &str, body: String) -> String {
        let body = as_elements(if family == "graphic" { super::new_shapes::complete(body) } else { body });
        if let Some(n) = self.mapping.get(&(family.to_string(), body.clone())) {
            return n.clone();
        }
        let count = self.count.entry(family.into()).or_default();
        *count += 1;
        let n = format!("{}{letter}{count}", self.prefix);
        self.mapping.insert((family.into(), body.clone()), n.clone());
        let mut body = body;
        crate::allowance::style(&mut body);
        self.v.push((family.into(), n.clone(), body));
        n
    }
    fn xml(&self) -> String {
        let mut o: String = self.dates.iter().map(|n| super::dates::style(*n)).collect();
        for (f, n, c) in &self.v {
            if f == "list" {
                let _ = write!(o, "<text:list-style style:name=\"{n}\">{c}</text:list-style>");
            } else {
                let _ = write!(o, "<style:style style:name=\"{n}\" style:family=\"{f}\"{c}</style:style>");
            }
        }
        o
    }
}

/// Definitions of a kind for `office:styles`, each one only once.
#[derive(Default)]
struct Defs {
    list: Vec<String>,
    places: HashMap<String, usize>,
}
impl Defs {
    fn place(&mut self, d: String) -> usize {
        if let Some(i) = self.places.get(&d) {
            return *i;
        }
        self.places.insert(d.clone(), self.list.len());
        self.list.push(d);
        self.list.len() - 1
    }
}
/// What is written to `office:styles` from anywhere: gradients, images, arrowheads, dashes.
#[derive(Default)]
struct CommonStyles {
    /// The element of each embedded object.
    objects: Vec<String>,
    gradients: Defs,
    /// Transparencies that run like a gradient.
    veils: Defs,
    /// `draw:hatch` definitions, with `{}` where the name goes.
    tramas: Defs,
    images: Vec<(String, String)>,
    /// With the drawing of LibreOffice, or as long as wide, as in PowerPoint.
    arrowheads: Vec<(ArrowHead, bool)>,
    dashes: Vec<DashStyle>,
    /// The attributes of those that are only of ODF.
    own_dashes: Vec<String>,
    fonts: Vec<String>,
    /// There are letters of Asian or complex scripts, which have a font, a size and a weight of their own.
    scripts: bool,
}
/// Whether there are letters that ODF formats apart from the Western ones.
fn has_scripts(p: &Pres) -> bool {
    let wide = |c: char| matches!(c as u32, 0x590..=0x10FF | 0x1100..=0x11FF | 0x1780..=0x18AF | 0x2E80..=0xD7FF | 0xF900..=0xFDFF | 0xFE30..=0xFEFF | 0xFF00..=0xFFEF | 0x1F000..=0x3FFFF);
    let says = |v: &[Paragraph]| v.iter().flat_map(|p| &p.runs).any(|r| matches!(r, Run::Text(s, _) | Run::Field(_, s, _) if !s.is_ascii() && s.chars().any(wide)));
    every(p).any(|f| f.text.as_ref().is_some_and(|t| says(&t.paragraphs)) || matches!(&f.kind, Kind::Table(t) if t.rows.iter().flat_map(|r| &r.1).any(|c| says(&c.body.paragraphs)))) || p.slides.iter().any(|l| says(&l.notes))
}

struct Ctx<'a> {
    p: &'a Pres,
    auto: Auto,
    com: &'a mut CommonStyles,
    media: &'a [String],
    sizes: &'a HashMap<usize, (Emu, Emu)>,
    /// Master of the slide being written.
    master: usize,
    /// The name of its master page, which goes in those of its styles.
    master_name: String,
    in_master: bool,
    /// A drawing (ODG) is being written: no placeholders, notes, transitions or footers.
    drawing: bool,
    /// Number of the page being written (for its `draw:id`s).
    page_idx: usize,
    /// Shapes of the page that some connector names: the only ones that get a `draw:id`.
    alive: std::collections::HashSet<u32>,
    /// How much the line of those with a connector goes out of them.
    lines: HashMap<u32, f64>,
    /// (shape, paragraph) that effects of the page build by themselves: they get an `xml:id`.
    para_targets: std::collections::HashSet<(u32, u32)>,
    /// Shape whose text is being written.
    para_shape: Option<u32>,
    /// The styles with a name, and that of the shape being written.
    named: std::rc::Rc<Named>,
    worn: Option<std::rc::Rc<super::object_styles::Written>>,
}
#[derive(Default)]
struct Named {
    all: super::object_styles::All,
    /// What the letters of `standard` have.
    usual: Vec<(String, String)>,
}
impl Ctx<'_> {
    /// The object a picture is of, which goes before it.
    fn object(&self, f: &Shape) -> &str {
        f.object.as_ref().and_then(|(i, _)| self.com.objects.get(*i)).map_or("", |x| x)
    }
    /// The automatic style of a shape, under the one it has with a name.
    fn graphic(&mut self, body: String) -> String {
        let body = match &self.worn {
            Some(w) => w.under(body),
            None => body,
        };
        self.auto.set("graphic", "gr", body)
    }
    fn id_odf(&self, k: u32) -> String {
        format!("id{}_{k}", self.page_idx)
    }
}

/// `render`: ODG instead of ODP.
pub fn write(p: &Pres, z: &mut Zip, drawing: bool) -> Result<Vec<u8>, String> {
    let mimetype = if drawing { "application/vnd.oasis.opendocument.graphics" } else { "application/vnd.oasis.opendocument.presentation" };
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(1 << 20)));
    let saved = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(3));
    let bad = |e: zip::result::ZipError| e.to_string();
    w.start_file("mimetype", saved).map_err(bad)?;
    w.write_all(mimetype.as_bytes()).map_err(|e| e.to_string())?;
    // Images, copied without decompressing; the natural size is only needed for cropping.
    let mut media = vec![];
    let mut manifest = String::new();
    let mut sizes = HashMap::new();
    let bullets = super::pictures::bullets(p);
    let clipped: Vec<usize> = every(p).filter_map(|f| match &f.kind {
        Kind::Image { middle, clip } if f.map.is_some() || clip.iter().any(|v| *v != 0.) => Some(*middle),
        _ => None,
    }).collect();
    let of_objects: std::collections::HashSet<usize> = every(p).filter(|f| f.object.is_some()).filter_map(|f| if let Kind::Image { middle, .. } = &f.kind { Some(*middle) } else { None }).collect();
    for (i, m) in p.media.iter().enumerate() {
        // One that only stood for an object goes as it came, or not at all.
        let stands = if of_objects.contains(&i) { z.read(&m.origin).filter(|b| ooxml::stand_in::is(b)) } else { None };
        let stands = stands.map(|b| ooxml::stand_in::split(&b).0.to_vec());
        if stands.as_deref() == Some(ooxml::stand_in::NO_PICTURE) {
            media.push(String::new());
            continue;
        }
        let n = m.name.as_ref().map_or_else(|| format!("Pictures/imagen{}.{}", i + 1, m.ext), |n| super::media::sound_path(i + 1, n));
        if clipped.contains(&i) || bullets.contains(&i) {
            if let Some(t) = z.natural_size(&m.origin) {
                sizes.insert(i, t);
            }
        }
        let written = match stands {
            Some(b) => w.start_file(n.as_str(), op).is_ok() && w.write_all(&b).is_ok(),
            None => z.copy(&m.origin, &n, &mut w),
        };
        if written {
            let _ = write!(manifest, "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{}\"/>", xml_escape(&n), super::write_pptx::image_kind(&m.ext));
        }
        media.push(n);
    }
    for (i, c) in p.charts.iter().enumerate() {
        let folder = super::charts::folder(i);
        w.start_file(format!("{folder}/content.xml"), op).map_err(bad)?;
        w.write_all(c.xml.as_bytes()).map_err(|e| e.to_string())?;
        if !c.styles.is_empty() {
            w.start_file(format!("{folder}/styles.xml"), op).map_err(bad)?;
            w.write_all(c.styles.as_bytes()).map_err(|e| e.to_string())?;
        }
        manifest += &crate::chart::manifest(&folder, !c.styles.is_empty());
    }
    for (i, f) in p.formulas.iter().enumerate() {
        let folder = super::equations::folder(i);
        for (n, x) in [("content.xml", &f.content), ("settings.xml", &f.settings)] {
            w.start_file(format!("{folder}/{n}"), op).map_err(bad)?;
            w.write_all(x.as_bytes()).map_err(|e| e.to_string())?;
        }
        manifest += &super::equations::manifest(i);
    }
    let mut objects = vec![];
    for (i, b) in p.objects.iter().enumerate() {
        let o = crate::objects::to_folder(b, i);
        for (n, b) in &o.parts {
            w.start_file(n.as_str(), op).map_err(bad)?;
            w.write_all(b).map_err(|e| e.to_string())?;
        }
        manifest += &o.manifest;
        objects.push(crate::objects::reference(&o));
    }
    for (i, f) in p.fonts.iter().enumerate() {
        let n = super::embedded::path(i);
        w.start_file(n.as_str(), op).map_err(bad)?;
        w.write_all(&f.data).map_err(|e| e.to_string())?;
        let _ = write!(manifest, "<manifest:file-entry manifest:full-path=\"{n}\" manifest:media-type=\"application/x-font-ttf\"/>");
    }
    let mut com = CommonStyles { scripts: has_scripts(p), objects, ..Default::default() };
    let named = std::rc::Rc::new(named_styles(p, &mut com, &media, &sizes, drawing));
    let content = content(p, &mut com, &media, &sizes, drawing, named.clone());
    let styles = styles(p, &mut com, &media, &sizes, drawing, named);
    w.start_file("content.xml", op).map_err(bad)?;
    for s in content {
        w.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
    }
    w.start_file("styles.xml", op).map_err(bad)?;
    w.write_all(styles.as_bytes()).map_err(|e| e.to_string())?;
    // With its version: `read_odp` has to know the files from before 0.5.
    let mut meta = format!("{HEADER}<office:document-meta {NS}><office:meta><meta:generator>RustyOffice/{}</meta:generator>", env!("CARGO_PKG_VERSION"));
    meta += &p.about.odf();
    meta += "</office:meta></office:document-meta>";
    w.start_file("meta.xml", op).map_err(bad)?;
    w.write_all(meta.as_bytes()).map_err(|e| e.to_string())?;
    if let Some(s) = super::guides::settings(HEADER, &p.guides, p.scale, !p.greatest_gap, p.tab) {
        w.start_file("settings.xml", op).map_err(bad)?;
        w.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
        manifest += "<manifest:file-entry manifest:full-path=\"settings.xml\" manifest:media-type=\"text/xml\"/>";
    }
    let man = format!(
        "{HEADER}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"{mimetype}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>{manifest}</manifest:manifest>"
    );
    w.start_file("META-INF/manifest.xml", op).map_err(bad)?;
    w.write_all(man.as_bytes()).map_err(|e| e.to_string())?;
    let b = w.finish().map_err(bad)?.into_inner();
    #[cfg(test)]
    testdir::package::check("the presentation", &b);
    Ok(b)
}

/// All the shapes, including those inside groups and masters.
/// The picture of a frame. An object may have none.
fn picture(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    format!("<draw:image xlink:href=\"{path}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"><text:p/></draw:image>")
}
pub(super) fn every(p: &Pres) -> impl Iterator<Item = &Shape> {
    fn collect<'a>(v: &'a [Shape], o: &mut Vec<&'a Shape>) {
        for f in v {
            o.push(f);
            if let Kind::Group(h) = &f.kind {
                collect(h, o);
            }
        }
    }
    let mut o = vec![];
    for l in &p.slides {
        collect(&l.shapes, &mut o);
    }
    for pt in &p.masters {
        collect(&pt.shapes, &mut o);
    }
    o.into_iter()
}

/// How the styles with a name are written.
fn named_styles(p: &Pres, com: &mut CommonStyles, media: &[String], sizes: &HashMap<usize, (Emu, Emu)>, drawing: bool) -> Named {
    if p.object_styles.is_empty() {
        return Named::default();
    }
    let mut ctx = Ctx { p, auto: Auto::default(), com, media, sizes, master: 0, master_name: String::new(), in_master: false, drawing, page_idx: 0, alive: Default::default(), lines: Default::default(), para_targets: Default::default(), para_shape: None, named: Default::default(), worn: None };
    let usual = super::object_styles::letters_in(&standard_letters(p, &mut ctx));
    let all = super::object_styles::written(&p.object_styles, |s| {
        let f = &s.sample;
        let mut g = super::look::odf_style(&f.look, false);
        g += &f.fill.as_ref().map_or(" draw:fill=\"none\"".into(), |r| fill_of(r, f, &mut ctx));
        match &f.line {
            Some(l) => {
                g += &line_attrs(l, &mut ctx);
                super::tips::to_odf(&mut g, f, &mut ctx.com.arrowheads);
        super::tips::dashes_to_odf(&mut g, f, &mut ctx.com.own_dashes);
            }
            None => g += " draw:stroke=\"none\"",
        }
        (g, s.letters().map(|c| font_attrs(&Char { link: None, lang: None, ..c.clone() }, &mut ctx)).unwrap_or_default())
    });
    Named { all, usual }
}
/// What the letters of a shape have if nobody says it.
fn standard_letters(p: &Pres, ctx: &mut Ctx) -> String {
    let other = p.masters.first().map(|x| x.other.clone()).unwrap_or_default();
    level_props(&Level { bullet: None, margin_left: None, indent: None, ..other }, ctx, true)
}
/// In three pieces: the one in the middle, the pages, may be very long to put it together again.
fn content(p: &Pres, com: &mut CommonStyles, media: &[String], sizes: &HashMap<usize, (Emu, Emu)>, drawing: bool, named: std::rc::Rc<Named>) -> [String; 3] {
    let mut ctx = Ctx { p, auto: Auto::default(), com, media, sizes, master: 0, master_name: "Patron1".into(), in_master: false, drawing, page_idx: 0, alive: Default::default(), lines: Default::default(), para_targets: Default::default(), para_shape: None, named, worn: None };
    let mut body = String::new();
    // What the notes and the handouts say, the same in every slide.
    let (mut footers, notes_quotes, notes_date) = p.notes_master.as_ref().filter(|_| !drawing).map(super::notes_master::declared).unwrap_or_default();
    ctx.auto.dates.extend(notes_date);
    if let Some((_, decl, _, date)) = p.notes_master.as_ref().filter(|_| !drawing).map(super::notes_master::handouts) {
        footers.push_str(&decl);
        ctx.auto.dates.extend(date);
    }
    let used = super::page_sizes::used(p);
    for (i, l) in p.slides.iter().enumerate() {
        ctx.master = l.master.min(p.masters.len().saturating_sub(1));
        ctx.master_name = used.name_of(l, p).into();
        let id = format!("pagina{}", i + 1);
        // Page style: background, hidden, transition and what it shows from the master.
        ctx.page_idx = i + 1;
        (ctx.alive, ctx.lines) = alive(&l.shapes);
        // Animated shapes are named by their effects.
        ctx.alive.extend(super::animations::targets(&l.animations, &l.shapes));
        ctx.para_targets = if drawing { Default::default() } else { super::animations::paragraph_targets(&l.animations) };
        let mut dp = String::from("<style:drawing-page-properties");
        if drawing {
            // The only `presentation:` thing a drawing needs: not showing the master's objects.
            if !l.show_master_shapes {
                dp += " presentation:background-objects-visible=\"false\"";
            }
        } else {
            let _ = write!(dp, " presentation:background-visible=\"true\" presentation:background-objects-visible=\"{}\"", l.show_master_shapes);
            if l.hidden {
                dp += " presentation:visibility=\"hidden\"";
            }
            // An empty place for the number shows none.
            let seen = |f: &Shape, c: Class| !stands_alone(f, p.masters.get(ctx.master), &ctx.alive) && (c != Class::Number || f.text.is_none() || !words(f).is_empty());
            let has = |c: Class| l.shapes.iter().any(|f| f.placeholder.is_some_and(|m| m.class == c) && seen(f, c));
            let _ = write!(dp, " presentation:display-footer=\"{}\" presentation:display-page-number=\"{}\" presentation:display-date-time=\"{}\"", has(Class::Footer), has(Class::Number), has(Class::Date));
        }
        if let Some(f) = &l.background {
            dp += &fill_in(f, p.width, p.height, &mut ctx);
            dp += " draw:background-size=\"full\"";
        }
        let mut anim = String::new();
        let mut sound = String::new();
        let address = |m: usize| ctx.media.get(m).map(|m| super::media::href(m)).unwrap_or_default();
        if let Some(t) = l.transition.as_ref().filter(|_| !drawing) {
            if t.no_click {
                dp += " ro:click=\"false\"";
            }
            dp += &super::media::clicks_odp(&t.clicks);
            if let Some(a) = t.auto_ms {
                let _ = write!(dp, " presentation:transition-type=\"automatic\" presentation:duration=\"PT{}S\"", a as f64 / 1000.);
            }
            if t.sound_ends {
                dp += " ro:sound-ends=\"true\"";
            }
            if let Some((m, _)) = &t.sound {
                if t.sound_loops {
                    dp += " ro:sound-loops=\"true\"";
                }
                sound = format!("<presentation:sound xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"new\" xlink:actuate=\"onRequest\"/>", address(*m));
            }
            // LibreOffice sees it as a fade.
            if t.name == "morph" {
                let _ = write!(dp, " ro:morph=\"{}\"", xml_escape(t.attrs.iter().find(|a| a.0 == "option").map_or("byObject", |a| &a.1)));
            }
            // A cut is no transition at all, unless it is through black.
            if !t.name.is_empty() && (t.name != "cut" || !t.attrs.is_empty()) {
                let (mut kind, mut sub, mut reverse) = smil_from_transition(t);
                let mut color = String::new();
                if let Some([k, s, r, c]) = &t.smil {
                    (kind, sub, reverse) = (k, s, !r.is_empty());
                    if !c.is_empty() {
                        color = format!(" smil:fadeColor=\"{}\"", xml_escape(c));
                    }
                }
                let (kind, sub) = (xml_escape(kind), xml_escape(sub));
                let speed = match t.dur_ms {
                    Some(d) if d >= 1000 => "slow",
                    Some(d) if d < 700 => "fast",
                    _ => "medium",
                };
                let sub = if sub.is_empty() { String::new() } else { format!(" smil:subtype=\"{sub}\"") };
                let _ = write!(dp, " presentation:transition-speed=\"{speed}\" smil:type=\"{kind}\"{sub}{}{color}", if reverse { " smil:direction=\"reverse\"" } else { "" });
                let dur = t.dur_ms.unwrap_or(750) as f64 / 1000.;
                let _ = write!(anim, "<anim:par smil:begin=\"{id}.begin\"><anim:transitionFilter smil:dur=\"{dur}s\" smil:type=\"{kind}\"{sub}{}{color}/></anim:par>", if reverse { " smil:direction=\"reverse\"" } else { "" });
            }
        }
        if !drawing {
            anim += &super::animations::to_odp(&l.animations, &|t| ctx.alive.contains(&t).then(|| ctx.id_odf(t)), &address);
        }
        if !anim.is_empty() {
            anim = format!("<anim:par presentation:node-type=\"timing-root\">{anim}</anim:par>");
        }
        if sound.is_empty() {
            dp += "/>";
        } else {
            let _ = write!(dp, ">{sound}</style:drawing-page-properties>");
        }
        let style = ctx.auto.set("drawing-page", "dp", format!(">{dp}"));
        let mut footer = String::new();
        if let Some(t) = l.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == Class::Footer) && !stands_alone(f, p.masters.get(ctx.master), &ctx.alive)).and_then(|f| f.text.as_ref()).filter(|_| !drawing) {
            let s: Vec<String> = t.paragraphs.iter().map(|p| p.text()).collect();
            let s = s.join(" ");
            if !s.trim().is_empty() {
                let n = format!("pie{}", i + 1);
                let _ = write!(footers, "<presentation:footer-decl presentation:name=\"{n}\"{}>{}</presentation:footer-decl>", super::fields::attr(t), xml_escape(&s));
                footer = format!(" presentation:use-footer-name=\"{n}\"");
            }
        }
        // A fixed date (text with no date field) is declared like the footer.
        if let Some(t) = l.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == Class::Date) && !stands_alone(f, p.masters.get(ctx.master), &ctx.alive)).and_then(|f| f.text.as_ref()).filter(|_| !drawing) {
            let field = t.paragraphs.iter().flat_map(|p| &p.runs).find_map(|t| match t {
                Run::Field(Field::Date(n) | Field::Hour(n), ..) => Some(*n),
                Run::Field(..) => Some(super::dates::DATE),
                _ => None,
            });
            let s: Vec<String> = t.paragraphs.iter().map(|p| p.text()).collect();
            let s = s.join(" ");
            if let Some(n) = field {
                ctx.auto.dates.insert(n);
                let _ = write!(footers, "<presentation:date-time-decl presentation:name=\"fecha{0}\" presentation:source=\"current-date\" style:data-style-name=\"{1}\"/>", i + 1, super::dates::style_name(n));
                footer += &format!(" presentation:use-date-time-name=\"fecha{}\"", i + 1);
            } else if !s.trim().is_empty() {
                let n = format!("fecha{}", i + 1);
                let _ = write!(footers, "<presentation:date-time-decl presentation:name=\"{n}\" presentation:source=\"fixed\">{}</presentation:date-time-decl>", xml_escape(&s));
                footer += &format!(" presentation:use-date-time-name=\"{n}\"");
            }
        }
        let name = l.name.clone().unwrap_or_else(|| format!("page{}", i + 1));
        let _ = write!(body, "<draw:page draw:name=\"{}\" draw:style-name=\"{style}\" draw:master-page-name=\"{}\" xml:id=\"{id}\" draw:id=\"{id}\"{footer}{}{}{}{}>", xml_escape(&name), ctx.master_name, auto_layout(l).filter(|_| !drawing).map_or(String::new(), |k| format!(" presentation:presentation-page-layout-name=\"{}\"", AUTO_LAYOUTS[k].0)), l.section.as_ref().map_or(String::new(), |s| format!(" ro:section=\"{}\"", xml_escape(s))), if l.titled { format!(" ro:title=\"{}\"", xml_escape(&name)) } else { String::new() }, ppt_kept::attr(&l.own));
        let master_def = p.masters.get(ctx.master);
        for f in &l.shapes {
            let foot = f.placeholder.is_some_and(|m| matches!(m.class, Class::Footer | Class::Number | Class::Date));
            // A drawing has no way of saying that its master shows them.
            let own = stands_alone(f, master_def, &ctx.alive) || drawing && foot && !words(f).is_empty();
            if !own && f.placeholder.is_some_and(|m| matches!(m.class, Class::Footer | Class::Number | Class::Date | Class::SlideImage | Class::Header)) {
                continue;
            }
            if (drawing || own) && f.placeholder.is_some() {
                // A drawing has no placeholders: what they hold becomes an ordinary shape.
                if f.empty {
                    continue;
                }
                let mut g = f.clone();
                if let Some(master_def) = master_def {
                    expand(&mut g, master_def);
                    if let Some(m) = foot_of(f, Some(master_def)) {
                        g.fill = g.fill.or_else(|| m.fill.clone());
                        g.line = g.line.or_else(|| m.line.clone());
                    }
                }
                g.placeholder = None;
                if let (Some(m), true) = (f.placeholder, foot || !drawing) {
                    g.extras.push((PLACE.into(), odf_class(m.class).into()));
                }
                shape(&mut body, &g, &mut ctx);
                continue;
            }
            shape(&mut body, f, &mut ctx);
        }
        body += &super::comments::to_odf(&l.comments);
        body += &anim;
        if drawing {
            body += "</draw:page>";
            continue;
        }
        // Speaker notes.
        let nm = p.notes_master.as_ref();
        let usual = Rect { h: (NOTES_SLIDE.w as f64 * p.height as f64 / p.width.max(1) as f64) as Emu, ..NOTES_SLIDE };
        let (np, nb) = super::notes_master::boxes(p, usual, NOTES_BODY);
        let notes_dp = ctx.auto.set("drawing-page", "dp", super::notes_master::shown(nm));
        let _ = write!(body, "<presentation:notes draw:style-name=\"{notes_dp}\"{notes_quotes}><draw:page-thumbnail draw:layer=\"layout\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\" draw:page-number=\"{}\" presentation:class=\"page\"/>", cm(np.w), cm(np.h), cm(np.x), cm(np.y), i + 1);
        let mut n = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
        n.placeholder = Some(Bookmark { class: Class::Notes, idx: None });
        n.bbox = nb;
        n.text = Some(Box::new(Body { paragraphs: l.notes.clone(), ..Default::default() }));
        n.empty = l.notes.is_empty();
        shape(&mut body, &n, &mut ctx);
        body += "</presentation:notes></draw:page>";
    }
    let fonts: String = super::embedded::declarations(&ctx.com.fonts, &p.fonts, true);
    let mut lines = if p.font_lines { String::new() } else { " ro:lines=\"even\"".to_string() };
    for (k, own) in ["", "-show", "-view"].iter().zip(&p.own) {
        lines += &ppt_kept::attr(own).replacen(" ro:ppt=", &format!(" ro:ppt{k}="), 1);
    }
    lines += &super::guides::colors_attr(&p.guides);
    lines += &p.first.map_or(String::new(), |n| format!(" ro:first-number=\"{n}\""));
    let (open, close) = if drawing {
        (format!("<office:drawing{lines}>"), "</office:drawing>".to_string())
    } else {
        let name = |k: usize| p.slides.get(k).map(|l| l.name.clone().unwrap_or_else(|| format!("page{}", k + 1)));
        let show = super::show::to_odp(&p.show, &name);
        let sections = super::sections::write(&p.slides, &p.empty_sections, &|k| name(k).unwrap_or_default());
        (format!("<office:presentation{lines}>{footers}"), format!("{sections}{show}</office:presentation>"))
    };
    let before = format!(
        "{HEADER}<office:document-content {NS}><office:font-face-decls>{fonts}</office:font-face-decls><office:automatic-styles>{}</office:automatic-styles><office:body>{open}",
        ctx.auto.xml()
    );
    [before, body, close + "</office:body></office:document-content>"]
}

/// Ids of the shapes of a page that some connector names and that are on the page.
fn alive(v: &[Shape]) -> (std::collections::HashSet<u32>, HashMap<u32, f64>) {
    fn collect(v: &[Shape], exist: &mut HashMap<u32, f64>, quoted: &mut Vec<u32>) {
        for f in v {
            exist.extend(f.id.map(|i| (i, super::connectors::out_of(f))));
            if let Some(e) = &f.link {
                quoted.extend(e.begin.iter().chain(e.end.iter()).map(|x| x.0));
            }
            if let Kind::Group(h) = &f.kind {
                collect(h, exist, quoted);
            }
        }
    }
    let (mut exist, mut quoted) = (HashMap::new(), vec![]);
    collect(v, &mut exist, &mut quoted);
    let lines: HashMap<u32, f64> = quoted.into_iter().filter_map(|i| Some((i, *exist.get(&i)?))).collect();
    (lines.keys().copied().collect(), lines)
}

/// OOXML connection point (0 top, 1 left, 2 bottom, 3 right) to the ODF one (0 top,
/// 1 right, 2 bottom, 3 left): the same swap both ways. The others are not translated.
pub(crate) fn odf_point(idx: u32) -> Option<u32> {
    if let Some(k) = super::glue::own(idx) {
        return Some(k as u32 + 4);
    }
    [0, 3, 2, 1].get(idx as usize).copied()
}

pub(super) fn quotes(f: &str) -> String {
    if f.contains(' ') {
        format!("'{f}'")
    } else {
        f.into()
    }
}

fn styles(p: &Pres, com: &mut CommonStyles, media: &[String], sizes: &HashMap<usize, (Emu, Emu)>, drawing: bool, named: std::rc::Rc<Named>) -> String {
    let mut ctx = Ctx { p, auto: Auto { prefix: "M", ..Default::default() }, com, media, sizes, master: 0, master_name: "Patron1".into(), in_master: true, drawing, page_idx: 0, alive: Default::default(), lines: Default::default(), para_targets: Default::default(), para_shape: None, named, worn: None };
    let mut master_pages = String::new();
    let mut common = String::new();
    let used = super::page_sizes::used(p);
    for u in &used.list {
        let Some(master_def) = p.masters.get(u.master) else { continue };
        ctx.master = u.master;
        ctx.master_name.clone_from(&u.name);
        let n = &u.name;
        // LibreOffice finds the styles of a master by the name it shows. Not that of the background:
        // it is empty and would hide the one of the page.
        let shown = xml_escape(&u.shown);
        let mut dp = String::from("<style:drawing-page-properties draw:background-size=\"full\"");
        dp += &fill_in(master_def.background.as_ref().unwrap_or(&Fill::Solid(Color::from_rgb(0xFFFFFF))), p.width, p.height, &mut ctx);
        dp += "/>";
        let style = ctx.auto.set("drawing-page", "dp", format!(">{dp}"));
        let _ = write!(master_pages, "<style:master-page style:name=\"{n}\" style:display-name=\"{shown}\" style:page-layout-name=\"PM{}\" draw:style-name=\"{style}\"{}{}>", u.layout + 1, u.repeats.as_ref().map_or(String::new(), |r| format!(" ro:repeats=\"{r}\"")), ppt_kept::attr(&master_def.own));
        if let Some(c) = &master_def.colors {
            let v: String = THEME.iter().zip(c).map(|(n, c)| format!("<loext:color loext:name=\"{}\" loext:color=\"{}\"/>", n.1, hex(*c))).collect();
            // ODF has no place for how each of them is called, nor a drawing for the letters of its headings and its text.
            let names = master_def.theme.iter().flatten().zip([" ro:colors", " ro:letters", " ro:headings", " ro:text"]).enumerate().filter(|(k, (n, _))| !n.is_empty() && if *k > 1 { drawing } else { *n != "Office" }).map(|x| x.1);
            let names: String = names.map(|(n, k)| format!("{k}=\"{}\"", xml_escape(n))).collect();
            let _ = write!(master_pages, "<loext:theme loext:name=\"{0}\"{names}><loext:theme-colors loext:name=\"{0}\">{v}</loext:theme-colors></loext:theme>", xml_escape(&master_def.name));
        }
        let mut has_title = false;
        let mut has_body = false;
        for f in &master_def.shapes {
            if drawing && f.placeholder.is_some() {
                continue;
            }
            match f.placeholder.map(|m| m.class) {
                Some(Class::Title | Class::CenteredTitle) => has_title = true,
                Some(Class::Body | Class::Object) => has_body = true,
                _ => {}
            }
            shape(&mut master_pages, f, &mut ctx);
        }
        // LibreOffice places new placeholders where the master says.
        for (c, any) in [(Class::Title, has_title), (Class::Body, has_body)] {
            if !any && !drawing {
                let mut f = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
                f.placeholder = Some(Bookmark { class: c, idx: None });
                f.empty = true;
                let (w, h) = used.sizes[u.layout];
                f.bbox = if c == Class::Title { Rect { x: w / 20, y: h / 25, w: w * 9 / 10, h: h / 6, ..Default::default() } } else { Rect { x: w / 20, y: h / 4, w: w * 9 / 10, h: h * 2 / 3, ..Default::default() } };
                shape(&mut master_pages, &f, &mut ctx);
            }
        }
        if drawing {
            master_pages += "</style:master-page>";
            continue;
        }
        let (np, nb) = super::notes_master::boxes(p, NOTES_SLIDE, NOTES_BODY);
        let extra = p.notes_master.as_ref().map(|m| super::notes_master::to_odf(m, &format!("presentation:style-name=\"{n}-notes\""), cm)).unwrap_or_default();
        let _ = write!(master_pages, "<presentation:notes style:page-layout-name=\"PM0\"><draw:page-thumbnail presentation:style-name=\"{n}-title\" draw:layer=\"backgroundobjects\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\" presentation:class=\"page\"/><draw:frame presentation:style-name=\"{n}-notes\" draw:layer=\"backgroundobjects\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\" presentation:class=\"notes\" presentation:placeholder=\"true\"><draw:text-box/></draw:frame>{extra}</presentation:notes></style:master-page>", cm(np.w), cm(np.h), cm(np.x), cm(np.y), cm(nb.w), cm(nb.h), cm(nb.x), cm(nb.y));
        // Presentation styles of the master.
        let anchor = |c: Class| master_def.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == c)).and_then(|f| f.text.as_ref()).and_then(|t| t.anchor);
        let allowed = |a: Option<TextAnchor>| match a {
            Some(TextAnchor::Medium) => "middle",
            Some(TextAnchor::Bottom) => "bottom",
            _ => "top",
        };
        // Said here too: LibreOffice takes nothing from the frame of the master.
        let padding = |c: Class| {
            let of = |c: Class| master_def.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == c)).and_then(|f| f.text.as_ref()).and_then(|t| t.margins);
            paddings(of(c).or_else(|| of(Class::Body)).unwrap_or(USUAL_PADDING))
        };
        let fits = |c: Class| if shrinks(master_def, c) { FITS } else { "" };
        let _ = write!(common, "<style:style style:name=\"{n}-title\" style:display-name=\"{shown}-title\" style:family=\"presentation\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" draw:textarea-vertical-align=\"{}\" draw:auto-grow-height=\"false\"{}{}/>{}</style:style>", allowed(anchor(Class::Title)), fits(Class::Title), padding(Class::Title), level_props(&master_def.title, &mut ctx, true));
        let _ = write!(common, "<style:style style:name=\"{n}-subtitle\" style:display-name=\"{shown}-subtitle\" style:family=\"presentation\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" draw:textarea-vertical-align=\"{}\" draw:auto-grow-height=\"false\"{}{}/>{}</style:style>", allowed(anchor(Class::Subtitle).or(anchor(Class::Body))), fits(Class::Subtitle), padding(Class::Subtitle), level_props(&master_def.subtitle, &mut ctx, true));
        let mut list = String::new();
        for (k, nv) in master_def.body.iter().enumerate().take(9) {
            list += &list_level(k, nv, nv.bullet.as_ref(), &mut ctx);
        }
        for (k, nv) in master_def.body.iter().enumerate().take(9) {
            let parent = if k == 0 { String::new() } else { format!(" style:parent-style-name=\"{n}-outline{k}\"") };
            let graphic = if k == 0 { format!("<style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" draw:auto-grow-height=\"false\"{} draw:textarea-vertical-align=\"{}\"{}><text:list-style style:name=\"{n}-outline1\">{list}</text:list-style></style:graphic-properties>", if shrinks(master_def, Class::Body) { FITS } else { " draw:fit-to-size=\"false\"" }, allowed(anchor(Class::Body)), padding(Class::Body)) } else { String::new() };
            let without_margin = Level { margin_left: None, indent: None, bullet: None, ..nv.clone() };
            let _ = write!(common, "<style:style style:name=\"{n}-outline{0}\" style:display-name=\"{shown}-outline{0}\" style:family=\"presentation\"{parent}>{graphic}{1}</style:style>", k + 1, level_props(&without_margin, &mut ctx, true));
        }
        let _ = write!(common, "<style:style style:name=\"{n}-notes\" style:display-name=\"{shown}-notes\" style:family=\"presentation\"><style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\"/><style:paragraph-properties fo:margin-left=\"0cm\" fo:text-indent=\"0cm\"/><style:text-properties fo:font-size=\"{}pt\"{}/></style:style>", p.notes_master.as_ref().map_or(12., |m| m.letters as f32 / 100.), p.notes_master.as_ref().and_then(|m| m.font.as_ref()).map(|f| format!(" fo:font-family=\"{}\"", xml_escape(&quotes(f)))).unwrap_or_default());
        let _ = write!(common, "<style:style style:name=\"{n}-background\" style:family=\"presentation\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"/></style:style><style:style style:name=\"{n}-backgroundobjects\" style:family=\"presentation\"><style:graphic-properties fo:padding-top=\"0.127cm\" fo:padding-bottom=\"0.127cm\" fo:padding-left=\"0.254cm\" fo:padding-right=\"0.254cm\"/></style:style>");
    }
    let standard = standard_letters(p, &mut ctx);
    let own = super::object_styles::to_odf(&p.object_styles, &ctx.named.all, &ctx.named.usual);
    let handouts = match p.notes_master.as_ref().map(|m| (super::notes_master::handouts(m), m.handout.is_some())).filter(|(x, own)| !drawing && (*own || !x.2.is_empty() || x.0.number)) {
        Some(((m, _, quotes, _), _)) => {
            let style = ctx.auto.set("drawing-page", "dp", super::notes_master::shown(Some(m)));
            let bare = ctx.auto.set("graphic", "gr", " style:parent-style-name=\"standard\">".into());
            format!("<style:handout-master style:page-layout-name=\"PM0\" draw:style-name=\"{style}\"{quotes}>{}</style:handout-master>", super::notes_master::to_odf(m, &format!("draw:style-name=\"{bare}\""), cm))
        }
        None => String::new(),
    };
    let objects = definitions(ctx.com);
    let (common, standard, own) = (as_elements(common), as_elements(standard), as_elements(own));
    let fonts: String = super::embedded::declarations(&ctx.com.fonts, &p.fonts, false);
    let lang = p.lang.map(|l| l.odf()).unwrap_or_default();
    let layouts = used.layouts(cm, p.margins);
    // The notes page is only needed in a presentation.
    let (nw, nh) = p.notes_master.as_ref().map_or((7_560_000, 10_692_000), |m| m.size);
    let mut named = [false; AUTO_LAYOUTS.len()];
    p.slides.iter().filter(|_| !drawing).filter_map(auto_layout).for_each(|k| named[k] = true);
    let auto_layouts: String = (0..named.len()).filter(|k| named[*k]).map(|k| auto_layout_def(k, p.width, p.height)).collect();
    let painted = as_elements(format!("<style:graphic-properties{} fo:padding-top=\"0.127cm\" fo:padding-bottom=\"0.127cm\" fo:padding-left=\"0.254cm\" fo:padding-right=\"0.254cm\"/>", super::new_shapes::to_odf(p.new_shapes)));
    let pm0 = if drawing { String::new() } else { format!("<style:page-layout style:name=\"PM0\"><style:page-layout-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" fo:margin-left=\"0cm\" fo:margin-right=\"0cm\" fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"portrait\"/></style:page-layout>", cm(nw), cm(nh)) };
    format!(
        "{HEADER}<office:document-styles {NS}><office:font-face-decls>{fonts}</office:font-face-decls><office:styles>{objects}\
{auto_layouts}<style:default-style style:family=\"graphic\"><style:graphic-properties svg:stroke-color=\"#3465a4\" draw:fill-color=\"#729fcf\" fo:wrap-option=\"wrap\"/><style:paragraph-properties style:writing-mode=\"lr-tb\"/><style:text-properties fo:font-size=\"18pt\" style:letter-kerning=\"true\"{lang}/></style:default-style>\
<style:style style:name=\"standard\" style:family=\"graphic\">{painted}{standard}</style:style>{own}\
{common}</office:styles><office:automatic-styles>{pm0}{layouts}{}</office:automatic-styles><office:master-styles>{}{handouts}{master_pages}</office:master-styles></office:document-styles>",
        ctx.auto.xml(),
        super::extras::layer_set_xml(&p.layers)
    )
}

/// The layouts of LibreOffice that a slide of ours may have. It knows which one is by the number after the `T`.
const AUTO_LAYOUTS: [(&str, &[&str]); 5] = [("AL1T0", &["title", "subtitle"]), ("AL2T1", &["title", "outline"]), ("AL3T3", &["title", "outline", "outline"]), ("AL4T19", &["title"]), ("AL5T32", &["subtitle"])];

/// Which of them, by its placeholders. Without it, LibreOffice says that the slide is blank.
fn auto_layout(l: &Slide) -> Option<usize> {
    let count = |c: &[Class]| l.shapes.iter().filter(|f| f.placeholder.is_some_and(|m| c.contains(&m.class))).count();
    match (count(&[Class::Title, Class::CenteredTitle]), count(&[Class::Subtitle]), count(&[Class::Body, Class::Object, Class::Image, Class::Chart, Class::Table])) {
        (1, 1, 0) => Some(0),
        (1, 0, 1) => Some(1),
        (1, 0, 2) => Some(2),
        (1, 0, 0) => Some(3),
        (0, 1, 0) => Some(4),
        _ => None,
    }
}
fn auto_layout_def(k: usize, w: Emu, h: Emu) -> String {
    let (name, places) = AUTO_LAYOUTS[k];
    let below = places.iter().filter(|p| **p != "title").count().max(1) as Emu;
    let mut at = 0;
    let v: String = places
        .iter()
        .map(|p| {
            let (x, y, w, h) = if *p == "title" { (w / 20, h / 25, w * 9 / 10, h / 6) } else { (w / 20 + at * (w * 9 / 10 / below), h / 4, w * 9 / 10 / below, h * 2 / 3) };
            at += (*p != "title") as Emu;
            format!("<presentation:placeholder presentation:object=\"{p}\" svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\"/>", cm(x), cm(y), cm(w), cm(h))
        })
        .collect();
    format!("<style:presentation-page-layout style:name=\"{name}\">{v}</style:presentation-page-layout>")
}

/// Gradients, hatches, images, arrowheads and dashes, for `office:styles`.
fn definitions(com: &CommonStyles) -> String {
    let mut objects = String::new();
    for (i, g) in com.gradients.list.iter().enumerate() {
        let _ = write!(objects, "<draw:gradient draw:name=\"Degradado{}\" {g}</draw:gradient>", i + 1);
    }
    for (i, g) in com.veils.list.iter().enumerate() {
        let _ = write!(objects, "<draw:opacity draw:name=\"Transparencia{}\" {g}</draw:opacity>", i + 1);
    }
    for (i, t) in com.tramas.list.iter().enumerate() {
        objects += &t.replace("{}", &format!("Trama{}", i + 1));
    }
    for (n, h) in &com.images {
        let _ = write!(objects, "<draw:fill-image draw:name=\"{n}\" xlink:href=\"{h}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>");
    }
    for (head, long) in &com.arrowheads {
        objects += marker_def(*head, *long);
    }
    for g in &com.dashes {
        objects += &dash_def(*g);
    }
    for (i, d) in com.own_dashes.iter().enumerate() {
        let _ = write!(objects, "<draw:stroke-dash draw:name=\"Rayas{}\"{d}/>", i + 1);
    }
    objects
}

fn marker_def(p: ArrowHead, long: bool) -> &'static str {
    match p {
        ArrowHead::Triangle if !long => "<draw:marker draw:name=\"Arrow_20_equal\" draw:display-name=\"Arrow equal\" svg:viewBox=\"0 0 20 20\" svg:d=\"M10 0l-10 20h20z\"/>",
        ArrowHead::Arrow if !long => "<draw:marker draw:name=\"Line_20_Arrow_20_equal\" draw:display-name=\"Line Arrow equal\" svg:viewBox=\"0 0 20 20\" svg:d=\"M10 0l10 18-2 2-8-14-8 14-2-2z\"/>",
        ArrowHead::Stealth if !long => "<draw:marker draw:name=\"Arrow_20_concave_20_equal\" draw:display-name=\"Arrow concave equal\" svg:viewBox=\"0 0 20 20\" svg:d=\"M10 0l-10 20 10-8 10 8z\"/>",
        ArrowHead::Triangle => "<draw:marker draw:name=\"Arrow\" svg:viewBox=\"0 0 20 30\" svg:d=\"M10 0l-10 30h20z\"/>",
        ArrowHead::Oval => "<draw:marker draw:name=\"Circle\" svg:viewBox=\"0 0 1131 1131\" svg:d=\"M462 1118l-102-29-102-51-93-72-72-93-51-102-29-102-13-105 13-102 29-106 51-102 72-89 93-72 102-50 102-34 106-9 101 9 106 34 98 50 93 72 72 89 51 102 29 106 13 102-13 105-29 102-51 102-72 93-93 72-98 51-106 29-101 13z\"/>",
        ArrowHead::Diamond => "<draw:marker draw:name=\"Square_20_45\" draw:display-name=\"Square 45\" svg:viewBox=\"0 0 1131 1131\" svg:d=\"M0 564l564 567 567-567-567-564z\"/>",
        ArrowHead::Arrow => "<draw:marker draw:name=\"Line_20_Arrow\" draw:display-name=\"Line Arrow\" svg:viewBox=\"0 0 1122 2243\" svg:d=\"M0 2108v17 17l12 42 30 34 38 21 43 4 29-8 30-21 25-26 13-34 343-1532 339 1520 13 42 29 34 39 21 42 4 42-12 34-30 21-42v-39-12l-4 4-440-1998-9-42-25-39-38-25-43-8-42 8-38 25-26 39-8 42z\"/>",
        ArrowHead::Stealth => "<draw:marker draw:name=\"Arrow_20_concave\" draw:display-name=\"Arrow concave\" svg:viewBox=\"0 0 1131 1580\" svg:d=\"M1013 1491l118 89-567-1580-564 1580 114-85 136-68 148-46 161-17 161 13 153 46z\"/>",
    }
}
pub(super) fn head_name(p: ArrowHead, long: bool) -> &'static str {
    match p {
        ArrowHead::Triangle if !long => "Arrow_20_equal",
        ArrowHead::Arrow if !long => "Line_20_Arrow_20_equal",
        ArrowHead::Stealth if !long => "Arrow_20_concave_20_equal",
        ArrowHead::Triangle => "Arrow",
        ArrowHead::Oval => "Circle",
        ArrowHead::Diamond => "Square_20_45",
        ArrowHead::Arrow => "Line_20_Arrow",
        ArrowHead::Stealth => "Arrow_20_concave",
    }
}
pub(crate) fn dash_def(g: DashStyle) -> String {
    if let DashStyle::Own(a, b) = g {
        return format!("<draw:stroke-dash draw:name=\"{}\" draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"{a}%\" draw:distance=\"{b}%\"/>", dash_name(g));
    }
    let d = DASHES.iter().find(|d| d.0 == g).unwrap_or(&DASHES[2]);
    let dots = if d.2 > 0 { format!(" draw:dots2=\"{}\" draw:dots2-length=\"100%\"", d.2) } else { String::new() };
    format!("<draw:stroke-dash draw:name=\"{}\" draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"{}%\"{dots} draw:distance=\"{}%\"/>", dash_name(g), d.3 * 100., d.4 * 100.)
}
pub(crate) fn dash_name(g: DashStyle) -> std::borrow::Cow<'static, str> {
    let name = match g {
        DashStyle::Own(a, b) => return format!("Propia_{a}_{b}").into(),
        DashStyle::Point => "Punto",
        DashStyle::DashDot => "RayaPunto",
        DashStyle::LongDash => "RayaLarga",
        DashStyle::Dot => "PuntoSeparado",
        DashStyle::LongDashDot => "RayaLargaPunto",
        DashStyle::LongDashDotDot => "RayaLargaDosPuntos",
        DashStyle::ShortDash => "RayaCorta",
        DashStyle::ShortDashDot => "RayaCortaPunto",
        DashStyle::ShortDashDotDot => "RayaCortaDosPuntos",
        _ => "Raya",
    };
    name.into()
}

/// The fill of a shape: in ODF a gradient neither turns nor is mirrored with it.
fn fill_of(f: &Fill, shape: &Shape, ctx: &mut Ctx) -> String {
    match f {
        Fill::Gradient(g) => {
            let (w, h) = shape.bbox.around();
            let (w, h) = (w as Emu, h as Emu);
            let own = super::extras::get(&shape.extras, super::extras::RUNS).and_then(|v| v.split_once('|')).filter(|v| g.radial && g.stays && v.1 == g.runs());
            match own {
                Some((runs, _)) => gradient_attrs(&g.on_page(&shape.bbox).circle_to_odf(w, h), Some(runs), ctx),
                None => fill_in(&Fill::Gradient(g.on_page(&shape.bbox)), w, h, ctx),
            }
        }
        Fill::Image { middle, tile, alpha } => image_attrs(*middle, *alpha, &super::pictures::to_odf(tile.as_ref(), super::extras::get(&shape.extras, super::extras::TILE), &shape.bbox), ctx),
        f => fill_attrs(f, ctx),
    }
}
/// The fill of a box of `w` by `h`.
fn fill_in(f: &Fill, w: Emu, h: Emu, ctx: &mut Ctx) -> String {
    match f {
        Fill::Gradient(g) if g.radial => fill_attrs(&Fill::Gradient(g.circle_to_odf(w, h)), ctx),
        f => fill_attrs(f, ctx),
    }
}

/// Whether the text of a line in that box goes the way the line does.
fn along(b: &Rect, level: bool) -> bool {
    let ((x1, y1), (x2, y2)) = b.ends();
    let turn = (y2 - y1).atan2(x2 - x1).to_degrees() - if level { 0. } else { b.rot };
    ((turn + 180.).rem_euclid(360.) - 180.).abs() < 0.5
}
fn gradient_attrs(g: &Gradient, runs: Option<&str>, ctx: &mut Ctx) -> String {
    let Some((d, veil)) = parts_of(g, runs, true) else { return " draw:fill=\"none\"".into() };
    let i = ctx.com.gradients.place(d);
    let see = match veil {
        Some(Ok(d)) => format!(" draw:opacity=\"100%\" draw:opacity-name=\"Transparencia{}\"", ctx.com.veils.place(d) + 1),
        Some(Err(a)) => format!(" draw:opacity=\"{a}%\""),
        None => String::new(),
    };
    format!(" draw:fill=\"gradient\" draw:fill-gradient-name=\"Degradado{}\"{see}", i + 1)
}
/// What goes in the `draw:gradient` of a gradient after its name, and what is seen through it: that of its
/// `draw:opacity`, or the same everywhere, in per cent.
pub(crate) fn gradient_parts(g: &Gradient, runs: Option<&str>) -> Option<GradientParts> {
    parts_of(g, runs, false)
}
type GradientParts = (String, Option<Result<String, f32>>);
/// `themed`: each stop says which colour of the theme it is. In ODF they are only what is seen.
fn parts_of(g: &Gradient, runs: Option<&str>, themed: bool) -> Option<GradientParts> {
    let mut stops = g.stops.clone();
    if stops.is_empty() {
        return None;
    }
    // In ODF the radial gradient starts from the outside.
    if g.radial {
        stops = stops.iter().rev().map(|(p, c)| (1. - p, *c)).collect();
    }
    let (begin, end) = (stops[0].1, stops[stops.len() - 1].1);
    // As LibreOffice said it, if it did: style, angle, centre and border.
    let own = runs.map(|r| r.split(' ').collect::<Vec<_>>()).filter(|r| r.len() == 5 && matches!(r[0], "square" | "rectangular" | "ellipsoid"));
    let own = own.and_then(|r| Some((r[0], [r[1], r[2], r[3], r[4]].map(|v| v.parse::<f32>().ok().filter(|v| v.is_finite()))))).and_then(|(s, [a, x, y, b])| Some((s, a?, x?, y?, b?)));
    let mut border = 0.;
    if let Some((.., b)) = own.filter(|o| o.4 > 0. && o.4 < 100. && stops.len() > 2 && stops[0].1 == stops[1].1 && (stops[1].0 - o.4 / 100.).abs() < 0.001) {
        border = b;
        stops.remove(0);
        stops.iter_mut().for_each(|s| s.0 = ((s.0 - b / 100.) / (1. - b / 100.)).clamp(0., 1.));
    }
    let at = |v: f32| (v.clamp(0., 1.) * 1000.).round() / 10.;
    let style = if let Some((s, _, x, y, _)) = own { format!("{s}\" draw:cx=\"{x}%\" draw:cy=\"{y}%") } else if g.radial { format!("{}\" draw:cx=\"{}%\" draw:cy=\"{}%", if g.square { "rectangular" } else { "radial" }, at(g.center.0), at(g.center.1)) } else { "linear".into() };
    let angle = if let Some(o) = own { o.1 as f64 } else if g.radial { 0. } else { ((90. - g.angle as f64) % 360. + 360.) % 360. };
    let mut d = format!("draw:style=\"{style}\" draw:start-color=\"{}\" draw:end-color=\"{}\" draw:start-intensity=\"100%\" draw:end-intensity=\"100%\" draw:angle=\"{}deg\" draw:border=\"{border}%\">", hex(begin.rgb), hex(end.rgb), (angle * 10.).round() / 10.);
    for (p, c) in &stops {
        let _ = write!(d, "<loext:gradient-stop svg:offset=\"{}\" loext:color-type=\"rgb\" loext:color-value=\"{}\"{}/>", p.clamp(0., 1.), hex(c.rgb), if themed { crate::theme_color::beside(c.rgb) } else { String::new() });
    }
    let whole = d;
    let veil = if stops.iter().any(|x| (x.1.alpha - begin.alpha).abs() > 0.000_05) {
        let mut d = format!("draw:style=\"{style}\" draw:start=\"{}%\" draw:end=\"{}%\" draw:angle=\"{}deg\" draw:border=\"{border}%\">", crate::percent(begin.alpha as f64), crate::percent(end.alpha as f64), (angle * 10.).round() / 10.);
        for (p, c) in &stops {
            let _ = write!(d, "<loext:opacity-stop svg:offset=\"{}\" svg:stop-opacity=\"{}\"/>", p.clamp(0., 1.), (c.alpha * 10_000.).round() / 10_000.);
        }
        Some(Ok(d))
    } else {
        (begin.alpha < 1.).then(|| Err(crate::percent(begin.alpha as f64) as f32))
    };
    Some((whole, veil))
}
fn fill_attrs(f: &Fill, ctx: &mut Ctx) -> String {
    match f {
        Fill::Nothing => " draw:fill=\"none\"".into(),
        Fill::Solid(c) => {
            let mut s = format!(" draw:fill=\"solid\" draw:fill-color=\"{}\"{}", hex(c.rgb), said("fill", c.rgb));
            if c.alpha < 1. {
                let _ = write!(s, " draw:opacity=\"{}%\"", crate::percent(c.alpha as f64));
            }
            s
        }
        Fill::Gradient(g) => gradient_attrs(g, None, ctx),
        Fill::Trama(h) => {
            let d = super::hatch::odf_def("{}", h);
            let i = ctx.com.tramas.place(d);
            let mut s = format!(" draw:fill=\"hatch\" draw:fill-hatch-name=\"Trama{}\"", i + 1);
            match h.background {
                Some(c) => {
                    let _ = write!(s, " draw:fill-hatch-solid=\"true\" draw:fill-color=\"{}\"{}", hex(c.rgb), said("fill", c.rgb));
                    if c.alpha < 1. {
                        let _ = write!(s, " draw:opacity=\"{}%\"", crate::percent(c.alpha as f64));
                    }
                }
                None => s += " draw:fill-hatch-solid=\"false\"",
            }
            s
        }
        Fill::Image { middle, tile, alpha } => image_attrs(*middle, *alpha, &super::pictures::to_odf(tile.as_ref(), None, &Rect::default()), ctx),
    }
}
/// A picture as a fill; `tile` says how it is repeated.
fn image_attrs(middle: usize, alpha: f32, tile: &str, ctx: &mut Ctx) -> String {
    let Some(h) = ctx.media.get(middle) else { return " draw:fill=\"none\"".into() };
    let n = format!("Imagen{}", middle + 1);
    if !ctx.com.images.iter().any(|x| x.0 == n) {
        ctx.com.images.push((n.clone(), h.clone()));
    }
    let see = if alpha < 0.999 { format!(" draw:opacity=\"{}%\"", crate::percent(alpha.max(0.) as f64)) } else { String::new() };
    format!(" draw:fill=\"bitmap\" draw:fill-image-name=\"{n}\"{see}{tile}")
}

fn line_attrs(l: &Line, ctx: &mut Ctx) -> String {
    let Some(c) = &l.color else { return " draw:stroke=\"none\"".into() };
    let mut s = String::new();
    if l.dash == DashStyle::Solid {
        s += " draw:stroke=\"solid\"";
    } else {
        if !ctx.com.dashes.contains(&l.dash) {
            ctx.com.dashes.push(l.dash);
        }
        let _ = write!(s, " draw:stroke=\"dash\" draw:stroke-dash=\"{}\"", dash_name(l.dash));
    }
    let _ = write!(s, " svg:stroke-color=\"{}\"{} svg:stroke-width=\"{}\"", hex(c.rgb), said("stroke", c.rgb), cm(l.width));
    if c.alpha < 1. {
        let _ = write!(s, " svg:stroke-opacity=\"{}%\"", crate::percent(c.alpha as f64));
    }
    if let Some(c) = l.cap {
        let _ = write!(s, " svg:stroke-linecap=\"{}\"", CAPS[c as usize % 3].1);
    }
    if let Some(j) = l.join {
        let _ = write!(s, " draw:stroke-linejoin=\"{}\"", JOINS[j as usize % 3]);
    }
    for (k, p, size) in [("start", l.begin, l.heads[0]), ("end", l.end, l.heads[1])] {
        let width = cm(l.width.max(MIN_HEADED) * TIMES[(size[0] + 1).clamp(0, 2) as usize]);
        if let Some(p) = p {
            if !ctx.com.arrowheads.contains(&(p, false)) {
                ctx.com.arrowheads.push((p, false));
            }
            let _ = write!(s, " draw:marker-{k}=\"{}\" draw:marker-{k}-width=\"{width}\" draw:marker-{k}-center=\"{}\"", head_name(p, false), matches!(p, ArrowHead::Oval | ArrowHead::Diamond));
        }
    }
    s
}

/// Whether the letters go turned. LibreOffice only turns those of a shape, and when it is said among what is drawn.
fn turned(t: &Body) -> bool {
    t.vertical && !t.in_columns()
}
const BLANK: &str = " draw:textarea-horizontal-align=\"center\" draw:textarea-vertical-align=\"middle\"";
const CENTERED: &str = "<style:paragraph-properties fo:text-align=\"center\"/>";
/// `columns`: it is written as columns that go from right to left (`tb-rl`).
fn body_attrs(t: &Body, text_box: bool, columns: bool) -> String {
    let mut s = String::new();
    if columns {
        // They begin on the right.
        s += match t.anchor {
            None | Some(TextAnchor::Top) => " draw:textarea-horizontal-align=\"right\"",
            Some(TextAnchor::Medium) => " draw:textarea-horizontal-align=\"center\"",
            Some(TextAnchor::Bottom) => " draw:textarea-horizontal-align=\"left\"",
        };
        s += if t.centered { " draw:textarea-vertical-align=\"middle\"" } else { " draw:textarea-vertical-align=\"top\"" };
    } else if let Some(a) = t.anchor {
        s += match a {
            TextAnchor::Top => " draw:textarea-vertical-align=\"top\"",
            TextAnchor::Medium => " draw:textarea-vertical-align=\"middle\"",
            TextAnchor::Bottom => " draw:textarea-vertical-align=\"bottom\"",
        };
    }
    match t.fitting {
        Some(Wrap::Shrink(font, line)) => {
            s += " draw:auto-grow-height=\"false\" draw:fit-to-size=\"false\" style:shrink-to-fit=\"true\"";
            // How much it was shrunk: LibreOffice works it out again.
            if font < 0.999 || line > 0.001 {
                let _ = write!(s, " ro:font-scale=\"{}\" ro:line-reduction=\"{}\"", (font * 1000.).round() / 10., (line * 1000.).round() / 10.);
            }
        }
        // LibreOffice makes a shape with turned letters as low as if they were not, and breaks the words.
        Some(Wrap::Shape) if turned(t) => s += " draw:auto-grow-height=\"false\" ro:grows=\"true\"",
        Some(Wrap::Shape) => s += " draw:auto-grow-height=\"true\"",
        Some(Wrap::Nothing) => s += " draw:auto-grow-height=\"false\"",
        None if !text_box => s += " draw:auto-grow-height=\"false\"",
        None => {}
    }
    if let Some(w) = t.way.or(columns.then_some("vert")).filter(|_| t.vertical) {
        let _ = write!(s, " ro:vertical=\"{w}\"");
    }
    match t.wrap {
        Some(false) => s += if text_box { " draw:auto-grow-width=\"true\" fo:wrap-option=\"no-wrap\"" } else { " fo:wrap-option=\"no-wrap\"" },
        Some(true) => s += if text_box { " draw:auto-grow-width=\"false\" fo:wrap-option=\"wrap\"" } else { " fo:wrap-option=\"wrap\"" },
        None => {}
    }
    s
}

/// Those of PowerPoint when nobody says.
const USUAL_PADDING: [Emu; 4] = [91_440, 45_720, 91_440, 45_720];
/// Apart from `body_attrs`: writing them takes long, and that is also asked when reading.
fn margins(t: &Body) -> String {
    t.margins.map_or(String::new(), paddings)
}
fn paddings([l, t, r, b]: [Emu; 4]) -> String {
    format!(" fo:padding-left=\"{}\" fo:padding-top=\"{}\" fo:padding-right=\"{}\" fo:padding-bottom=\"{}\"", cm(l), cm(t), cm(r), cm(b))
}

/// Paragraph and font properties of one level of a master (or of a style).
fn level_props(n: &Level, ctx: &mut Ctx, full: bool) -> String {
    let mut o = String::new();
    let pp = para_attrs(n, full);
    if !pp.is_empty() {
        let _ = write!(o, "<style:paragraph-properties{pp}/>");
    }
    let tp = font_attrs(&n.end, ctx);
    if !tp.is_empty() {
        let _ = write!(o, "<style:text-properties{tp}/>");
    }
    o
}

fn para_attrs(p: &Paragraph, with_margin: bool) -> String {
    let mut s = String::new();
    if let Some(a) = p.align {
        s += match a {
            // A right-to-left paragraph starts on the right.
            Align::Left if p.rtl == Some(true) => " fo:text-align=\"end\"",
            Align::Right if p.rtl == Some(true) => " fo:text-align=\"start\"",
            Align::Left => " fo:text-align=\"start\"",
            Align::Center => " fo:text-align=\"center\"",
            Align::Right => " fo:text-align=\"end\"",
            Align::Just => " fo:text-align=\"justify\"",
        };
    }
    if let Some(r) = p.rtl {
        s += if r { " style:writing-mode=\"rl-tb\"" } else { " style:writing-mode=\"lr-tb\"" };
    }
    if with_margin {
        if let Some(m) = p.margin_left {
            let _ = write!(s, " fo:margin-left=\"{}\"", cm(m));
        }
        if let Some(m) = p.indent {
            let _ = write!(s, " fo:text-indent=\"{}\"", cm(m));
        }
    }
    if let Some(m) = p.margin_right {
        let _ = write!(s, " fo:margin-right=\"{}\"", cm(m));
    }
    if let Some(e) = &p.line_spacing {
        let (k, v) = match e {
            Space::Pct(p) => ("fo:line-height", format!("{}%", (p * 100.).round())),
            Space::Pt(p) => ("fo:line-height", pt(*p)),
            Space::Least(p) => ("style:line-height-at-least", pt(*p)),
            Space::Added(p) => ("style:line-spacing", pt(*p)),
        };
        let _ = write!(s, " {k}=\"{v}\"");
    }
    // Percentage spacing before and after does not exist in ODF: it is taken relative to 18 points.
    let dist = |e: &Space| match e {
        Space::Pct(p) => pt(p * 18.),
        Space::Pt(p) | Space::Least(p) | Space::Added(p) => pt(*p),
    };
    if let Some(e) = &p.before {
        let _ = write!(s, " fo:margin-top=\"{}\"", dist(e));
    }
    if let Some(e) = &p.after {
        let _ = write!(s, " fo:margin-bottom=\"{}\"", dist(e));
    }
    if p.align == Some(Align::Just) && p.own.as_ref().is_some_and(|o| o.contains(" algn=\"dist\"")) {
        s += " fo:text-align-last=\"justify\"";
    }
    if let Some(t) = p.tab {
        let _ = write!(s, " loext:tab-stop-distance=\"{}\"", cm(t));
    }
    s + &ppt_kept::attr(&p.own)
}

/// Those of ODF are measured from the left margin of the paragraph, not from the edge.
fn tab_stops(tabs: &[(Emu, TabKind)], fills: Option<&str>, left: Emu) -> String {
    let mut fills = fills.unwrap_or("").chars();
    let mut s = String::from("<style:tab-stops>");
    for (at, kind) in tabs {
        let (fill, at_sign) = (fills.next().unwrap_or(' '), fills.next().filter(|c| *c != ' ').unwrap_or(','));
        let kind = match kind {
            TabKind::Left => "".into(),
            TabKind::Center => " style:type=\"center\"".into(),
            TabKind::Right => " style:type=\"right\"".into(),
            TabKind::Decimal => format!(" style:type=\"char\" style:char=\"{}\"", xml_escape(&at_sign.to_string())),
        };
        let filled = match fill {
            ' ' => String::new(),
            c => format!(" style:leader-style=\"{}\" style:leader-text=\"{}\"", if c == '.' { "dotted" } else { "solid" }, xml_escape(&c.to_string())),
        };
        let _ = write!(s, "<style:tab-stop style:position=\"{}\"{kind}{filled}/>", cm(at.saturating_sub(left)));
    }
    s + "</style:tab-stops>"
}

fn font_attrs(l: &Char, ctx: &mut Ctx) -> String {
    let mut s = String::new();
    if let Some(f) = &l.font {
        if !ctx.com.fonts.contains(f) {
            ctx.com.fonts.push(f.clone());
        }
        let _ = write!(s, " style:font-name=\"{0}\" fo:font-family=\"{1}\"", xml_escape(f), xml_escape(&quotes(f)));
    }
    // Each script has its own: said only if there are letters of them.
    let scripts = if ctx.com.scripts { &["", "-asian", "-complex"][..] } else { &[""] };
    for (k, own) in [("-asian", &l.asian), ("-complex", &l.complex)] {
        if let Some(f) = own.as_ref().or(l.font.as_ref()).filter(|_| ctx.com.scripts) {
            if !ctx.com.fonts.contains(f) {
                ctx.com.fonts.push(f.clone());
            }
            let _ = write!(s, " style:font-name{k}=\"{}\" style:font-family{k}=\"{}\"", xml_escape(f), xml_escape(&quotes(f)));
        }
    }
    for k in scripts {
        let ns = if k.is_empty() { "fo" } else { "style" };
        if let Some(t) = l.size {
            let _ = write!(s, " {ns}:font-size{k}=\"{}\"", pt(t));
        }
        if let Some(b) = l.bold {
            let _ = write!(s, " {ns}:font-weight{k}=\"{}\"", if b { "bold" } else { "normal" });
        }
        if let Some(b) = l.italic {
            let _ = write!(s, " {ns}:font-style{k}=\"{}\"", if b { "italic" } else { "normal" });
        }
    }
    if let Some(b) = l.underline {
        match b.kind.and_then(|k| UNDERLINES.iter().find(|u| u.0 == k)) {
            None => s += " style:text-underline-style=\"none\"",
            Some(u) => {
                let _ = write!(s, " style:text-underline-style=\"{}\" style:text-underline-type=\"{}\" style:text-underline-width=\"{}\" style:text-underline-color=\"{}\"", u.1, u.2, u.3, b.color.map_or("font-color".into(), hex));
                if u.0 == "words" {
                    s += " style:text-underline-mode=\"skip-white-space\"";
                }
            }
        }
    }
    if let Some(b) = l.strike {
        s += [" style:text-line-through-style=\"none\"", " style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\"", " style:text-line-through-style=\"solid\" style:text-line-through-type=\"double\""][b as usize % 3];
    }
    if let Some(k) = l.caps {
        s += [" fo:text-transform=\"none\" fo:font-variant=\"normal\"", " fo:text-transform=\"uppercase\"", " fo:font-variant=\"small-caps\""][k as usize % 3];
    }
    if let Some(p) = l.spacing {
        let _ = write!(s, " fo:letter-spacing=\"{}\"", if p == 0. { "normal".into() } else { pt(p) });
    }
    if let Some(c) = l.fill {
        let _ = write!(s, " fo:background-color=\"{}\"", hex(c));
    }
    if let Some(c) = &l.color {
        if c.auto {
            s += " style:use-window-font-color=\"true\"";
        } else {
            let _ = write!(s, " fo:color=\"{}\"{}", hex(c.rgb), said("char", c.rgb));
        }
        if c.alpha < 0.999 {
            let _ = write!(s, " loext:opacity=\"{}%\"", crate::percent((c.alpha as f64).max(0.01)));
        }
    }
    if let Some(o) = l.outline {
        let _ = write!(s, " style:text-outline=\"{o}\"");
    }
    if let Some(o) = l.shadow {
        s += if o { " fo:text-shadow=\"1pt 1pt\"" } else { " fo:text-shadow=\"none\"" };
    }
    if let Some(b) = l.base {
        // As big as they are drawn, that is what is seen when the file is opened again.
        let _ = write!(s, " style:text-position=\"{}% {}%\"", b.clamp(-100, 100), if b == 0 { 100 } else { 66 });
    }
    if let Some(l) = l.lang {
        s += &l.odf();
    }
    super::letters::to_odf(&mut s, l);
    s + &ppt_kept::attr(&l.own)
}

/// The size of a bullet or a number, next to that of the letters of its paragraph.
fn bullet_size(size: Option<BulletSize>, n: &Paragraph) -> String {
    let letters = n.end.size.or_else(|| n.runs.iter().find_map(|r| if let Run::Text(_, l) = r { l.size } else { None }));
    format!(" fo:font-size=\"{}%\"{}", (size.map_or(1., |s| s.part(letters.unwrap_or(18.))) * 100.).round(), size.map_or(String::new(), BulletSize::odf_own))
}
/// The bullet has no colour of its own: it is said to be that of the text because LibreOffice makes it
/// black without one.
const COLOR_OF_TEXT: &str = " ro:color=\"text\"";
/// One level of a list style.
fn list_level(k: usize, n: &Paragraph, v: Option<&Bullet>, ctx: &mut Ctx) -> String {
    let margin = n.margin_left.unwrap_or((k as f64 * 0.9 * CM) as Emu + (0.6 * CM) as Emu);
    let sang = n.indent.unwrap_or(-(0.6 * CM) as Emu);
    let width = (-sang).max(0);
    let before = (margin + sang).max(0);
    let props = format!("<style:list-level-properties text:space-before=\"{}\" text:min-label-width=\"{}\"/>", cm(before), cm(width));
    let level = k + 1;
    match v {
        Some(Bullet::Num { kind, start, color, size }) => {
            let (f, pre, suf) = numbering(kind);
            let mut tp = font_attrs(&Char { color: color.or(n.end.color), ..Default::default() }, ctx);
            if tp.is_empty() {
                tp = " style:use-window-font-color=\"true\"".into();
            } else if color.is_none() {
                tp += COLOR_OF_TEXT;
            }
            format!("<text:list-level-style-number text:level=\"{level}\" style:num-format=\"{f}\" style:num-prefix=\"{pre}\" style:num-suffix=\"{suf}\" text:start-value=\"{start}\">{props}<style:text-properties{tp}{}/></text:list-level-style-number>", bullet_size(*size, n))
        }
        Some(Bullet::Image { middle, height, size }) if ctx.media.get(*middle).is_some() => {
            let h = xml_escape(&ctx.media[*middle]);
            let size = super::pictures::bullet_odf(*height, *size, n.end.size, ctx.sizes.get(middle).copied());
            let props = props.replacen("/>", &format!("{size}/>"), 1);
            format!("<text:list-level-style-image text:level=\"{level}\" xlink:href=\"{h}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\">{props}</text:list-level-style-image>")
        }
        Some(Bullet::CharProps { c, font, color, size }) => {
            let mut tp = String::new();
            if let Some(f) = font {
                let _ = write!(tp, " fo:font-family=\"{}\"", xml_escape(&quotes(f)));
                // Without it LibreOffice looks for a letter in them, and there is none.
                if c.chars().all(|c| ('\u{f020}'..='\u{f0ff}').contains(&c)) {
                    tp += " style:font-charset=\"x-symbol\"";
                }
            }
            match color.or(n.end.color) {
                Some(x) => {
                    let _ = write!(tp, " fo:color=\"{}\"{}{}", hex(x.rgb), said("char", x.rgb), if color.is_none() { COLOR_OF_TEXT } else { "" });
                }
                None => tp += " style:use-window-font-color=\"true\"",
            }
            tp += &bullet_size(*size, n);
            format!("<text:list-level-style-bullet text:level=\"{level}\" text:bullet-char=\"{}\">{props}<style:text-properties{tp}/></text:list-level-style-bullet>", xml_escape(c))
        }
        _ => format!("<text:list-level-style-bullet text:level=\"{level}\" text:bullet-char=\"\">{props}</text:list-level-style-bullet>"),
    }
}

/// ODF format, prefix and suffix for a `buAutoNum`.
pub(crate) fn numbering(t: &str) -> (&'static str, &'static str, &'static str) {
    let f = if t.starts_with("alphaLc") {
        "a"
    } else if t.starts_with("alphaUc") {
        "A"
    } else if t.starts_with("romanLc") {
        "i"
    } else if t.starts_with("romanUc") {
        "I"
    } else if t.starts_with("circleNum") {
        return ("\u{2460}, \u{2461}, \u{2462}, ...", "", "");
    } else {
        "1"
    };
    let (pre, suf) = if t.ends_with("ParenBoth") {
        ("(", ")")
    } else if t.ends_with("ParenR") {
        ("", ")")
    } else if t.ends_with("Plain") {
        ("", "")
    } else if t.ends_with("Minus") {
        ("", "-")
    } else {
        ("", ".")
    };
    (f, pre, suf)
}

/// How a picture is flipped.
fn mirror(b: &Rect) -> String {
    let v = match (b.fh, b.fv) {
        (true, true) => "horizontal vertical",
        (true, false) => "horizontal",
        _ => "vertical",
    };
    format!(" style:mirror=\"{v}\"")
}
/// The same of a picture that leans `k` to the right for each unit down.
fn leaning(c: &Rect, k: f64) -> String {
    let a = -c.rot.to_radians();
    let (sn, co) = a.sin_cos();
    let (hx, hy) = (-(c.w as f64 + k * c.h as f64) / 2., -c.h as f64 / 2.);
    let (tx, ty) = (c.x as f64 + c.w as f64 / 2. + hx * co + hy * sn, c.y as f64 + c.h as f64 / 2. - hx * sn + hy * co);
    let turn = if c.rot == 0. { String::new() } else { format!("rotate ({a}) ") };
    format!(" svg:width=\"{}\" svg:height=\"{}\" draw:transform=\"skewX ({}) {turn}translate ({} {})\"", cm(c.w.max(0)), cm(c.h.max(0)), -k.atan(), cm(tx.round() as Emu), cm(ty.round() as Emu))
}
/// Box with rotation: `svg:x`... or `draw:transform`.
fn position(c: &Rect) -> String {
    let mut s = format!(" svg:width=\"{}\" svg:height=\"{}\"", cm(c.w.max(0)), cm(c.h.max(0)));
    if c.rot.abs() < 0.01 || (c.rot - 360.).abs() < 0.01 {
        let _ = write!(s, " svg:x=\"{}\" svg:y=\"{}\"", cm(c.x), cm(c.y));
    } else {
        let a = -c.rot.to_radians();
        let (sn, co) = a.sin_cos();
        let (cx, cy) = (c.x as f64 + c.w as f64 / 2., c.y as f64 + c.h as f64 / 2.);
        let (hx, hy) = (-c.w as f64 / 2., -c.h as f64 / 2.);
        let (tx, ty) = (cx + hx * co + hy * sn, cy - hx * sn + hy * co);
        let _ = write!(s, " draw:transform=\"rotate ({a}) translate ({} {})\"", cm(tx.round() as Emu), cm(ty.round() as Emu));
    }
    s
}

fn odf_class(c: Class) -> &'static str {
    match c {
        Class::Title | Class::CenteredTitle => "title",
        Class::Subtitle => "subtitle",
        Class::Body | Class::Object => "outline",
        Class::Notes => "notes",
        Class::Date => "date-time",
        Class::Footer => "footer",
        Class::Number => "page-number",
        Class::Header => "header",
        Class::SlideImage => "page",
        Class::Image => "graphic",
        Class::Chart => "chart",
        Class::Table => "table",
    }
}

/// Its text gets smaller until it fits.
const FITS: &str = " draw:fit-to-size=\"false\" style:shrink-to-fit=\"true\"";
/// Whether a master makes smaller what does not fit in its title, its subtitle or its outline. Its styles say it:
/// of the frames of a master LibreOffice only keeps their style.
fn shrinks(m: &Master, c: Class) -> bool {
    let kind = |c: Class| match c {
        Class::CenteredTitle => Class::Title,
        Class::Object => Class::Body,
        c => c,
    };
    m.shapes.iter().any(|f| f.placeholder.is_some_and(|p| kind(p.class) == kind(c)) && f.text.as_ref().is_some_and(|t| matches!(t.fitting, Some(Wrap::Shrink(..)))))
}
fn pres_style(c: Class, ctx: &Ctx) -> String {
    let n = &ctx.master_name;
    match c {
        Class::Title | Class::CenteredTitle => format!("{n}-title"),
        Class::Subtitle => format!("{n}-subtitle"),
        Class::Notes => format!("{n}-notes"),
        Class::Date | Class::Footer | Class::Number | Class::Header => format!("{n}-backgroundobjects"),
        _ => format!("{n}-outline1"),
    }
}

fn shape(o: &mut String, f: &Shape, ctx: &mut Ctx) {
    ctx.para_shape = f.id;
    let layer = match super::extras::get(&f.extras, "layer") {
        _ if ctx.in_master => " draw:layer=\"backgroundobjects\"".to_string(),
        Some(l) => format!(" draw:layer=\"{}\"", xml_escape(l)),
        None => " draw:layer=\"layout\"".to_string(),
    };
    let mut name = if f.name.is_empty() { String::new() } else { format!(" draw:name=\"{}\"", xml_escape(&f.name)) };
    if let Some(k) = f.id.filter(|k| ctx.alive.contains(k)) {
        let _ = write!(name, " draw:id=\"{}\"", ctx.id_odf(k));
    }
    let title = super::extras::get(&f.extras, "title").map(|t| format!("<svg:title>{}</svg:title>", xml_escape(t))).unwrap_or_default();
    let description = title + &f.description.as_ref().map(|d| format!("<svg:desc>{}</svg:desc>", xml_escape(d))).unwrap_or_default();
    name += &super::look::odf_own(&f.look);
    if let Some(own) = super::extras::get(&f.extras, super::extras::OWN) {
        name += &ppt_kept::attr(&Some(own.into()));
    }
    if let Some(c) = super::extras::get(&f.extras, PLACE) {
        let _ = write!(name, " ro:place=\"{c}\"");
    }
    match super::extras::get(&f.extras, super::extras::DISPLAY) {
        Some("printer") if f.hidden => name += " drawooo:display=\"printer\"",
        _ if f.hidden => name += " drawooo:display=\"none\"",
        Some("screen") => name += " drawooo:display=\"screen\"",
        _ => {}
    }
    let click = f.click.as_ref().filter(|_| f.clip.is_none());
    // A drawing has no show: there a click only follows links.
    let (listener, address) = if ctx.drawing { (String::new(), click.and_then(|c| super::links::odf_href(c, ctx.p))) } else { (super::links::odf_listener(click, ctx.p, ctx.media), None) };
    if let Some(a) = &address {
        let tip = click.map_or(String::new(), |c| super::links::odf_tip(c, "office:title") + &super::links::odf_text_ways(c, ctx.media));
        let _ = write!(o, "<draw:a xlink:type=\"simple\" xlink:href=\"{}\"{tip}>", xml_escape(a));
    }
    let listener = listener + &super::glue::write(f) + &map_of(f, ctx);
    ctx.worn = super::extras::get(&f.extras, super::extras::STYLE).filter(|_| f.placeholder.is_none() && !matches!(f.kind, Kind::Table(_) | Kind::Chart(_) | Kind::Group(_))).and_then(|n| ctx.named.all.get(n).cloned());
    // LibreOffice forgets the action of a shape when its text goes before.
    shape_element(o, f, ctx, (&layer, &name, &listener, &description));
    // What is written next, as the notes, does not have it.
    ctx.worn = None;
    if address.is_some() {
        o.push_str("</draw:a>");
    }
}
/// The words of a shape, with a mark in the place of each field.
fn words(f: &Shape) -> String {
    let runs = f.text.iter().flat_map(|t| &t.paragraphs).flat_map(|p| &p.runs);
    runs.map(|r| match r {
        Run::Field(..) => std::borrow::Cow::Borrowed("\u{1}"),
        Run::Text(s, _) => s.into(),
        Run::Equation(e, _) => super::equations::said(e).into(),
        Run::Break(_) => " ".into(),
    }).collect::<String>().trim().to_string()
}
/// Whether the number or the date of a slide say something else than those of its master, as "Page 3".
/// ODF only says if the slide shows them: these go as ordinary shapes.
fn own_words(f: &Shape, master: Option<&Master>) -> bool {
    let Some(class) = f.placeholder.map(|m| m.class).filter(|c| matches!(c, Class::Number | Class::Date)) else { return false };
    let own = words(f);
    // A date without fields is declared with its text.
    let known = own.chars().all(|c| c == '\u{1}') || class == Class::Date && !own.contains('\u{1}');
    !known && master.and_then(|m| m.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == class))).is_none_or(|m| words(m) != own)
}
/// Which of them an ordinary shape is, for this program to know it again.
const PLACE: &str = "place";
/// The date, the footer or the number of the master that one of a slide is.
fn foot_of<'a>(f: &Shape, master: Option<&'a Master>) -> Option<&'a Shape> {
    let class = f.placeholder.map(|m| m.class).filter(|c| matches!(c, Class::Footer | Class::Number | Class::Date))?;
    master?.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == class))
}
/// Whether the text of one of a slide says to look as that of the master, `m`, does not.
fn own_letters(f: &Shape, m: &Shape) -> bool {
    let (Some(a), Some(b)) = (&f.text, &m.text) else { return false };
    macro_rules! other {
        ($a:expr, $b:expr, $($k:ident),*) => { false $(|| $a.$k.is_some() && $a.$k != $b.$k)* };
    }
    let empty = Paragraph::default();
    let model = b.paragraphs.first().unwrap_or(&empty);
    let letter = |r: &Run| {
        let (Run::Text(_, c) | Run::Field(_, _, c) | Run::Break(c) | Run::Equation(_, c)) = r;
        c.clone()
    };
    let mut of_master = model.runs.first().map(letter).unwrap_or_default();
    of_master.overlay(&model.end);
    let runs = a.paragraphs.iter().flat_map(|p| &p.runs).any(|r| other!(letter(r), of_master, font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, outline, shadow));
    runs || a.paragraphs.iter().any(|p| p.level != model.level || other!(p, model, bullet, align, margin_left, indent, margin_right, line_spacing, before, after, rtl)) || other!(a, b, anchor, margins, columns) || (a.turn, a.vertical) != (b.turn, b.vertical)
}
/// Whether the outline of one of a slide is not that of the master.
fn own_outline(f: &Shape, m: &Shape) -> bool {
    match (&f.kind, &m.kind) {
        (Kind::Geom { prst: a, aj: x }, Kind::Geom { prst: b, aj: y }) => a != b || x != y,
        (Kind::Custom(_), Kind::Geom { .. }) => true,
        _ => false,
    }
}
/// Whether one of them has something that the one of the master cannot say for it: other words, another
/// place, another outline, other letters, a fill or a line, or an effect; or there is none in the master, that would show nothing. It goes as
/// an ordinary shape.
fn stands_alone(f: &Shape, master: Option<&Master>, alive: &std::collections::HashSet<u32>) -> bool {
    if own_words(f, master) {
        return true;
    }
    if words(f).is_empty() {
        return false;
    }
    let Some(m) = foot_of(f, master) else {
        return f.placeholder.is_some_and(|m| matches!(m.class, Class::Footer | Class::Number | Class::Date)) && f.bbox.w > 0 && f.bbox.h > 0;
    };
    // What a slide declares for them is a single line.
    if f.text.as_ref().is_some_and(|t| t.paragraphs.len() > 1) {
        return true;
    }
    let near = |a: Emu, b: Emu| (a - b).abs() < 12_700;
    let (a, b) = (&f.bbox, &m.bbox);
    let place = near(a.x, b.x) && near(a.y, b.y) && near(a.w, b.w) && near(a.h, b.h) && a.rot == b.rot;
    !place || own_outline(f, m) || own_letters(f, m) || f.fill.is_some() && f.fill != m.fill || f.line.is_some() && f.line != m.line || f.id.is_some_and(|i| alive.contains(&i))
}
/// Whether the footer or the date written in a master is not what its slides show, which have another
/// one: LibreOffice would show that of the master in all of them.
fn replaced(class: Class, t: &Body, ctx: &Ctx) -> bool {
    if !ctx.in_master || ctx.drawing || !matches!(class, Class::Footer | Class::Date) {
        return false;
    }
    let words = |t: &Body| t.paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>().join(" ").trim().to_string();
    let own = words(t);
    let others = || ctx.p.slides.iter().filter(|l| l.master == ctx.master).flat_map(|l| &l.shapes).filter(|f| f.placeholder.is_some_and(|m| m.class == class)).filter_map(|f| f.text.as_ref());
    !own.is_empty() && others().any(|t| Some(words(t)).is_some_and(|w| !w.is_empty() && w != own))
}
/// The paragraphs without what is written in them, with the letters it has.
fn emptied(v: &[Paragraph]) -> Vec<Paragraph> {
    let Some(first) = v.first() else { return vec![] };
    let mut p = first.clone();
    let letter = p.runs.iter().find_map(|r| match r {
        Run::Text(_, c) => Some(c.clone()),
        _ => None,
    });
    p.runs.clear();
    p.end = letter.unwrap_or(p.end);
    vec![p]
}
/// The date, the footer and the number of a master are the places for what each slide declares or
/// has, which is not seen without these fields. `from` is where the paragraphs of the frame start.
/// `letter` is the text style of the footer, which has no run to say it.
fn declared(o: &mut String, from: usize, class: Class, letter: Option<String>) {
    let field = match class {
        Class::Date => "<presentation:date-time/>",
        Class::Footer => "<presentation:footer/>",
        Class::Number => "<text:page-number>&lt;number&gt;</text:page-number>",
        _ => return,
    };
    if let (Class::Date, Some(a)) = (class, o[from..].find("<text:date")) {
        if let Some(n) = o[from + a..].find("</text:date>") {
            // It has no format of its own in ODF: each slide declares it, and those to come cannot.
            let format = (1..=13).find(|k| *k != super::dates::DATE && o[from + a..from + a + n].contains(&format!("style:data-style-name=\"{}\"", super::dates::style_name(*k))));
            let field = format.map_or(field.to_string(), |k| format!("<presentation:date-time ro:date=\"{k}\"/>"));
            o.replace_range(from + a..from + a + n + "</text:date>".len(), &field);
        }
        return;
    }
    // Only if there is no text of its own.
    let blank = o[from..].split('<').all(|p| p.split_once('>').is_none_or(|x| x.1.trim().is_empty())) && !o[from..].contains("<text:page-number");
    if let Some(end) = o[from..].find("</text:p>").filter(|_| blank) {
        o.insert_str(from + end, &letter.map_or(field.to_string(), |n| format!("<text:span text:style-name=\"{n}\">{field}</text:span>")));
    }
}
/// `draw:image-map` of a picture.
fn map_of(f: &Shape, ctx: &Ctx) -> String {
    let (Some(m), Kind::Image { middle, .. }) = (&f.map, &f.kind) else { return String::new() };
    let (w, h) = ctx.sizes.get(middle).copied().unwrap_or((f.bbox.w, f.bbox.h));
    m.odf((w as f64 / 12_700., h as f64 / 12_700.))
}
fn shape_element(o: &mut String, f: &Shape, ctx: &mut Ctx, (layer, name, listener, description): (&str, &str, &str, &str)) {
    if let Some(cut) = super::pictures::cut_to_shape(f) {
        return shape_element(o, &cut, ctx, (layer, &format!("{name} ro:picture=\"true\""), listener, description));
    }
    // Graphic properties.
    let mut g = super::look::odf_style(&f.look, matches!(f.kind, Kind::Image { .. }));
    if matches!(f.kind, Kind::Image { .. }) {
        g += &super::look::odf_tint(&f.extras);
    }
    let glow = super::look::odf_letters(&f.extras);
    if let Some(r) = &f.fill {
        g += &fill_of(r, f, ctx);
    }
    if let Some(l) = &f.line {
        g += &line_attrs(l, ctx);
        super::tips::to_odf(&mut g, f, &mut ctx.com.arrowheads);
        super::tips::dashes_to_odf(&mut g, f, &mut ctx.com.own_dashes);
    }
    // Of a picture, also of one in a placeholder: what is cropped of it and how it is mirrored.
    let mut bbox = f.bbox;
    if let Kind::Image { middle, clip } = &f.kind {
        if clip.iter().any(|v| *v != 0.) {
            if let Some((w, h)) = ctx.sizes.get(middle) {
                // Finely: of a small picture, a tenth of a thousandth of its size is seen.
                let v = |i: usize, d: Emu| match clip[i] * d as f64 / CM {
                    v if v == 0. => "0cm".to_string(),
                    v => format!("{v:.7}cm"),
                };
                let _ = write!(g, " fo:clip=\"rect({}, {}, {}, {})\"", v(1, *h), v(2, *w), v(3, *h), v(0, *w));
            }
        }
        // LibreOffice does not see "vertical": upside down is half a turn more, and the other side.
        if bbox.fv {
            bbox = Rect { fh: !bbox.fh, fv: false, rot: (bbox.rot + 180.).rem_euclid(360.), ..bbox };
        }
        if bbox.fh {
            g += " style:mirror=\"horizontal\"";
        }
    } else if bbox.fv && f.placeholder.is_some() && matches!(f.kind, Kind::Geom { .. }) {
        // A frame has no sides to change, but its text is upside down.
        bbox = Rect { fh: !bbox.fh, fv: false, rot: (bbox.rot + 180.).rem_euclid(360.), ..bbox };
    }
    if let Some(m) = f.placeholder {
        // LibreOffice does not take these from their style: it would paint them its blue.
        if matches!(m.class, Class::Date | Class::Footer | Class::Number | Class::Header) {
            for (none, attribute) in [(f.fill.is_none(), " draw:fill=\"none\""), (f.line.is_none(), " draw:stroke=\"none\"")] {
                g += if none { attribute } else { "" };
            }
        }
        let pres = pres_style(m.class, ctx);
        let t = f.text.clone().unwrap_or_default();
        g += &(body_attrs(&t, true, t.vertical && !t.upwards) + &margins(&t));
        if t.centered && !t.vertical {
            g += " draw:textarea-horizontal-align=\"center\"";
        }
        // One with text that does not fit as its master says so itself.
        if !ctx.in_master && !matches!(t.fitting, Some(Wrap::Shrink(..))) && !(f.empty && t.fitting.is_none()) && ctx.p.masters.get(ctx.master).is_some_and(|x| shrinks(x, m.class)) {
            g += " draw:fit-to-size=\"false\" style:shrink-to-fit=\"false\"";
        }
        let pp = super::extras::with_even(if t.vertical { vertical_text(t.upwards) } else { "" }, &f.extras);
        let est = if g.is_empty() && pp.is_empty() && glow.is_empty() { pres } else { ctx.auto.set("presentation", "pr", format!(" style:parent-style-name=\"{pres}\">{}{pp}{glow}", super::look::graphic_properties(&g, Some(&t)))) };
        let marc = if f.empty { " presentation:placeholder=\"true\"" } else { "" };
        let place = match &f.kind {
            Kind::Table(t) => table_place(t, &f.bbox),
            Kind::Chart(_) => position(&f.bbox),
            _ => position(&bbox),
        };
        // A frame is a rectangle for the others.
        let outline = match &f.kind {
            Kind::Geom { prst, aj } if prst != "rect" => format!(" ro:shape=\"{}{}\"", xml_escape(prst), aj.iter().map(|a| format!(" {}", a.1)).collect::<String>()),
            _ => String::new(),
        };
        let _ = write!(o, "<draw:frame{name} presentation:style-name=\"{est}\"{layer}{place}{outline} presentation:class=\"{}\"{marc} presentation:user-transformed=\"true\">", odf_class(m.class));
        // Images and tables inside a placeholder.
        match &f.kind {
            Kind::Image { middle, .. } => {
                let h = ctx.media.get(*middle).cloned().unwrap_or_default();
                let _ = write!(o, "{}{}", ctx.object(f), picture(&h));
            }
            Kind::Table(t) => table(o, t, &f.extras, ctx),
            Kind::Chart(i) => o.push_str(&super::charts::object(*i)),
            _ => {
                o.push_str("<draw:text-box>");
                let body = matches!(m.class, Class::Body | Class::Object);
                let waiting = waiting_letters(f).filter(|_| !ctx.in_master);
                // Not in a list if it says nothing of one: it has nothing to be seen, and it is read as the first of them.
                if let Some(p) = &waiting {
                    let from = o.len();
                    paragraphs(o, std::slice::from_ref(p), ctx, body && p.bullet.is_some() || p.level > 0, &[]);
                    if p.bullet == Some(Bullet::Nothing) && p.level == 0 {
                        o.insert_str(from + "<text:p".len(), " ro:list=\"none\"");
                    }
                }
                if !f.empty {
                    let level = |k: usize| -> Option<Paragraph> {
                        let master_def = ctx.p.masters.get(ctx.master)?;
                        match m.class {
                            Class::Body | Class::Object => master_def.body.get(k).cloned(),
                            Class::Subtitle if k == 0 => Some(master_def.subtitle.clone()),
                            _ => None,
                        }
                    };
                    let levels: Vec<Option<Paragraph>> = (0..9).map(level).collect();
                    let from = o.len();
                    let mut shown = if replaced(m.class, &t, ctx) { emptied(&t.paragraphs) } else { t.paragraphs.clone() };
                    // Its master says a side, and in ODF where it starts: from right to left that is the other one.
                    for p in shown.iter_mut().filter(|p| p.rtl == Some(true) && p.align.is_none()) {
                        let of = if m.class == Class::Title { ctx.p.masters.get(ctx.master).map(|x| x.title.clone()) } else { levels.get(p.level as usize).cloned().flatten() };
                        p.align = of.filter(|l| l.rtl != Some(true)).and_then(|l| l.align).filter(|a| matches!(a, Align::Left | Align::Right));
                    }
                    paragraphs(o, &shown, ctx, body, &levels);
                    if ctx.in_master && !ctx.drawing {
                        let letter = t.paragraphs.first().map(|p| font_attrs(&Char { link: None, ..p.end.clone() }, ctx)).filter(|a| !a.is_empty() && m.class == Class::Footer);
                        let letter = letter.map(|a| ctx.auto.set("text", "T", format!("><style:text-properties{a}/>")));
                        declared(o, from, m.class, letter);
                    }
                }
                o.push_str("</draw:text-box>");
            }
        }
        let _ = write!(o, "{listener}{description}</draw:frame>");
        return;
    }
    match &f.kind {
        Kind::Group(v) => {
            let held = super::look::odf_locks(&f.look);
            let est = if held.is_empty() { String::new() } else { format!(" draw:style-name=\"{}\"", ctx.auto.set("graphic", "gr", format!("><style:graphic-properties{held}/>"))) };
            let _ = write!(o, "<draw:g{name}{est}>{description}{listener}");
            for h in v {
                // LibreOffice only looks at that of each shape.
                if f.hidden && !h.hidden {
                    shape(o, &Shape { hidden: true, ..h.clone() }, ctx);
                } else {
                    shape(o, h, ctx);
                }
            }
            o.push_str("</draw:g>");
        }
        Kind::Image { middle, .. } => {
            if f.fill.is_none() {
                g += " draw:fill=\"none\"";
            }
            if f.line.is_none() {
                g += " draw:stroke=\"none\"";
            }
            let est = ctx.graphic(format!(" style:parent-style-name=\"standard\"><style:graphic-properties{g}/>"));
            let h = ctx.media.get(*middle).cloned().unwrap_or_default();
            let plugin = f.clip.as_ref().and_then(|c| Some(super::media::odp_plugin(ctx.media.get(c.middle)?, c, &|i| ctx.media.get(i).cloned()))).unwrap_or_default();
            let leans = super::extras::get(&f.extras, super::extras::LEANS).and_then(|k| k.parse::<f64>().ok()).filter(|k| k.abs() <= 20.);
            let place = leans.map_or_else(|| position(&bbox), |k| leaning(&bbox, k));
            let _ = write!(o, "<draw:frame{name} draw:style-name=\"{est}\"{layer}{place}>{plugin}{}{}{listener}{description}</draw:frame>", ctx.object(f), picture(&h));
        }
        Kind::Table(t) => {
            let shadow = super::look::Look { shadow: f.look.shadow.clone(), ..Default::default() };
            let est = ctx.graphic(format!(" style:parent-style-name=\"standard\"><style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\"{}{}/>", super::look::odf_style(&shadow, false), super::look::odf_locks(&f.look)));
            let _ = write!(o, "<draw:frame{name} draw:style-name=\"{est}\"{layer}{}>", table_place(t, &f.bbox));
            table(o, t, &f.extras, ctx);
            let _ = write!(o, "{listener}{description}</draw:frame>");
        }
        Kind::Chart(i) => {
            let est = ctx.graphic(format!(" style:parent-style-name=\"standard\"><style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\"{}/>", super::look::odf_locks(&f.look)));
            let _ = write!(o, "<draw:frame{name} draw:style-name=\"{est}\"{layer}{}>{}{listener}{description}</draw:frame>", position(&f.bbox), super::charts::object(*i));
        }
        Kind::Formula(i) => {
            for (none, attribute) in [(f.fill.is_none(), " draw:fill=\"none\""), (f.line.is_none(), " draw:stroke=\"none\"")] {
                g += if none { attribute } else { "" };
            }
            let est = ctx.graphic(format!(" style:parent-style-name=\"standard\"><style:graphic-properties{g}/>"));
            let alone = super::extras::get(&f.extras, super::equations::ALONE).map(|v| format!(" ro:alone=\"{}\"", xml_escape(v))).unwrap_or_default();
            let _ = write!(o, "<draw:frame{name} draw:style-name=\"{est}\"{layer}{}{alone}>{}{listener}{description}</draw:frame>", position(&bbox), super::equations::object(*i));
        }
        Kind::Connector(prst) => {
            if f.line.is_none() {
                g += " draw:stroke=\"solid\" svg:stroke-color=\"#000000\"";
            }
            if f.fill.is_none() {
                g += " draw:fill=\"none\"";
            }
            if let Some(t) = f.text.as_ref().filter(|t| t.margins.is_some() || t.wrap.is_some()) {
                g += &(body_attrs(t, false, false) + &margins(t));
                // When it says nothing, its text goes where its paragraphs do.
                if t.centered && t.wrap == Some(false) && t.paragraphs.iter().any(|p| p.align != Some(Align::Center)) {
                    g += " draw:textarea-horizontal-align=\"center\"";
                }
            }
            super::curved::to_odf(&mut g, f);
            let length = super::extras::get(&f.extras, "measure").map(MeasureLook::read);
            let letters = if let Some(m) = &length {
                // As it is drawn here: small letters.
                let place = ["above", "center", "below"][m.place as usize];
                let _ = write!(g, " draw:unit=\"{}\" draw:show-unit=\"{}\" draw:decimal-places=\"{}\" draw:measure-vertical-align=\"{place}\" draw:line-distance=\"{}\"", ctx.p.scale.of(m).unit.name(), m.show_unit, m.decimals, cm((m.distance as f64 * 12_700.).round() as Emu));
                super::measured::to_odf(&mut g, f, super::extras::get(&f.extras, "measure").unwrap_or(""), ctx.p.scale.of(m).unit);
                format!("<style:text-properties{}/>", font_attrs(&super::measured::letters(f), ctx))
            } else {
                String::new()
            };
            let far = super::extras::get(&f.extras, super::extras::SPACING).unwrap_or("");
            for (k, v) in super::extras::SPACINGS.iter().zip(far.split(' ')).filter_map(|(k, v)| Some((k, v.parse::<Emu>().ok()?))) {
                let _ = write!(g, " {k}=\"{}\"", cm(v));
            }
            let est = ctx.graphic(format!(" style:parent-style-name=\"standard\"><style:graphic-properties{g}/>{letters}"));
            let ((x1, y1), (x2, y2)) = f.bbox.ends();
            let p = |v: f64| cm(v.round() as Emu);
            let paste = f.link.is_some_and(|e| [e.begin, e.end].iter().flatten().any(|x| ctx.alive.contains(&x.0)));
            let (tag, kind) = match prst.as_str() {
                _ if length.is_some() => ("draw:measure", ""),
                // The text of a line goes along it: one that does not is that of a connector.
                "line" if !paste && f.text.as_ref().is_none_or(|t| t.paragraphs.iter().all(|p| p.runs.is_empty()) || along(&f.bbox, t.upright)) => ("draw:line", ""),
                "line" => ("draw:connector", " draw:type=\"line\""),
                "straightConnector1" if super::extras::get(&f.extras, super::extras::STUBS).is_some() => ("draw:connector", " draw:type=\"lines\""),
                "straightConnector1" => ("draw:connector", " draw:type=\"line\""),
                p if p.starts_with("curved") => ("draw:connector", " draw:type=\"curve\""),
                _ => ("draw:connector", " draw:type=\"standard\""),
            };
            let mut refs = if tag == "draw:connector" { super::connectors::written_skew(f, f.link.map_or([0.; 2], |l| [l.begin, l.end].map(|e| e.and_then(|e| ctx.lines.get(&e.0)).copied().unwrap_or(0.)))) } else { String::new() };
            if tag == "draw:connector" {
                refs += &super::connectors::route(f);
            }
            // Which sides were chosen by hand: ODF always says the side.
            if let Some(v) = super::extras::get(&f.extras, "sides").filter(|_| f.link.is_some() && tag == "draw:connector") {
                let _ = write!(refs, " ro:sides=\"{}\"", xml_escape(v));
            }
            if let Some(e) = &f.link {
                for (k, l) in [("start", e.begin), ("end", e.end)] {
                    if let Some((id, idx)) = l.filter(|x| ctx.alive.contains(&x.0)) {
                        let _ = write!(refs, " draw:{k}-shape=\"{}\"", ctx.id_odf(id));
                        if let Some(g) = odf_point(idx) {
                            let _ = write!(refs, " draw:{k}-glue-point=\"{g}\"");
                        }
                    }
                }
            }
            let _ = write!(o, "<{tag}{name} draw:style-name=\"{est}\"{layer}{kind}{refs} svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\">{listener}", p(x1), p(y1), p(x2), p(y2));
            match &f.text {
                Some(t) if length.is_none() => of_shape(o, t, ctx),
                // The length goes in fields: LibreOffice shows nothing without them.
                _ if length.is_some() => {
                    let m = length.unwrap_or_default();
                    let v = ctx.p.scale.figures(((x2 - x1).hypot(y2 - y1) / 12_700.) as f32, &m);
                    let field = format!("<text:measure text:kind=\"value\">{v}</text:measure>{}<text:measure text:kind=\"unit\">{unit}</text:measure>", if m.show_unit { "<text:s/>" } else { "" }, unit = ctx.p.scale.of(&m).unit.name());
                    o.push_str(&super::measured::words_to_odf(f, &field));
                }
                _ => o.push_str("<text:p/>"),
            }
            let _ = write!(o, "{description}</{tag}>");
        }
        // Their text neither wraps nor turns. In a presentation, only those that were so.
        Kind::Custom(v) if (ctx.drawing || super::extras::get(&f.extras, super::extras::PLAIN).is_some()) && f.text.as_ref().is_none_or(|t| t.paragraphs.is_empty() || t.wrap == Some(false) && t.turn == 0. && !t.upright && t.warp.is_none()) && v.len() == 1 && !v[0].cmds.is_empty() && super::native::write(f, "").is_none() => {
            let c = &v[0];
            let t = f.text.clone().unwrap_or_default();
            if !c.fill {
                // Path without fill (open line): not even the shape's colour fills it.
                g = super::look::odf_style(&f.look, false) + " draw:fill=\"none\"";
                if let Some(l) = &f.line {
                    g += &line_attrs(l, ctx);
                    super::tips::to_odf(&mut g, f, &mut ctx.com.arrowheads);
        super::tips::dashes_to_odf(&mut g, f, &mut ctx.com.own_dashes);
                }
            } else if f.fill.is_none() {
                g += " draw:fill=\"none\"";
            }
            if f.line.is_none() {
                g += " draw:stroke=\"none\"";
            }
            let blank = f.text.as_ref().is_none_or(|t| t.paragraphs.is_empty()) && c.fill;
            let mut place = path_place(f);
            super::frame::to_odf(&mut place, f);
            super::curved::to_odf(&mut place, f);
            g += &place;
            g += &margins(&t);
            let pp = super::extras::with_even(if blank { CENTERED } else { side_of_all(f, &t, &place) }, &f.extras);
            let est = ctx.graphic(format!(" style:parent-style-name=\"standard\">{}{pp}{glow}", super::look::graphic_properties(&g, Some(&t))));
            let (tag, shape_xml) = path_shape(c, &f.bbox);
            let _ = write!(o, "<{tag}{name} draw:style-name=\"{est}\"{layer}{}{shape_xml}>{listener}", position(&f.bbox));
            of_shape(o, &t, ctx);
            let _ = write!(o, "{description}</{tag}>");
        }
        _ => {
            let t = f.text.clone().unwrap_or_default();
            let text_box = is_text_box(f);
            if f.fill.is_none() {
                g += " draw:fill=\"none\"";
            }
            if f.line.is_none() {
                g += " draw:stroke=\"none\"";
            }
            // What is typed later in a shape without text goes in its middle.
            let blank = f.text.as_ref().is_none_or(|t| t.paragraphs.is_empty()) && !text_box;
            let mut place = place(f);
            super::frame::to_odf(&mut place, f);
            super::curved::to_odf(&mut place, f);
            g += &place;
            g += &margins(&t);
            let turned = turned(&t);
            let text_box = text_box && !turned;
            if turned {
                g += if t.upwards { " loext:writing-mode=\"bt-lr\"" } else { " loext:writing-mode=\"tb-rl90\"" };
            }
            let pp = if blank {
                CENTERED
            } else if t.vertical && !turned {
                vertical_text(t.upwards)
            } else if !text_box && !turned && t.warp.is_none() {
                side_of_all(f, &t, &place)
            } else {
                ""
            };
            let pp = super::extras::with_even(pp, &f.extras);
            // LibreOffice draws fontwork with the shape's own letter, not that of its text.
            let tp = match (&t.warp, t.paragraphs.iter().flat_map(|p| &p.runs).find_map(|r| if let Run::Text(_, l) = r { Some(l) } else { None })) {
                (Some(_), Some(l)) => format!("<style:text-properties{}/>", font_attrs(&Char { link: None, color: None, ..l.clone() }, ctx)),
                _ => glow,
            };
            let caption = || super::caption::to_odf(f).map(|c| ("draw:caption", c));
            let plain = if text_box || turned { None } else { plain_shape(f).or_else(caption) };
            if plain.as_ref().is_some_and(|p| p.0 == "draw:caption") {
                super::caption::style(&mut g, f);
            }
            let est = ctx.graphic(format!(" style:parent-style-name=\"standard\">{}{pp}{tp}", super::look::graphic_properties(&g, Some(&t))));
            if text_box {
                let _ = write!(o, "<draw:frame{name} draw:style-name=\"{est}\"{layer}{}><draw:text-box>", position(&f.bbox));
                of_shape(o, &t, ctx);
                let _ = write!(o, "</draw:text-box>{listener}{description}</draw:frame>");
                return;
            }
            if let Some((tag, more)) = plain {
                let _ = write!(o, "<{tag}{name} draw:style-name=\"{est}\"{layer}{}{more}>{listener}", position(&f.bbox));
                of_shape(o, &t, ctx);
                let _ = write!(o, "{description}</{tag}>");
                return;
            }
            let turn = super::groups::mirrored_turn(f.bbox.rot, f.bbox.fh != f.bbox.fv);
            let _ = write!(o, "<draw:custom-shape{name} draw:style-name=\"{est}\"{layer}{}>{listener}", position(&Rect { rot: turn, ..f.bbox }));
            of_shape(o, &t, ctx);
            o.push_str(&odf_geometry(f));
            let _ = write!(o, "{description}</draw:custom-shape>");
        }
    }
}

/// The paragraphs of a shape; in one without words, the one that says how they will be.
fn of_shape(o: &mut String, t: &Body, ctx: &mut Ctx) {
    let from = o.len();
    match t.waiting.as_deref().filter(|_| t.paragraphs.is_empty()) {
        Some(p) => {
            paragraphs(o, std::slice::from_ref(p), ctx, false, &[]);
            if let Some(at) = o[from..].find("<text:p") {
                o.insert_str(from + at + "<text:p".len(), " ro:waiting=\"true\"");
            }
        }
        None => paragraphs(o, &t.paragraphs, ctx, false, &[]),
    }
}

/// Whether it is written as a frame, and not as a shape: a frame cannot be upside down.
fn is_text_box(f: &Shape) -> bool {
    f.fill.as_ref().is_none_or(|r| *r == Fill::Nothing) && f.line.as_ref().is_none_or(|l| l.color.is_none()) && matches!(&f.kind, Kind::Geom { prst, .. } if prst == "rect") && f.bbox.rot == 0. && !f.bbox.fv && f.text.as_ref().is_some_and(|t| t.warp.is_none() && (f.placeholder.is_some() || !t.paragraphs.is_empty()))
}
/// The attributes that say where the text of a shape goes. In one without text, what is typed later
/// goes in its middle.
pub(super) fn place(f: &Shape) -> String {
    let text_box = is_text_box(f);
    let Some(t) = &f.text else {
        return format!("{BLANK}{}", if plain_shape(f).is_none() { " draw:auto-grow-height=\"false\"" } else { "" });
    };
    if t.in_columns() {
        return body_attrs(t, text_box, true);
    }
    let turned = turned(t);
    let upright_box = text_box && !turned;
    let plain = !upright_box && !turned && plain_shape(f).is_some();
    let across = match (&t.warp, t.centered, plain || t.wrap == Some(false)) {
        (Some(_), ..) | (_, true, _) => "center",
        (_, _, true) if !upright_box && t.paragraphs.windows(2).any(|p| p[0].align != p[1].align) => "justify",
        (_, _, true) if !upright_box => match t.paragraphs.first().and_then(|p| p.align) {
            Some(Align::Right) => "right",
            Some(Align::Center) => "center",
            _ => "left",
        },
        _ => grows_from(t, upright_box),
    };
    // Every shape without text is as this one, and it does not mean that it was asked for.
    let asked = if t.centered && t.paragraphs.iter().all(|p| p.runs.is_empty()) { " ro:centered=\"true\"" } else { "" };
    format!(" draw:textarea-horizontal-align=\"{across}\"{}{asked}", body_attrs(t, text_box, false))
}
/// Those of a path.
pub(super) fn path_place(f: &Shape) -> String {
    match &f.text {
        None if matches!(&f.kind, Kind::Custom(v) if v[0].fill) => format!("{BLANK} draw:auto-grow-height=\"false\""),
        None => String::new(),
        Some(t) if t.centered => format!(" draw:textarea-horizontal-align=\"center\"{}", body_attrs(t, false, false)),
        Some(t) => body_attrs(t, false, false),
    }
}
/// The alignment of the shape itself, for one whose text does not wrap and has no side in its attributes `place`:
/// when a line is wider than the shape, LibreOffice looks there, and not at the paragraphs, to know where it begins.
fn side_of_all(f: &Shape, t: &Body, place: &str) -> &'static str {
    let side = place.split_once("draw:textarea-horizontal-align=\"").map(|p| p.1);
    if t.wrap != Some(false) || side.is_some_and(|v| !v.starts_with("justify\"")) {
        return "";
    }
    match super::frame::own_align(f).unwrap_or_else(|| super::frame::implied(t)) {
        "center" => CENTERED,
        "right" => "<style:paragraph-properties fo:text-align=\"right\"/>",
        _ => "",
    }
}

/// One of the oldest shapes of LibreOffice, that came as such and still is: its element, and its corners or
/// its angles.
pub(super) fn plain_shape(f: &Shape) -> Option<(&'static str, String)> {
    super::extras::get(&f.extras, super::extras::PLAIN)?;
    // They do not wrap their text, nor turn it by itself.
    let (Kind::Geom { prst, aj }, false, false) = (&f.kind, f.bbox.fh, f.bbox.fv) else { return None };
    if f.text.as_ref().is_some_and(|t| (t.wrap != Some(false) && !matches!(t.fitting, Some(Wrap::Shrink(..)))) || t.turn != 0. || t.upright || t.warp.is_some()) {
        return None;
    }
    let n = |k: &str| aj.iter().find(|a| a.0 == k).map(|a| a.1);
    let kind = match prst.as_str() {
        "rect" => return Some(("draw:rect", String::new())),
        "roundRect" => {
            let r = (n("adj").unwrap_or(16_667).clamp(0, 50_000) as f64 / 100_000. * f.bbox.w.min(f.bbox.h) as f64) as Emu;
            return Some(("draw:rect", format!(" draw:corner-radius=\"{}\"", cm(r))));
        }
        "ellipse" => return Some(("draw:ellipse", String::new())),
        "pie" => "section",
        "chord" => "cut",
        "arc" => "arc",
        _ => return None,
    };
    // The angles that are seen, to those of the circle before it is squashed.
    let (w, h) = (f.bbox.w.max(1) as f64, f.bbox.h.max(1) as f64);
    let angle = |k: &str| {
        let g = (-(n(k)? as f64) / 60_000.).to_radians();
        Some((w * g.sin()).atan2(h * g.cos()).to_degrees().rem_euclid(360.))
    };
    Some(("draw:ellipse", format!(" draw:kind=\"{kind}\" draw:start-angle=\"{:.2}deg\" draw:end-angle=\"{:.2}deg\"", angle("adj2")?, angle("adj1")?)))
}

/// Where the text of a shape is, across. A box that grows with its text does it from the side its
/// text is aligned to: LibreOffice would grow it from its middle, and move it, when the font is not
/// quite the same.
fn grows_from(t: &Body, text_box: bool) -> &'static str {
    let first = t.paragraphs.first();
    if t.wrap != Some(false) || !text_box || first.is_some_and(|p| p.rtl == Some(true)) {
        return "justify";
    }
    match first.and_then(|p| p.align) {
        None | Some(Align::Left | Align::Just) => "left",
        Some(Align::Right) => "right",
        Some(Align::Center) => "justify",
    }
}

/// A single-piece path as `draw:polyline`, `draw:polygon` or `draw:path`: what Draw
/// shows as an editable polyline or curve, not as a custom shape. Returns the element name
/// and its geometry attributes (in hundredths of a millimetre, with flips applied).
fn path_shape(c: &Path, bbox: &Rect) -> (&'static str, String) {
    let (w, h) = ((bbox.w as f64 / 360.).round().max(1.), (bbox.h as f64 / 360.).round().max(1.));
    let (sx, sy) = (w / c.w.max(1e-6), h / c.h.max(1e-6));
    let t = |x: f64, y: f64| {
        let (x, y) = (x * sx, y * sy);
        ((if bbox.fh { w - x } else { x }).round(), (if bbox.fv { h - y } else { y }).round())
    };
    let view = format!(" svg:viewBox=\"0 0 {w} {h}\"");
    let n = c.cmds.len();
    let closed = matches!(c.cmds.last(), Some(Cmd::Z));
    let simple = n >= 2 && matches!(c.cmds[0], Cmd::M(..)) && c.cmds[1..].iter().enumerate().all(|(i, m)| matches!(m, Cmd::L(..)) || (matches!(m, Cmd::Z) && i == n - 2));
    if simple {
        let pts: Vec<String> = c.cmds.iter().filter_map(|m| if let Cmd::M(x, y) | Cmd::L(x, y) = m { let (x, y) = t(*x, *y); Some(format!("{x},{y}")) } else { None }).take(50_000).collect();
        return (if closed { "draw:polygon" } else { "draw:polyline" }, format!("{view} draw:points=\"{}\"", pts.join(" ")));
    }
    let mut d = String::new();
    let mut act = (0., 0.);
    let mut begin = (0., 0.);
    for m in c.cmds.iter().take(100_000) {
        match m {
            Cmd::M(x, y) => {
                act = (*x, *y);
                begin = act;
                let (x, y) = t(*x, *y);
                let _ = write!(d, "M{x} {y} ");
            }
            Cmd::L(x, y) => {
                act = (*x, *y);
                let (x, y) = t(*x, *y);
                let _ = write!(d, "L{x} {y} ");
            }
            Cmd::C(p) => {
                act = (p[4], p[5]);
                let (a, b, e) = (t(p[0], p[1]), t(p[2], p[3]), t(p[4], p[5]));
                let _ = write!(d, "C{} {} {} {} {} {} ", a.0, a.1, b.0, b.1, e.0, e.1);
            }
            Cmd::Q(p) => {
                // Quadratic curve as a cubic one: the control points go at two thirds.
                let (p0, q1, q2) = (act, (p[0], p[1]), (p[2], p[3]));
                let c1 = (p0.0 + 2. / 3. * (q1.0 - p0.0), p0.1 + 2. / 3. * (q1.1 - p0.1));
                let c2 = (q2.0 + 2. / 3. * (q1.0 - q2.0), q2.1 + 2. / 3. * (q1.1 - q2.1));
                act = q2;
                let (a, b, e) = (t(c1.0, c1.1), t(c2.0, c2.1), t(q2.0, q2.1));
                let _ = write!(d, "C{} {} {} {} {} {} ", a.0, a.1, b.0, b.1, e.0, e.1);
            }
            Cmd::Z => {
                act = begin;
                d += "Z ";
            }
        }
    }
    ("draw:path", format!("{view} svg:d=\"{}\"", d.trim_end()))
}

/// `draw:enhanced-geometry` with an explicit path, so LibreOffice does not depend on its own shapes.
pub(super) fn odf_geometry(f: &Shape) -> String {
    super::glue::in_geometry(f, its_geometry(f))
}
fn its_geometry(f: &Shape) -> String {
    let mut mirror = format!(" draw:mirror-horizontal=\"{}\" draw:mirror-vertical=\"{}\"", f.bbox.fh, f.bbox.fv);
    let turn = f.text.as_ref().map_or(0., |t| if t.upright { f.bbox.rot } else { -t.turn });
    if turn != 0. {
        let _ = write!(mirror, " draw:text-rotate-angle=\"{turn}\"");
    }
    if let Some(w) = f.text.as_ref().and_then(|t| t.warp.as_ref()) {
        // One that was not of LibreOffice is still drawn as it was when it comes back.
        let own = if w.scale.is_none() { " ro:own=\"true\"" } else { "" };
        return super::fontwork::write(w, &(mirror + own));
    }
    if let Some(x) = super::native::write(f, &mirror) {
        return x;
    }
    // The box of the text, always: LibreOffice would take the one of its own shape, in its own units.
    let areas = |prst: &str, w: f64, h: f64, aj: &dyn Fn(&str) -> Option<f32>| {
        let a = render::presets::text_box(prst, aj, w as f32, h as f32);
        format!(" draw:text-areas=\"{} {} {} {}\"", a[0].round(), a[1].round(), a[2].round(), a[3].round())
    };
    // Hundredths of a millimetre.
    let (w, h) = ((f.bbox.w as f64 / 360.).max(1.), (f.bbox.h as f64 / 360.).max(1.));
    match &f.kind {
        Kind::Custom(v) if !v.is_empty() => {
            let (bw, bh) = (v[0].w.max(1e-6), v[0].h.max(1e-6));
            let path: Vec<String> = v.iter().map(|c| geometry::odf_path_str(c, w / c.w.max(1e-6), h / c.h.max(1e-6))).collect();
            let _ = (bw, bh);
            let areas = f.area.as_deref().map_or_else(|| areas("", w, h, &|_| None), |[l, t, r, b]| format!(" draw:text-areas=\"{} {} {} {}\"", (w * l).round(), (h * t).round(), (w * (1. - r)).round(), (h * (1. - b)).round()));
            format!("<draw:enhanced-geometry svg:viewBox=\"0 0 {} {}\"{areas} draw:type=\"non-primitive\"{mirror} draw:enhanced-path=\"{}\"/>", w.round(), h.round(), path.join(" "))
        }
        Kind::Geom { prst, aj } => {
            // With adjust values, LibreOffice's type would read them in its own units: better the OOXML one.
            let kind = match geometry::native_shape(prst).filter(|_| aj.is_empty()) {
                Some(n) => n.to_string(),
                None => format!("ooxml-{prst}"),
            };
            let query = |k: &str| aj.iter().find(|a| a.0 == k).map(|a| a.1 as f32);
            let paths = render::geometry::preset(prst, &query, w as f32, h as f32).or_else(|| render::geometry::preset("rect", &|_| None, w as f32, h as f32)).unwrap_or_default();
            let mut path = String::new();
            for t in &paths {
                for (pts, closed) in &t.contours {
                    for (i, p) in pts.iter().enumerate().take(20_000) {
                        let _ = write!(path, "{} {} {} ", if i == 0 { "M" } else { "L" }, p.0.round(), p.1.round());
                    }
                    if *closed {
                        path += "Z ";
                    }
                }
                if !t.fill {
                    path += "F ";
                }
                path += geometry::odf_shade(t.shade);
                if !t.line {
                    path += "S ";
                }
                path += "N ";
            }
            let mods = if aj.is_empty() { String::new() } else { format!(" draw:modifiers=\"{}\"", aj.iter().map(|a| a.1.to_string()).collect::<Vec<_>>().join(" ")) };
            format!("<draw:enhanced-geometry svg:viewBox=\"0 0 {} {}\"{} draw:type=\"{}\"{mods}{mirror} draw:enhanced-path=\"{}\"/>", w.round(), h.round(), areas(prst, w, h, &query), xml_escape(&kind), path.trim_end())
        }
        _ => format!("<draw:enhanced-geometry svg:viewBox=\"0 0 21600 21600\" draw:text-areas=\"0 0 21600 21600\" draw:type=\"rectangle\"{mirror} draw:enhanced-path=\"M 0 0 L 21600 0 21600 21600 0 21600 Z N\"/>"),
    }
}

/// That of its rows: LibreOffice would stretch them to fill a taller frame.
/// Where a table is: upright for all, and how much it is turned.
fn table_place(t: &Table, b: &Rect) -> String {
    let h = table_height(t);
    // It turns over its centre.
    let y = if b.rot == 0. { b.y } else { b.y.saturating_add((b.h - h) / 2) };
    let mut s = position(&Rect { rot: 0., y, h, ..*b });
    if b.rot != 0. {
        let _ = write!(s, " {}=\"{}\"", super::TURN, b.rot);
    }
    s
}
fn table_height(t: &Table) -> Emu {
    t.rows.iter().fold(0, |a: Emu, r| a.saturating_add(r.0.max(0)))
}
fn table(o: &mut String, t: &Table, extras: &[(String, String)], ctx: &mut Ctx) {
    let parts: String = super::table_style::FLAGS.iter().zip(t.parts).filter(|x| x.1).map(|x| format!(" table:{}=\"true\"", x.0 .1)).collect();
    // That of LibreOffice, unless another was chosen here. Its cells say all they have.
    let template = super::extras::get(extras, super::extras::TEMPLATE).filter(|_| t.style.as_deref().is_none_or(|s| s == ooxml::table_styles::PLAIN));
    let style = template.or(t.style.as_deref()).map(|s| format!(" table:template-name=\"{}\"", xml_escape(s))).unwrap_or_default();
    let _ = write!(o, "<table:table{style}{parts}>");
    for c in &t.cols {
        let n = ctx.auto.set("table-column", "co", format!("><style:table-column-properties style:column-width=\"{}\" style:use-optimal-column-width=\"false\"/>", cm(*c)));
        let _ = write!(o, "<table:table-column table:style-name=\"{n}\"/>");
    }
    for (height, cells) in &t.rows {
        let n = ctx.auto.set("table-row", "ro", format!("><style:table-row-properties style:row-height=\"{}\" style:use-optimal-row-height=\"false\"/>", cm(*height)));
        let _ = write!(o, "<table:table-row table:style-name=\"{n}\">");
        for k in 0..t.cols.len() {
            let ce = cells.get(k).cloned().unwrap_or(Cell { cols: 1, rows: 1, ..Default::default() });
            if ce.covered {
                o.push_str("<table:covered-table-cell/>");
                continue;
            }
            let mut g = String::new();
            if let Some(r) = &ce.fill {
                g += &fill_attrs(r, ctx);
            } else if style.is_empty() {
                // LibreOffice would fill it with the colour of its default shape.
                g += " draw:fill=\"none\"";
            }
            if let Some(a) = ce.body.anchor {
                g += match a {
                    TextAnchor::Top => " draw:textarea-vertical-align=\"top\"",
                    TextAnchor::Medium => " draw:textarea-vertical-align=\"middle\"",
                    TextAnchor::Bottom => " draw:textarea-vertical-align=\"bottom\"",
                };
            }
            if let Some([l, tt, r, b]) = ce.body.margins {
                let _ = write!(g, " fo:padding-left=\"{}\" fo:padding-top=\"{}\" fo:padding-right=\"{}\" fo:padding-bottom=\"{}\"", cm(l), cm(tt), cm(r), cm(b));
            }
            let mut borders = String::new();
            for (i, k) in ["left", "right", "top", "bottom"].iter().enumerate() {
                if let Some(l) = &ce.borders[i] {
                    let v = match &l.color {
                        Some(c) => {
                            let kind = match l.dash {
                                DashStyle::Solid => "solid",
                                DashStyle::Dot => "dotted",
                                DashStyle::DashDot | DashStyle::LongDashDot => "dash-dot",
                                DashStyle::LongDashDotDot => "dash-dot-dot",
                                d => super::read_odp::BORDERS.iter().find(|b| b.1 == d).map_or("dashed", |b| b.0),
                            };
                            let kind = if l.double { "double" } else { kind };
                            if l.double {
                                let part = cm(l.width / 6);
                                let _ = write!(borders, " style:border-line-width-{k}=\"{part} {part} {part}\"");
                            }
                            // Half of it, as LibreOffice does (`read_odp::odf_border`).
                            format!("{} {kind} {}", pt(l.width as f32 / PT as f32 / 2.), hex(c.rgb))
                        }
                        None => "none".into(),
                    };
                    let _ = write!(borders, " fo:border-{k}=\"{v}\"");
                }
            }
            let mut body = String::new();
            if !g.is_empty() {
                let _ = write!(body, "<style:graphic-properties{g}/>");
            }
            if ce.body.vertical {
                let _ = write!(body, "<style:table-cell-properties style:rotation-angle=\"{}\"/>", if ce.body.upwards { 90 } else { 270 });
            }
            if !borders.is_empty() {
                let _ = write!(body, "<style:paragraph-properties{borders}/>");
            }
            let est = if body.is_empty() { String::new() } else { format!(" table:style-name=\"{}\"", ctx.auto.set("table-cell", "ce", format!(">{body}"))) };
            let mut span = String::new();
            if ce.cols > 1 {
                let _ = write!(span, " table:number-columns-spanned=\"{}\"", ce.cols);
            }
            if ce.rows > 1 {
                let _ = write!(span, " table:number-rows-spanned=\"{}\"", ce.rows);
            }
            let _ = write!(o, "<table:table-cell{est}{span}{}>", ppt_kept::attr(&ce.own));
            paragraphs(o, &ce.body.paragraphs, ctx, false, &[]);
            o.push_str("</table:table-cell>");
        }
        o.push_str("</table:table-row>");
    }
    o.push_str("</table:table>");
}

/// Paragraphs; in a body placeholder they go inside nested lists that give the level.
fn paragraphs(o: &mut String, v: &[Paragraph], ctx: &mut Ctx, body: bool, levels: &[Option<Paragraph>]) {
    if v.is_empty() {
        o.push_str("<text:p/>");
        return;
    }
    for (k, p) in v.iter().enumerate() {
        // A paragraph that an effect builds by itself is named, as LibreOffice does.
        let named = ctx.para_shape.filter(|s| ctx.para_targets.contains(&(*s, k as u32))).map(|s| {
            let id = super::animations::para_id(&ctx.id_odf(s), k as u32);
            format!(" xml:id=\"{id}\" text:id=\"{id}\"")
        }).unwrap_or_default();
        let base = levels.get(p.level as usize).cloned().flatten();
        let bullet = p.bullet.clone().or_else(|| base.as_ref().and_then(|b| b.bullet.clone()));
        let in_list = if body { !matches!(bullet, Some(Bullet::Nothing)) || p.level > 0 } else { matches!(bullet, Some(Bullet::CharProps { .. } | Bullet::Num { .. } | Bullet::Image { .. })) };
        // Own list style if the bullet or its margins are not the master's.
        // LibreOffice does not inherit the list from the presentation style properly: each list carries its own.
        let own = in_list;
        let list = if own {
            let mut lvl = String::new();
            for k in 0..=(p.level as usize) {
                let b = levels.get(k).cloned().flatten().unwrap_or_default();
                let n = if k == p.level as usize { Paragraph { margin_left: p.margin_left.or(b.margin_left), indent: p.indent.or(b.indent), end: Char { color: p.runs.iter().find_map(|r| if let Run::Text(_, c) = r { c.color } else { None }).or(p.end.color).or(b.end.color), size: p.runs.iter().find_map(|r| if let Run::Text(_, c) = r { c.size } else { None }).or(p.end.size).or(b.end.size), ..Default::default() }, ..Default::default() } } else { b.clone() };
                let vk = if k == p.level as usize { bullet.clone() } else { b.bullet.clone() };
                lvl += &list_level(k, &n, vk.as_ref().filter(|v| **v != Bullet::Nothing), ctx);
            }
            Some(ctx.auto.set("list", "L", lvl))
        } else {
            None
        };
        let pp = para_attrs(p, !in_list);
        // Raised letters are said by each run: from here, those on the line would inherit it.
        let mut tp = font_attrs(&Char { base: p.end.base.filter(|_| p.runs.is_empty()), ..p.end.clone().shared(&p.runs) }, ctx);
        // What it has as its style is of the style.
        let mut said = vec![];
        if let Some(w) = ctx.worn.clone() {
            let all: Vec<String> = p.runs.iter().map(|r| {
                let (Run::Text(_, l) | Run::Field(_, _, l) | Run::Break(l) | Run::Equation(_, l)) = r;
                font_attrs(&Char { link: None, ..l.clone() }, ctx)
            }).collect();
            (tp, said) = w.paragraph(&tp, &all, &ctx.named.usual);
        }
        let mut body_style = String::new();
        let left = p.margin_left.or(base.as_ref().and_then(|b| b.margin_left)).unwrap_or(0);
        let stops = p.tabs.as_ref().map(|t| tab_stops(t, p.fills.as_deref(), left)).unwrap_or_default();
        if !pp.is_empty() || !stops.is_empty() {
            let _ = write!(body_style, "<style:paragraph-properties{pp}>{stops}</style:paragraph-properties>");
        }
        if !tp.is_empty() {
            let _ = write!(body_style, "<style:text-properties{tp}/>");
        }
        let pe = if body_style.is_empty() { String::new() } else { format!(" text:style-name=\"{}\"", ctx.auto.set("paragraph", "P", format!(">{body_style}"))) };
        let mut text = String::new();
        runs(&mut text, &p.runs, &said, ctx);
        let para = format!("<text:p{named}{pe}>{text}</text:p>");
        if !in_list {
            o.push_str(&para);
            continue;
        }
        let nesting = p.level as usize;
        let ls = list.map(|l| format!(" text:style-name=\"{l}\"")).unwrap_or_default();
        let _ = write!(o, "<text:list{ls}>");
        for _ in 0..nesting {
            o.push_str("<text:list-item><text:list>");
        }
        let item = if matches!(bullet, Some(Bullet::Nothing)) { "text:list-header" } else { "text:list-item" };
        // Where the count begins is in the style of the list: LibreOffice adds both up.
        let _ = write!(o, "<{item}>{para}</{item}>");
        for _ in 0..nesting {
            o.push_str("</text:list></text:list-item>");
        }
        o.push_str("</text:list>");
    }
}

/// `said`: what is written of the letters of each one, if it is not all.
fn runs(o: &mut String, v: &[Run], said: &[String], ctx: &mut Ctx) {
    let mut start = true;
    for (k, t) in v.iter().enumerate() {
        let (l, content) = match t {
            Run::Text(s, l) => (l, odf_text(s, &mut start)),
            Run::Equation(e, l) => (l, format!("<text:span{}>{}</text:span>", super::equations::behind(e), odf_text(&super::equations::said(e), &mut start))),
            Run::Break(l) => {
                start = true;
                (l, "<text:line-break/>".to_string())
            }
            Run::Field(c, s, l) => {
                start = false;
                let x = match c {
                    Field::Number => format!("<text:page-number text:select-page=\"current\">{}</text:page-number>", xml_escape(s)),
                    Field::Count => format!("<text:page-count>{}</text:page-count>", xml_escape(s)),
                    Field::Date(n) | Field::Hour(n) => {
                        ctx.auto.dates.insert(*n);
                        let tag = if super::dates::is_time(*n) { "time" } else { "date" };
                        format!("<text:{tag} style:data-style-name=\"{}\">{}</text:{tag}>", super::dates::style_name(*n), xml_escape(s))
                    }
                    Field::PageName => format!("<loext:page-name>{}</loext:page-name>", xml_escape(s)),
                    Field::File(k) => format!("<text:file-name text:display=\"{}\">{}</text:file-name>", FILE_PARTS[*k].1, xml_escape(s)),
                    // LibreOffice shows its own user in one that is not fixed.
                    Field::Author => format!("<text:author-name text:fixed=\"true\">{}</text:author-name>", xml_escape(s)),
                };
                (l, x)
            }
        };
        let own = l.own.clone().filter(|_| said.get(k).is_none());
        let tp = said.get(k).cloned().unwrap_or_else(|| font_attrs(&Char { link: None, own: None, ..l.clone() }, ctx));
        let mut x = content;
        if let Some((e, tip)) = l.link.as_ref().and_then(|e| Some((super::links::odf_href(e, ctx.p)?, super::links::odf_tip(e, "office:title") + &super::links::odf_text_ways(e, ctx.media)))) {
            x = format!("<text:a xlink:type=\"simple\" xlink:href=\"{}\"{tip}>{x}</text:a>", xml_escape(&e));
        }
        // The style goes around the link: LibreOffice only keeps the bare text inside one.
        if !tp.is_empty() || own.is_some() {
            x = format!("<text:span text:style-name=\"{}\">{x}</text:span>", ctx.auto.letters(tp, &own));
        }
        o.push_str(&x);
    }
}

/// Text with the consecutive spaces, tabs and line breaks that ODF requires to be written separately.
pub(super) fn odf_text(s: &str, start: &mut bool) -> String {
    let mut o = String::with_capacity(s.len());
    let mut spaces = 0usize;
    let release = |o: &mut String, n: &mut usize, start: &mut bool| {
        if *n == 0 {
            return;
        }
        // A single space is kept as is except at the start; the rest, with `text:s`.
        if *start {
            let _ = write!(o, "<text:s{}/>", if *n > 1 { format!(" text:c=\"{n}\"") } else { String::new() });
            *start = false;
        } else {
            o.push(' ');
            // One that follows, in the next run, would be taken as part of this one.
            *start = *n == 1;
            if *n > 1 {
                let _ = write!(o, "<text:s{}/>", if *n > 2 { format!(" text:c=\"{}\"", *n - 1) } else { String::new() });
            }
        }
        *n = 0;
    };
    for c in s.chars() {
        match c {
            ' ' => spaces += 1,
            '\t' => {
                release(&mut o, &mut spaces, start);
                o.push_str("<text:tab/>");
                *start = false;
            }
            '\n' | '\r' | '\u{b}' => {
                release(&mut o, &mut spaces, start);
                o.push_str("<text:line-break/>");
                *start = true;
            }
            c => {
                release(&mut o, &mut spaces, start);
                o.push_str(&xml_escape(&c.to_string()));
                *start = false;
            }
        }
    }
    release(&mut o, &mut spaces, start);
    o
}
/// Text that reads down or, as LibreOffice writes it, up.
fn vertical_text(upwards: bool) -> &'static str {
    if upwards { "<style:paragraph-properties loext:writing-mode=\"bt-lr\"/>" } else { "<style:paragraph-properties style:writing-mode=\"tb-rl\"/>" }
}

#[cfg(test)]
mod space_tests {
    use super::odf_text;

    #[test]
    fn spaces_between_runs() {
        // Each piece is a run of the same paragraph.
        let write = |v: &[&str]| {
            let mut start = true;
            v.iter().map(|s| odf_text(s, &mut start)).collect::<Vec<_>>().join("|")
        };
        assert_eq!(write(&[" a ", " b  ", "c "]), "<text:s/>a |<text:s/>b <text:s/>|c ");
        assert_eq!(write(&["a\t ", "b"]), "a<text:tab/> |b");
    }
}
