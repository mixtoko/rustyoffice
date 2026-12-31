//! PPTX to the model.
use ooxml::light_sort::LightSort as _;
use super::language::Lang;
use super::ppt_kept;
use super::model::*;
use super::Zip;
use ooxml::theme::picked::{from_dml, plain};
use ooxml::theme::Theme;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::rc::Rc;

pub mod in_text;

struct Rel {
    kind: String,
    target: String,
    external: bool,
}

struct Part {
    node: Node,
    rels: HashMap<String, Rel>,
}

/// A slide, its layout and its master, with the theme already mapped.
struct Layers {
    slide: Option<Rc<Part>>,
    layout: Option<Rc<Part>>,
    master: Option<Rc<Part>>,
    theme: Theme,
    /// Theme format lists (fills, lines, backgrounds).
    format: Option<Rc<Part>>,
}

struct Reader<'z, 'b> {
    z: &'z mut Zip<'b>,
    parts: HashMap<String, Option<Rc<Part>>>,
    p: Pres,
    default: Option<Node>,
    shapes: usize,
    charts: crate::chart::Budget,
    known_charts: ooxml::chart::modern::Known,
    objects: crate::objects::Objects,
    diagrams: ooxml::smartart::Budget,
    /// Exact hatch of the shape being read (`extras`), for its `pattFill`.
    hatch_actual: Option<String>,
    /// The fill of the group being read, for the shapes that take it (`a:grpFill`).
    group_fill: Option<Fill>,
    /// The box of that group.
    group_box: Rect,
    /// The part of each slide, for the links to them.
    slide_parts: Vec<String>,
    /// The `id` of each custom show, for the same.
    shows: Vec<Option<String>>,
    /// Table styles of the file.
    /// Size of the shape whose fill is being read.
    area: Option<Rect>,
    table_styles: Option<Rc<Part>>,
    /// Of a text document, where a chart that says nothing is white.
    of_text: bool,
}

pub fn read(z: &mut Zip) -> Result<Pres, String> {
    let mut l = Reader { z, parts: HashMap::new(), p: Pres::default(), default: None, shapes: 0, charts: crate::chart::Budget::of_office(), known_charts: Default::default(), objects: Default::default(), diagrams: Default::default(), hatch_actual: None, group_fill: None, group_box: Rect::default(), slide_parts: vec![], shows: vec![], table_styles: None, area: None, of_text: false };
    let primary = l.rels_path("").into_iter().find(|(_, r)| r.kind == "officeDocument").map(|(_, r)| r.target).ok_or("El archivo no es una presentación de PowerPoint.")?;
    let pres = l.part(&primary).ok_or("El archivo no es una presentación de PowerPoint.")?;
    if !pres.node.is("presentation") {
        return Err("El archivo no es una presentación de PowerPoint.".into());
    }
    let size = |k: &str, d: i64| pres.node.child("sldSz").and_then(|s| s.num::<i64>(k)).filter(|v| *v > 0).unwrap_or(d).clamp(914_400, 51_206_400);
    (l.p.width, l.p.height) = (size("cx", 12_192_000), size("cy", 6_858_000));
    l.default = pres.node.child("defaultTextStyle").cloned();
    l.p.layers = super::extras::read_layers(&pres.node);
    l.p.scale = super::extras::read_scale(&pres.node);
    l.p.margins = super::extras::read_margins(&pres.node);
    l.p.font_lines = super::extras::read_lines(&pres.node);
    l.p.greatest_gap = super::extras::read_gaps(&pres.node);
    l.p.from_odf = super::extras::was_odf(&pres.node);
    l.p.guides = super::guides::from_pptx(&pres.node);
    let tab = l.default.as_ref().and_then(|d| d.child("lvl1pPr")?.num::<Emu>("defTabSz")).filter(|t| super::tabs::DISTANCES.contains(t));
    l.p.tab = Some(tab.unwrap_or(super::tabs::OF_POWERPOINT));
    super::embedded::Fonts { list: l.p.fonts, told: l.p.fonts_told, .. } = super::embedded::from_pptx(&pres.node, l.z, |id| pres.rels.get(id).filter(|r| !r.external).map(|r| r.target.clone()));
    l.p.first = pres.node.num::<i64>("firstSlideNum").filter(|n| *n != 1 && (0..=9999).contains(n));
    let (core, app, own) = (l.z.read("docProps/core.xml"), l.z.read(crate::text::properties::APP), l.z.read(ooxml::custom::PART));
    l.p.about = crate::text::properties::Data::of_parts(core.as_deref(), app.as_deref(), own.as_deref());
    let (ids, sizes): (Vec<String>, Vec<_>) = pres.node.child("sldIdLst").into_iter().flat_map(|x| x.all_items("sldId")).filter_map(|s| Some((pres.rels.get(s.rel("id")?)?.target.clone(), super::page_sizes::from_pptx(s)))).take(5000).unzip();
    l.slide_parts = ids.clone();
    l.shows = pres.node.child("custShowLst").into_iter().flat_map(|l| l.all_items("custShow")).take(super::show::MAX_SHOWS).map(|c| c.attr("id").map(String::from)).collect();
    l.table_styles = l.of_kind(&pres, "tableStyles");
    // One ODP master for each layout in use, and one for each master without slides.
    let mut layouts: Vec<String> = vec![];
    let mut masters: Vec<String> = vec![];
    let mut repeats = ooxml::Repeats::default();
    let mut let_go = std::collections::HashSet::new();
    for d in &ids {
        let part = if repeats.too_many(d) { None } else { l.part(d) };
        let Some(s) = part else {
            l.p.warnings.insert("alguna diapositiva está dañada y sale vacía".into());
            l.p.slides.push(Slide { show_master_shapes: true, ..Default::default() });
            continue;
        };
        super::unsaid::slide(&s.node, &mut l.p.warnings);
        let layout = s.rels.values().find(|r| r.kind == "slideLayout").map(|r| r.target.clone()).unwrap_or_default();
        let master = match layouts.iter().position(|x| *x == layout) {
            Some(i) => i,
            None => {
                layouts.push(layout.clone());
                let c = l.layers(None, &layout);
                let master_def = l.master(&c, layouts.len());
                l.p.masters.push(master_def);
                masters.push(l.master_part(&layout).unwrap_or_default());
                layouts.len() - 1
            }
        };
        let c = l.layers(Some(s.clone()), &layout);
        let mut lam = l.slide(&c, master);
        let mut parts: Vec<String> = s.rels.values().filter(|r| r.kind == "comments" && !r.external).map(|r| r.target.clone()).collect();
        parts.light_sort();
        for d in parts {
            let who: Vec<_> = ["commentAuthors", "authors"].into_iter().filter_map(|k| l.of_kind(&pres, k)).flat_map(|a| super::comments::authors(&a.node)).collect();
            if let Some(c) = l.part(&d) {
                let v = super::comments::from_pptx(&c.node, &who);
                if v.iter().any(|c| c.answer) {
                    l.p.warnings.insert("otros programas verán las respuestas a los comentarios como comentarios sueltos, uno detrás de otro".into());
                }
                lam.comments.extend(v);
            }
        }
        l.p.slides.push(lam);
        // Nobody else looks at them, and all together they may be many times the file. One that is
        // read again is kept: thousands of slides could share it.
        for r in s.rels.values().filter(|r| matches!(r.kind.as_str(), "notesSlide" | "comments")).map(|r| &r.target).chain([d]) {
            if let_go.insert(r.clone()) {
                l.parts.remove(r);
            }
        }
    }
    let all: Vec<String> = pres.node.child("sldMasterIdLst").into_iter().flat_map(|x| x.all_items("sldMasterId")).filter_map(|s| pres.rels.get(s.rel("id")?)).map(|r| r.target.clone()).take(200).collect();
    // The one a presentation without slides or with damaged ones would get is made below.
    let some = !l.p.masters.is_empty();
    // With only a title slide, the next one has to be of another layout: it goes too, as LibreOffice
    // does with all of them. One that was an ODP is not given what nobody asked for.
    let content = |l: &mut Reader, d: &str| l.part(d).is_some_and(|p| p.node.attr("type") == Some("obj"));
    let lacks = !l.p.from_odf && all.len() == 1 && !layouts.iter().any(|d| content(&mut l, d));
    for m in all.into_iter().filter(|_| some) {
        if masters.contains(&m) && !lacks {
            continue;
        }
        // Its layout with a title and a text, as a page of LibreOffice has.
        let Some(part) = l.part(&m) else { continue };
        let own: Vec<String> = part.node.child("sldLayoutIdLst").into_iter().flat_map(|x| x.all_items("sldLayoutId")).filter_map(|s| part.rels.get(s.rel("id")?)).map(|r| r.target.clone()).take(100).collect();
        let plain = own.iter().find(|d| l.part(d).is_some_and(|p| p.node.attr("type") == Some("obj"))).or(own.first().filter(|_| !masters.contains(&m))).cloned();
        let Some(layout) = plain else { continue };
        let c = l.layers(None, &layout);
        let master_def = l.master(&c, l.p.masters.len() + 1);
        l.p.masters.push(master_def);
        layouts.push(layout);
        masters.push(m);
    }
    if l.unused_own(&layouts, &masters) {
        l.p.warnings.insert("los diseños propios que no usa ninguna diapositiva no se guardan en ODP".into());
    }
    super::unsaid::around(&pres.node, &mut l.p.warnings);
    let data: Vec<String> = pres.rels.values().filter(|r| r.kind == "customXml" && !r.external).map(|r| r.target.clone()).take(200).collect();
    if data.iter().any(|d| l.part(d).is_some_and(|p| ooxml::custom::has_data(&p.node))) {
        l.p.warnings.insert(super::unsaid::DATA.into());
    }
    for (k, d) in layouts.iter().chain(&masters).enumerate() {
        if !layouts[..k.min(layouts.len())].contains(d) && !masters[..k.saturating_sub(layouts.len())].contains(d) {
            if let Some(part) = l.part(d) {
                super::unsaid::around(&part.node, &mut l.p.warnings);
            }
        }
    }
    join_equal(&mut l.p, &mut layouts, &mut masters);
    l.name_masters(&layouts, &masters);
    if l.p.masters.is_empty() {
        l.p.masters.push(Master { name: ooxml::word("Predeterminado").into(), body: vec![Level::default(); 9], ..Default::default() });
    }
    let document = (l.p.width, l.p.height);
    for (s, size) in l.p.slides.iter_mut().zip(sizes) {
        s.size = size.filter(|t| *t != document);
    }
    if l.p.slides.is_empty() {
        l.p.slides.push(Slide { show_master_shapes: true, ..Default::default() });
    }
    let (named, empty) = sections(&pres.node);
    l.p.empty_sections = empty;
    for (s, name) in l.p.slides.iter_mut().zip(named) {
        s.section = name;
    }
    // Slide show settings, with the slides by their relationship ids as read above.
    let rids: Vec<String> = pres.node.child("sldIdLst").into_iter().flat_map(|x| x.all_items("sldId")).filter_map(|s| s.rel("id")).filter(|i| pres.rels.contains_key(*i)).map(String::from).take(5000).collect();
    let props = pres.rels.values().find(|r| r.kind == "presProps").map(|r| r.target.clone()).and_then(|d| l.part(&d));
    let view = l.of_kind(&pres, "viewProps");
    l.p.own = [ppt_kept::of(&ppt_kept::PRESENTATION, Some(&pres.node)), ppt_kept::of(&ppt_kept::PROPERTIES, props.as_ref().map(|p| &p.node)), ppt_kept::of(&ppt_kept::VIEW, view.as_ref().map(|p| &p.node))];
    l.p.show = super::show::from_pptx(&pres.node, &rids, props.as_ref().map(|p| &p.node));
    if ["notesMaster", "handoutMaster"].into_iter().filter_map(|kind| l.of_kind(&pres, kind)).any(|m| m.node.path(&["cSld", "spTree"]).is_some_and(drawn_over)) {
        l.p.warnings.insert("las formas dibujadas en los patrones de notas y de documentos se pierden".into());
    }
    let [notes, handout] = ["notesMaster", "handoutMaster"].map(|kind| l.of_kind(&pres, kind).map(|m| super::notes_master::from_pptx(&m.node, &pres.node)));
    if notes.is_some() || handout.is_some() {
        let notes = notes.unwrap_or_else(|| super::notes_master::from_pptx(&Default::default(), &pres.node));
        l.p.notes_master = Some(notes.with_handout(handout));
    }
    if super::object_styles::some_in(&pres.node) {
        let c = l.layers(None, layouts.first().map_or("", |x| x));
        l.p.object_styles = super::object_styles::from_pptx(&pres.node, |s| l.shape(s, &pres, &c, Step::default(), false));
    }
    super::language::settle(&mut l.p);
    Ok(l.p)
}

/// Layouts of a master that differ only in the placeholders they do without are one ODP master:
/// a slide says which ones it has.
fn join_equal(p: &mut Pres, layouts: &mut Vec<String>, masters: &mut Vec<String>) {
    // Each one is compared with those before it: thousands of layouts would take minutes.
    if !(2..=200).contains(&p.masters.len()) {
        return;
    }
    // The layouts of an ODP are made up: only one of them says how the subtitle is, and the rest cannot
    // make other masters.
    let from_odf = p.from_odf;
    let subtitle = |f: &Shape| f.placeholder.is_some_and(|m| m.class == Class::Subtitle);
    // The placeholders, by their kind, and the rest in their order.
    let look = |m: &Master| {
        let mut v: Vec<Shape> = m.shapes.iter().filter(|f| !from_odf || !subtitle(f)).map(|f| Shape { id: None, name: Default::default(), ..f.clone() }).collect();
        v.light_sort_by_key(|f| f.placeholder.map(|m| m.class as u8));
        Master { name: String::new(), shapes: v, subtitle: if from_odf { Level::default() } else { m.subtitle.clone() }, ..m.clone() }
    };
    let mut looks: Vec<Master> = p.masters.iter().map(look).collect();
    let mut k = 1;
    while k < looks.len().min(masters.len()) {
        let Some(j) = (0..k).find(|j| masters[*j] == masters[k] && looks[*j] == looks[k]) else {
            k += 1;
            continue;
        };
        looks.remove(k);
        let gone = p.masters.remove(k);
        let was = p.masters[j].subtitle.clone();
        if let Some(f) = gone.shapes.iter().find(|f| from_odf && subtitle(f)).filter(|_| !p.masters[j].shapes.iter().any(subtitle)) {
            p.masters[j].shapes.push(f.clone());
            p.masters[j].subtitle = gone.subtitle.clone();
        }
        // A subtitle pasted where there was none keeps the look it had there.
        for (at, was) in [(k, &gone.subtitle), (j, &was)] {
            let Some(more) = unlike(was, &p.masters[j].subtitle).filter(|_| from_odf) else { continue };
            for f in p.slides.iter_mut().filter(|s| s.master == at).flat_map(|s| &mut s.shapes).filter(|f| subtitle(f)) {
                for x in f.text.iter_mut().flat_map(|t| &mut t.paragraphs).filter(|x| x.level == 0) {
                    x.overlay(&more);
                    for r in &mut x.runs {
                        let (Run::Text(_, c) | Run::Field(_, _, c) | Run::Break(c) | Run::Equation(_, c)) = r;
                        c.overlay(&more.end);
                    }
                }
            }
        }
        layouts.remove(k);
        masters.remove(k);
        for s in &mut p.slides {
            s.master = if s.master == k { j } else { s.master - (s.master > k) as usize };
        }
    }
}

/// What a level says that another does not say the same, if there is something.
fn unlike(a: &Level, b: &Level) -> Option<Level> {
    let mut o = a.clone();
    // What it leaves to be as always has to be said, if the other one says it.
    o.overlay(&Level { align: Some(Align::Left), bullet: Some(Bullet::Nothing), margin_left: Some(0), indent: Some(0), ..Level::default() });
    macro_rules! same {
        ($a:expr, $b:expr, $($k:ident),*) => {$( if $a.$k == $b.$k { $a.$k = None; } )*};
    }
    same!(o, b, align, bullet, margin_left, indent, margin_right, line_spacing, before, after, rtl, tabs, tab, fills, own);
    same!(o.end, b.end, font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, link, lang, outline, shadow, asian, complex, more, own);
    o.runs.clear();
    (o != Level { level: o.level, ..Level::default() }).then_some(o)
}

/// The alternative text and the title of a shape or group, from its `cNvPr`.
fn labels(c: Option<&Node>, f: &mut Shape) {
    f.look.decorative = c.is_some_and(ooxml::decorative::of);
    f.description = c.and_then(|c| c.attr("descr")).filter(|d| !d.is_empty()).map(String::from);
    if let Some(t) = c.and_then(|c| c.attr("title")).filter(|t| !t.trim().is_empty()) {
        f.extras.push(("title".into(), t.to_string()));
    }
}

/// The letters without a colour of their own take that of the styles `own`, where it is not that of `master`.
fn own_colors(v: &mut [Shape], own: &Master, master: &Master) {
    for f in v {
        if let Kind::Group(g) = &mut f.kind {
            own_colors(g, own, master);
        }
        let of = |m: &Master, level: usize| match f.placeholder.map(|p| p.class) {
            Some(Class::Title | Class::CenteredTitle) => m.title.end.color,
            Some(Class::Subtitle) => m.subtitle.end.color,
            Some(Class::Body | Class::Object) => m.body.get(level)?.end.color,
            _ => m.other.end.color,
        };
        for p in f.text.iter_mut().flat_map(|t| &mut t.paragraphs) {
            let level = p.level as usize;
            let Some(c) = of(own, level).filter(|c| of(master, level) != Some(*c)) else { continue };
            let runs = p.runs.iter_mut().map(|(Run::Text(_, l) | Run::Field(_, _, l) | Run::Break(l) | Run::Equation(_, l))| l);
            for l in runs.chain([&mut p.end]).filter(|l| l.link.is_none()) {
                l.color.get_or_insert(c);
            }
        }
    }
}
/// How the theme calls its colours and its letters, if it is not as nearly all of them, and the fonts of the headings and of the text.
fn theme_names(c: &Layers) -> Option<[String; 4]> {
    let of = c.format.as_ref()?.node.child("themeElements")?;
    let [colors, letters] = ["clrScheme", "fontScheme"].map(|k| of.child(k).and_then(|n| n.attr("name")).unwrap_or("").chars().take(MAX_THEME_NAME).collect());
    Some([colors, letters, c.theme.major.clone(), c.theme.minor.clone()])
}
/// Theme with the colours in the order given by the master's colour map.
fn with_map(t: &Theme, m: Option<&Node>) -> Theme {
    let mut r = t.clone();
    if let Some(m) = m {
        for (i, k) in ["tx1", "bg1", "tx2", "bg2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"].iter().enumerate() {
            if let Some(c) = m.attr(k).and_then(|n| t.by_name(n)) {
                r.colors[i] = c;
            }
        }
    }
    r.unmapped = t.colors.first_chunk().copied();
    r
}

pub(crate) fn color(t: &Theme, n: &Node, ph: Option<u32>) -> Option<Color> {
    // The one a style is asked for, as it is.
    if let Some(p) = ph.filter(|_| n.child("schemeClr").is_some_and(|s| s.attr("val") == Some("phClr") && s.children.is_empty())) {
        return Some(Color::from_rgb(p));
    }
    // It keeps being one of the theme.
    t.color_alpha(n, ph.map(plain)).map(|(c, a)| Color { rgb: c | from_dml(n).unwrap_or(0), alpha: a as f32, auto: false })
}

/// An `a:gradFill`.
pub(crate) fn gradient(f: &Node, t: &Theme, ph: Option<u32>) -> Option<Gradient> {
    let mut stops: Vec<(f32, Color)> = f.child("gsLst").into_iter().flat_map(|l| l.all_items("gs")).take(50).filter_map(|g| Some(((g.num::<f32>("pos").unwrap_or(0.) / 100_000.).clamp(0., 1.), color(t, g, ph)?))).collect();
    stops.light_sort_by(|a, b| a.0.total_cmp(&b.0));
    if stops.is_empty() {
        return None;
    }
    let radial = f.child("path").is_some();
    let angle = num::<f32>(f.child("lin"), "ang").unwrap_or(0.) / 60_000.;
    let to = f.path(&["path", "fillToRect"]);
    let at = |a: &str, b: &str| {
        let v = |k| num::<f32>(to, k).unwrap_or(0.) / 100_000.;
        ((v(a) + 1. - v(b)) / 2.).clamp(0., 1.)
    };
    Some(Gradient { stops, angle, radial, square: f.child("path").and_then(|p| p.attr("path")).is_some_and(|p| p != "circle"), stays: false, center: if radial { (at("l", "r"), at("t", "b")) } else { (0.5, 0.5) } })
}

fn num<T: std::str::FromStr>(n: Option<&Node>, k: &str) -> Option<T> {
    n?.num(k)
}

/// Whether a page has shapes besides the places for its content.
fn drawn_over(tree: &Node) -> bool {
    tree.children.iter().any(|s| ["sp", "pic", "grpSp", "cxnSp", "graphicFrame"].iter().any(|k| s.is(k)) && placeholder_of(s).is_none())
}
fn placeholder_of(s: &Node) -> Option<(Class, Option<u32>, &str)> {
    let ph = s.children.iter().find(|h| h.name.starts_with("nv"))?.child("nvPr")?.child("ph")?;
    let t = ph.attr("type").unwrap_or("obj");
    let c = match t {
        "title" => Class::Title,
        "ctrTitle" => Class::CenteredTitle,
        "subTitle" => Class::Subtitle,
        "body" => Class::Body,
        "obj" => Class::Object,
        "dt" => Class::Date,
        "ftr" => Class::Footer,
        "sldNum" => Class::Number,
        "hdr" => Class::Header,
        "sldImg" => Class::SlideImage,
        "pic" | "clipArt" | "media" => Class::Image,
        "chart" | "dgm" | "orgChart" => Class::Chart,
        "tbl" => Class::Table,
        _ => Class::Object,
    };
    Some((c, ph.num("idx"), t))
}

/// The placeholder of a layout or a master from which its style for a kind of text comes.
fn first_body<'n>(tree: &'n Node, kind: &str) -> Option<&'n Node> {
    let shapes = tree.path(&["cSld", "spTree"])?;
    shapes.children.iter().find(|s| placeholder_of(s).is_some_and(|m| m.2 == kind || (kind == "body" && m.2 == "obj" && m.1 == Some(1))))
}

/// The layout or master placeholder that a slide placeholder inherits from.
fn inherited<'n>(tree: &'n Node, class: Class, idx: Option<u32>, kind: &str, master: bool) -> Option<&'n Node> {
    let shapes = tree.path(&["cSld", "spTree"])?;
    fn family(t: &str) -> &str {
        match t {
        "ctrTitle" | "title" => "title",
        "dt" | "ftr" | "sldNum" | "hdr" => t,
        _ => "body",
        }
    }
    let mut candidates = shapes.children.iter().filter(|s| placeholder_of(s).is_some());
    if master {
        return candidates.find(|s| placeholder_of(s).is_some_and(|m| family(m.2) == family(kind)));
    }
    let v: Vec<&Node> = candidates.by_ref().collect();
    if let Some(i) = idx {
        if let Some(s) = v.iter().find(|s| placeholder_of(s).is_some_and(|m| m.1 == Some(i) && (m.0 == class || i != 0))) {
            return Some(s);
        }
    }
    v.into_iter().find(|s| placeholder_of(s).is_some_and(|m| m.2 == kind || family(m.2) == "title" && family(kind) == "title"))
}

/// A gradient that does not turn with its shape, though it is mirrored with it, as one that does.
fn still(n: &Node, f: &mut Fill, b: &Rect) {
    let stays = n.child("gradFill").and_then(|g| g.attr("rotWithShape")).is_some_and(|v| matches!(v, "0" | "false"));
    if let (true, Fill::Gradient(g)) = (stays, f) {
        *g = Gradient { stays: true, ..g.on_page(&Rect { rot: 0., ..*b }).in_shape(b) };
    }
}

impl<'z, 'b> Reader<'z, 'b> {
    fn rels_path(&mut self, part: &str) -> HashMap<String, Rel> {
        let (dir, base) = part.rsplit_once('/').unwrap_or(("", part));
        let r = if dir.is_empty() { format!("_rels/{base}.rels") } else { format!("{dir}/_rels/{base}.rels") };
        let Some(n) = self.z.read(&r).and_then(|b| Node::read(&b).ok()) else { return HashMap::new() };
        n.all_items("Relationship")
            .filter_map(|x| {
                let external = x.attr("TargetMode") == Some("External");
                let d = x.attr("Target")?;
                Some((x.attr("Id")?.to_string(), Rel { kind: x.attr("Type")?.rsplit('/').next()?.to_string(), target: if external { d.into() } else { ooxml::resolve(dir, d) }, external }))
            })
            .collect()
    }

    fn part(&mut self, n: &str) -> Option<Rc<Part>> {
        if let Some(p) = self.parts.get(n) {
            return p.clone();
        }
        let r = self.z.read(n).and_then(|b| Node::read(&b).ok()).map(|mut node| {
            let rels = self.rels_path(n);
            let z = std::cell::RefCell::new(&mut *self.z);
            super::pictures::name_bullets(&mut node, &|id| {
                let r = rels.get(id)?;
                if r.external { z.borrow_mut().outside(crate::outside::of_ooxml(&r.target), "png") } else { Some(r.target.clone()) }
            });
            Rc::new(Part { node, rels })
        });
        self.parts.insert(n.into(), r.clone());
        r
    }

    /// Whether some layout that somebody made is of no slide: an ODP has no place for it.
    fn unused_own(&mut self, layouts: &[String], masters: &[String]) -> bool {
        let used: std::collections::HashSet<&String> = layouts.iter().collect();
        let mut all = std::collections::BTreeSet::new();
        for m in masters.iter().collect::<std::collections::BTreeSet<_>>() {
            let Some(p) = self.part(m) else { continue };
            all.extend(p.rels.values().filter(|r| r.kind == "slideLayout" && !r.external && !used.contains(&r.target)).map(|r| r.target.clone()));
        }
        all.into_iter().take(200).any(|d| self.part(&d).is_some_and(|p| matches!(p.node.attr("userDrawn"), Some("1" | "true"))))
    }

    fn of_kind(&mut self, p: &Part, kind: &str) -> Option<Rc<Part>> {
        let d = p.rels.values().find(|r| r.kind == kind)?.target.clone();
        self.part(&d)
    }

    fn layers(&mut self, slide: Option<Rc<Part>>, layout: &str) -> Layers {
        let layout = self.part(layout);
        let master = layout.as_ref().and_then(|d| self.of_kind(d, "slideMaster"));
        let format = master.as_ref().and_then(|p| self.of_kind(p, "theme"));
        let base = format.as_ref().map(|t| Theme::read(&t.node)).unwrap_or_default();
        let own = |n: Option<&Rc<Part>>| n.and_then(|n| n.node.path(&["clrMapOvr", "overrideClrMapping"])).cloned();
        let mapping = own(slide.as_ref()).or_else(|| own(layout.as_ref())).or_else(|| master.as_ref().and_then(|p| p.node.child("clrMap")).cloned());
        Layers { theme: with_map(&base, mapping.as_ref()), slide, layout, master, format }
    }

    fn middle(&mut self, rels: &HashMap<String, Rel>, id: &str) -> Option<usize> {
        let r = rels.get(id)?;
        if r.external {
            let ext = if r.kind == "image" { "png" } else { super::media::kind_of(&r.target, r.kind != "audio") };
            return self.z.outside(crate::outside::of_ooxml(&r.target), ext).map(|n| self.p.middle(&n));
        }
        if !self.z.exists(&r.target) {
            return None;
        }
        Some(self.p.middle(&r.target))
    }

    /// The picture of an `a:blip`, or that of another relationship of it, as it is without its
    /// transparent colour.
    fn blip(&mut self, rels: &HashMap<String, Rel>, blip: &Node, id: &str) -> Option<usize> {
        let r = rels.get(id).filter(|r| !r.external);
        crate::outside::both(blip.rel("embed"), blip.rel("link"));
        match ooxml::picture::Look::of(blip).clear.and_then(|c| self.z.cleared(&r?.target, c)) {
            Some(n) => Some(self.p.middle(&n)),
            None => self.middle(rels, id),
        }
    }

    fn sound(&mut self, rels: &HashMap<String, Rel>, id: &str, name: &str) -> Option<usize> {
        let k = self.middle(rels, id)?;
        self.p.media[k].name.get_or_insert_with(|| name.to_string());
        Some(k)
    }

    fn fill(&mut self, n: &Node, c: &Layers, rels: &HashMap<String, Rel>, ph: Option<u32>) -> Option<Fill> {
        let f = n.children.iter().find(|h| matches!(&*h.name, "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill"))?;
        Some(match &*f.name {
            "noFill" => Fill::Nothing,
            // That of the group it is in; LibreOffice gives it to each shape too.
            "grpFill" => self.group_fill.clone().unwrap_or(Fill::Nothing),
            "solidFill" => Fill::Solid(color(&c.theme, f, ph)?),
            "gradFill" => {
                Fill::Gradient(gradient(f, &c.theme, ph)?)
            }
            "blipFill" => {
                let mut m = f.child("blip").and_then(|b| self.blip(rels, b, ooxml::outside::named(b)?))?;
                let clip = ooxml::picture::crop_of(f);
                if clip != [0.; 4] {
                    let whole = self.p.media[m].origin.clone();
                    match self.z.cut(&whole, clip) {
                        Some(n) => m = self.p.middle(&n),
                        None => _ = self.p.warnings.insert("alguna imagen recortada que rellena una forma se ve entera".into()),
                    }
                }
                let tile = f.child("tile").map(|t| {
                    let own = self.z.natural_size(&self.p.media[m].origin.clone());
                    super::pictures::from_pptx(t, own)
                });
                let tile = tile.or_else(|| super::pictures::once(f.path(&["stretch", "fillRect"])?, self.area.map(|b| if matches!(f.attr("rotWithShape"), Some("0" | "false")) { super::pictures::around(&b) } else { [b.w, b.h] })?));
                let alpha = f.path(&["blip", "alphaModFix"]).and_then(|a| a.num::<f32>("amt")).map_or(1., |a| (a / 100_000.).clamp(0., 1.));
                Fill::Image { middle: m, tile, alpha }
            }
            "pattFill" => {
                let fg = f.child("fgClr").and_then(|x| color(&c.theme, x, ph)).unwrap_or(Color::from_rgb(0));
                let bg = f.child("bgClr").and_then(|x| color(&c.theme, x, ph)).filter(|c| c.alpha > 0.);
                let exact = self.hatch_actual.take();
                match super::hatch::from_pattern(f.attr("prst").unwrap_or(""), fg, bg, exact.as_deref()) {
                    Some(h) => Fill::Trama(h),
                    None => match self.z.pattern(f.attr("prst").unwrap_or(""), plain(fg.rgb), bg.map(|c| plain(c.rgb))) {
                        Some(name) => {
                            let own = self.z.natural_size(&name);
                            let tile = Node::read(render::pattern::TILE.as_bytes()).ok().map(|t| super::pictures::from_pptx(&t, own));
                            Fill::Image { middle: self.p.middle(&name), tile, alpha: fg.alpha }
                        }
                        None => {
                            self.p.warnings.insert("las tramas de relleno se ven como color liso".into());
                            Fill::Solid(fg)
                        }
                    },
                }
            }
            _ => return None,
        })
    }

    fn line(&self, ln: &Node, c: &Layers, ph: Option<u32>) -> Option<Line> {
        if ln.child("noFill").is_some() {
            return Some(Line::default());
        }
        let col = ln.child("solidFill").and_then(|f| color(&c.theme, f, ph)).or_else(|| ln.path(&["gradFill", "gsLst", "gs"]).and_then(|g| color(&c.theme, g, ph)));
        let dash = ooxml::dash::own(ln).map(|(a, b)| DashStyle::Own(a, b)).or_else(|| ooxml::dash::of(ln).map(dash_called)).unwrap_or_default();
        let size = |k: &str| {
            let one = |a: &str| match ln.child(k).and_then(|e| e.attr(a)) {
                Some("sm") => -1,
                Some("lg") => 1,
                _ => 0,
            };
            [one("w"), one("len")]
        };
        let (cap, join) = finish(ln);
        let arrowhead = |k: &str| {
            Some(match ln.child(k)?.attr("type")? {
                "triangle" => ArrowHead::Triangle,
                "arrow" => ArrowHead::Arrow,
                "stealth" => ArrowHead::Stealth,
                "oval" => ArrowHead::Oval,
                "diamond" => ArrowHead::Diamond,
                _ => return None,
            })
        };
        if col.is_none() && ln.attr("w").is_none() && arrowhead("headEnd").is_none() && arrowhead("tailEnd").is_none() && ln.child("prstDash").or(ln.child("custDash")).is_none() {
            return None;
        }
        Some(Line { color: Some(col.unwrap_or(Color::from_rgb(0))), width: ln.num::<i64>("w").unwrap_or(9525).clamp(0, 20_116_800), dash, begin: arrowhead("headEnd"), end: arrowhead("tailEnd"), heads: [size("headEnd"), size("tailEnd")], cap, join, double: ln.attr("cmpd") == Some("dbl") })
    }

    /// Theme fill or line by its index (`fillRef`, `lnRef`, `bgRef`).
    fn from_theme(&mut self, c: &Layers, list: &str, i: usize) -> Option<Node> {
        c.format.as_ref()?.node.find("fmtScheme")?.child(list)?.children.get(i).cloned()
    }

    fn background(&mut self, part: &Part, c: &Layers) -> Option<Fill> {
        let b = part.node.path(&["cSld", "bg"])?;
        if let Some(pr) = b.child("bgPr") {
            self.hatch_actual = super::extras::cell_hatch(pr);
            self.area = Some(Rect { w: self.p.width, h: self.p.height, ..Default::default() });
            let f = self.fill(pr, c, &part.rels, None);
            (self.hatch_actual, self.area) = (None, None);
            return f;
        }
        let r = b.child("bgRef")?;
        let ph = color(&c.theme, r, None).map(|x| x.rgb);
        let i = r.num::<usize>("idx").unwrap_or(0);
        let n = if i > 1000 { self.from_theme(c, "bgFillStyleLst", i - 1001) } else if i > 0 { self.from_theme(c, "fillStyleLst", i - 1) } else { None };
        let theme_rels = c.format.as_ref().map(|f| f.rels.iter().map(|(k, v)| (k.clone(), Rel { kind: v.kind.clone(), target: v.target.clone(), external: v.external })).collect()).unwrap_or_default();
        match n {
            Some(n) => {
                let wrapped = wrap(n);
                self.fill(&wrapped, c, &theme_rels, ph).or(ph.map(|c| Fill::Solid(Color::from_rgb(c))))
            }
            None => ph.map(|c| Fill::Solid(Color::from_rgb(c))),
        }
    }

    fn master_part(&mut self, layout: &str) -> Option<String> {
        self.part(layout)?.rels.values().find(|r| r.kind == "slideMaster").map(|r| r.target.clone())
    }
    /// Each ODP master is called as its master in the file, or as its layout when several of
    /// the same master are used; never two the same. In one that was an ODP, the first keeps its name.
    fn name_masters(&mut self, layouts: &[String], masters: &[String]) {
        let mut used: Vec<String> = vec![];
        for (k, (layout, master)) in layouts.iter().zip(masters).enumerate() {
            let mut name = |d: &str| self.part(d).and_then(|p| p.node.child("cSld")?.attr("name").map(|n| n.trim().to_string())).filter(|n| !n.is_empty());
            let (m, l) = (name(master), name(layout));
            let alone = masters.iter().filter(|x| *x == master).count() == 1 || self.p.from_odf && !masters[..k].contains(master);
            let base = match (m, l) {
                (Some(m), None) => m,
                (Some(m), _) if alone => m,
                (Some(m), Some(l)) => format!("{m} - {l}"),
                (None, Some(l)) => l,
                (None, None) => ooxml::numbered("Patrón", k + 1),
            };
            let mut n = base.clone();
            let mut j = 2;
            while used.contains(&n) {
                n = format!("{base} {j}");
                j += 1;
            }
            used.push(n.clone());
            if let Some(m) = self.p.masters.get_mut(k) {
                m.name = n;
            }
        }
    }

    fn master(&mut self, c: &Layers, n: usize) -> Master {
        if self.p.new_shapes.is_none() {
            let d = c.format.as_ref().and_then(|f| f.node.path(&["objectDefaults", "spDef", "spPr"]).cloned());
            self.p.new_shapes = d.and_then(|d| super::new_shapes::NewShapes::from_pptx(self.fill(&d, c, &Default::default(), None), d.child("ln").and_then(|l| self.line(l, c, None))));
        }
        let name = c.layout.as_ref().and_then(|d| d.node.child("cSld")?.attr("name")).filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| ooxml::numbered("Patrón", n));
        let mut master_def = Master { name: format!("{name} {n}"), colors: c.format.as_ref().map(|_| c.theme.colors), theme: theme_names(c), own: [&c.master, &c.layout].into_iter().find_map(|m| ppt_kept::of(&ppt_kept::MASTER, m.as_ref().map(|m| &m.node))), ..Default::default() };
        let layers: Vec<Rc<Part>> = [c.layout.clone(), c.master.clone()].into_iter().flatten().collect();
        master_def.background = layers.iter().find_map(|p| p.node.path(&["cSld", "bg"]).map(|_| p.clone())).and_then(|p| self.background(&p, c));
        let ve = |n: &Node| !matches!(n.attr("showMasterSp"), Some("0" | "false"));
        let show_master_shapes = c.layout.as_ref().is_none_or(|d| ve(&d.node));
        // Loose shapes of the master and the layout, and the placeholders with their positions.
        let mut shapes = vec![];
        for (layer, allowed) in [(c.master.clone(), show_master_shapes), (c.layout.clone(), true)] {
            let Some(layer) = layer.filter(|_| allowed) else { continue };
            if let Some(a) = layer.node.path(&["cSld", "spTree"]) {
                let only = Layers { slide: Some(layer.clone()), layout: if Rc::ptr_eq(&layer, c.layout.as_ref().unwrap_or(&layer)) && c.layout.is_some() { c.layout.clone() } else { None }, master: c.master.clone(), theme: c.theme.clone(), format: c.format.clone() };
                self.tree(a, &layer, &only, &mut shapes, Step::default(), 0, true);
            }
        }
        if self.p.from_odf {
            let of = |v: &[Shape], c: &[Class]| v.iter().position(|f| f.placeholder.is_some_and(|m| c.contains(&m.class)));
            let last = |v: &[Shape], c: &[Class]| v.iter().rposition(|f| f.placeholder.is_some_and(|m| c.contains(&m.class)));
            const TITLE: [Class; 2] = [Class::Title, Class::CenteredTitle];
            if let (Some(a), Some(b)) = (of(&shapes, &TITLE), last(&shapes, &TITLE)) {
                let place = |k: Option<usize>| k.map(|k| shapes[k].bbox);
                if a != b && super::write_pptx::placed_by_us(shapes[b].bbox, shapes[a].bbox, place(last(&shapes, &[Class::Subtitle])), place(last(&shapes, &[Class::Body, Class::Object])), &self.p) {
                    shapes[b].bbox = shapes[a].bbox;
                }
            }
        }
        // One placeholder per type: the layout's wins over the master's.
        let mut seen: Vec<Class> = vec![];
        for f in shapes.into_iter().rev() {
            match f.placeholder {
                Some(m) => {
                    let k = if m.class == Class::CenteredTitle { Class::Title } else if m.class == Class::Object { Class::Body } else { m.class };
                    if seen.contains(&k) {
                        continue;
                    }
                    seen.push(k);
                    let mut f = f;
                    f.placeholder = Some(Bookmark { class: k, idx: None });
                    f.empty = !matches!(k, Class::Date | Class::Footer | Class::Number);
                    if let Some(t) = &mut f.text {
                        // As with the styles below: other programs do not know the font of PowerPoint.
                        super::table_style::each_letter(t, |l| _ = l.font.get_or_insert_with(|| c.theme.minor.clone()));
                    }
                    if f.empty {
                        f.text.iter_mut().for_each(|t| t.paragraphs.clear());
                    }
                    master_def.shapes.insert(0, f);
                }
                None => master_def.shapes.insert(0, f),
            }
        }
        self.text_levels(c, &mut master_def);
        master_def
    }

    /// Text styles: the master's ones, with what its placeholders and the layout's change.
    fn text_levels(&mut self, c: &Layers, master_def: &mut Master) {
        let styles = c.master.as_ref().and_then(|p| p.node.child("txStyles")).cloned();
        let lst = |p: Option<&Rc<Part>>, kind: &str| -> Option<Node> {
            first_body(&p?.node, kind)?.path(&["txBody", "lstStyle"]).cloned()
        };
        let levels = |style: Option<&Node>, extra: &[Option<Node>], i: usize, c: &Layers, yo: &mut Self| -> Level {
            let k = format!("lvl{}pPr", i + 1);
            let mut n = Level::default();
            // Most specific first: layout, master placeholder and master styles.
            for x in extra.iter().rev().flatten().chain(style) {
                if let Some(p) = x.child(&k) {
                    let q = Paragraph { own: ppt_kept::of_paragraph(Some(p)), ..yo.ppr(p, c) };
                    let l = yo.letter_own(p.child("defRPr"), c);
                    n.overlay(&q);
                    n.end.overlay(&l);
                }
            }
            n
        };
        let title_type = if c.layout.as_ref().is_some_and(|d| d.node.attr("type") == Some("title")) { "ctrTitle" } else { "title" };
        let ts = styles.as_ref().and_then(|e| e.child("titleStyle"));
        let bs = styles.as_ref().and_then(|e| e.child("bodyStyle"));
        let os = styles.as_ref().and_then(|e| e.child("otherStyle"));
        let ext_t = [lst(c.master.as_ref(), "title"), lst(c.layout.as_ref(), title_type)];
        master_def.title = levels(ts, &ext_t, 0, c, self);
        let ext_b = [lst(c.master.as_ref(), "body"), lst(c.layout.as_ref(), "body")];
        master_def.body = (0..9).map(|i| levels(bs, &ext_b, i, c, self)).collect();
        let ext_s = [lst(c.master.as_ref(), "body"), lst(c.layout.as_ref(), "subTitle")];
        master_def.subtitle = levels(bs, &ext_s, 0, c, self);
        let def = self.default.clone();
        master_def.other = levels(def.as_ref(), &[os.cloned()], 0, c, self);
        // What nobody says is that of PowerPoint, which other programs do not know.
        let master = master_def;
        for n in [&mut master.title, &mut master.subtitle, &mut master.other].into_iter().chain(&mut master.body) {
            n.end.font.get_or_insert_with(|| c.theme.minor.clone());
            n.tab = Some(n.tab.unwrap_or(super::tabs::OF_POWERPOINT)).filter(|t| Some(*t) != self.p.tab);
            n.end.size.get_or_insert(18.);
            if n.end.color.is_none() {
                n.end.color = c.theme.by_name("tx1").map(|rgb| Color { auto: self.p.from_odf && rgb == 0, ..Color::from_rgb(rgb) });
            }
        }
    }

    fn slide(&mut self, c: &Layers, master: usize) -> Slide {
        let Some(s) = c.slide.clone() else { return Slide::default() };
        let mut l = Slide { master, show_master_shapes: !matches!(s.node.attr("showMasterSp"), Some("0" | "false")), hidden: matches!(s.node.attr("show"), Some("0" | "false")), own: ppt_kept::of(&ppt_kept::SLIDE, Some(&s.node)), ..Default::default() };
        l.name = s.node.child("cSld").and_then(|c| c.attr("name")).filter(|n| !n.is_empty()).map(String::from);
        if s.node.path(&["cSld", "bg"]).is_some() {
            l.background = self.background(&s, c);
        }
        if let Some(a) = s.node.path(&["cSld", "spTree"]) {
            self.tree(a, &s, c, &mut l.shapes, Step::default(), 0, false);
            super::glue::from_sites(&mut l.shapes);
        }
        let master_def = self.p.masters.get(master).cloned().unwrap_or_default();
        // With other colours than its master (white letters over a dark background), it says those that it inherits.
        if s.node.path(&["clrMapOvr", "overrideClrMapping"]).is_some() {
            let mut own = Master::default();
            self.text_levels(c, &mut own);
            own_colors(&mut l.shapes, &own, &master_def);
        }
        for f in &mut l.shapes {
            super::model::shrink(f, &master_def);
        }
        // One with a length of its own has an alternative for the programs that only know three.
        let two = s.node.all_items("AlternateContent").map(|a| ["Choice", "Fallback"].map(|k| a.child(k).and_then(|f| f.child("transition")))).find(|v| v.iter().any(Option::is_some));
        let morph = two.and_then(|v| v[0]).filter(|t| t.child("morph").is_some());
        if let Some(t) = s.node.child("transition").or(morph).or_else(|| two.and_then(|v| v[1].or(v[0]))) {
            let t_node = t;
            l.transition = transition(t);
            let smil = later_transition(two.and_then(|v| v[0]).unwrap_or(t));
            let fancy = smil.is_none() && t.children.iter().chain(two.and_then(|v| v[0]).into_iter().flat_map(|t| &t.children)).any(|e| !known_transition(&e.name));
            if let Some(t) = &mut l.transition {
                t.smil = kept_transition(two.and_then(|v| v[1]).unwrap_or(t_node), t).or(smil);
            }
            if fancy {
                self.p.warnings.insert("algunas transiciones se cambian por un fundido".into());
            }
            let dur = two.and_then(|v| v[0]).and_then(|t| t.num::<u32>("dur"));
            let snd = [Some(t), two.and_then(|v| v[0])].into_iter().flatten().find_map(|t| t.child("sndAc")?.child("stSnd")?.child("snd"));
            if let Some((snd, k)) = snd.and_then(|e| Some((e, self.sound(&s.rels, e.rel("embed")?, e.attr("name").unwrap_or_default())?))) {
                let to = l.transition.get_or_insert_with(Default::default);
                to.sound = Some((k, snd.attr("name").unwrap_or_default().to_string()));
                to.sound_loops = t.path(&["sndAc", "stSnd"]).and_then(|s| s.attr("loop")).is_some_and(|v| matches!(v, "1" | "true"));
            }
            if [Some(t), two.and_then(|v| v[0])].into_iter().flatten().any(|t| t.path(&["sndAc", "endSnd"]).is_some()) {
                l.transition.get_or_insert_with(Default::default).sound_ends = true;
            }
            if let (Some(t), Some(d)) = (&mut l.transition, dur) {
                t.dur_ms = Some(d);
            }
        }
        let clicks = super::media::clicks(&s.node);
        if !clicks.is_empty() {
            l.transition.get_or_insert_with(Default::default).clicks = clicks;
        }
        let (animaciones, approx) = super::animations::from_pptx(&s.node, &mut Effects { r: self, rels: &s.rels, theme: &c.theme });
        l.animations = animaciones;
        super::media::set_plays(&mut l.shapes, &super::media::plays(&s.node));
        if approx {
            self.p.warnings.insert("algunas animaciones se cambian por la más parecida".into());
        }
        if s.node.path(&["cSld", "controls"]).is_some_and(|l| !l.children.is_empty()) {
            self.p.warnings.insert("los controles ActiveX de las diapositivas se pierden".into());
        }
        if let Some(n) = self.of_kind(&s, "notesSlide") {
            let cn = Layers { slide: Some(n.clone()), layout: None, master: None, theme: c.theme.clone(), format: c.format.clone() };
            if let Some(a) = n.node.path(&["cSld", "spTree"]) {
                if drawn_over(a) {
                    self.p.warnings.insert("las formas dibujadas en las páginas de notas se pierden".into());
                }
                for sp in a.all_items("sp").filter(|sp| placeholder_of(sp).is_some_and(|m| m.2 == "body")) {
                    if let Some(tx) = sp.child("txBody") {
                        let b = self.body(tx, &cn, None, false, None, &[]);
                        l.notes.extend(b.paragraphs);
                    }
                }
            }
        }
        l
    }

    #[allow(clippy::too_many_arguments)]
    fn tree(&mut self, a: &Node, part: &Part, c: &Layers, o: &mut Vec<Shape>, step: Step, depth: usize, from_master: bool) {
        if depth > 30 {
            return;
        }
        for s in &a.children {
            if self.shapes > 200_000 {
                self.p.warnings.insert("hay demasiadas formas".into());
                return;
            }
            self.shapes += 1;
            match &*s.name {
                "sp" | "cxnSp" | "pic" => {
                    if let Some(f) = self.shape(s, part, c, step, from_master) {
                        o.push(f);
                    }
                }
                "graphicFrame" => {
                    if let Some(f) = self.frame(s, part, c, step, depth) {
                        o.push(f);
                    }
                }
                "grpSp" => {
                    let empty = Node::default();
                    let x = s.path(&["grpSpPr", "xfrm"]).unwrap_or(&empty);
                    let n = |k: &str, h: &str| num::<f64>(x.child(k), h).unwrap_or(0.);
                    let (ox, oy, ew, eh) = (n("off", "x"), n("off", "y"), n("ext", "cx"), n("ext", "cy"));
                    let (cx, cy, cw, ch) = (n("chOff", "x"), n("chOff", "y"), n("chExt", "cx"), n("chExt", "cy"));
                    let (sx, sy) = (if cw > 0. { ew / cw } else { 1. }, if ch > 0. { eh / ch } else { 1. });
                    let interior = Step { sx: sx * step.sx, sy: sy * step.sy, dx: step.dx + step.sx * (ox - cx * sx), dy: step.dy + step.sy * (oy - cy * sy) };
                    let mut children = vec![];
                    let fill = s.child("grpSpPr").and_then(|p| self.fill(p, c, &part.rels, None));
                    let place = |v: f64, k: f64, d: f64| super::read_odp::emu(v * k + d);
                    let all = Rect { x: place(ox, step.sx, step.dx), y: place(oy, step.sy, step.dy), w: place(ew, step.sx, 0.), h: place(eh, step.sy, 0.), ..bbox(x) };
                    // Its fill may be that of the group it is in.
                    let own = s.path(&["grpSpPr", "grpFill"]).is_none();
                    let outer = (std::mem::replace(&mut self.group_fill, fill), self.group_box);
                    if own {
                        self.group_box = all;
                    }
                    self.tree(s, part, c, &mut children, interior, depth + 1, from_master);
                    (self.group_fill, self.group_box) = outer;
                    if children.is_empty() {
                        continue;
                    }
                    super::groups::turn(&mut children, &all);
                    if super::groups::any(&children, &|f| f.bbox.rot != 0. && matches!(f.kind, Kind::Table(_))) {
                        self.p.warnings.insert(super::UPRIGHT.into());
                    }
                    let mut f = Shape::fresh(Kind::Group(vec![]));
                    f.name = s.path(&["nvGrpSpPr", "cNvPr"]).and_then(|n| n.attr("name")).unwrap_or("").into();
                    f.id = s.path(&["nvGrpSpPr", "cNvPr"]).and_then(|n| n.num::<u32>("id"));
                    labels(s.path(&["nvGrpSpPr", "cNvPr"]), &mut f);
                    f.look.held = s.child("nvGrpSpPr").map(super::look::locks_of).unwrap_or_default();
                    f.look.ratio = s.child("nvGrpSpPr").is_some_and(super::look::ratio_of).then_some(true);
                    f.hidden = is_hidden(s.path(&["nvGrpSpPr", "cNvPr"]));
                    f.click = s.path(&["nvGrpSpPr", "cNvPr", "hlinkClick"]).and_then(|h| self.link(&part.rels, h));
                    self.keep(s, part, &mut f);
                    f.bbox = super::read_odp::box_of(&children);
                    f.kind = Kind::Group(children);
                    o.push(f);
                }
                "AlternateContent" => {
                    // The picture that stands for a zoom has the link of the slide, at most.
                    if s.child("Choice").and_then(|c| c.child("graphicFrame")?.path(&["graphic", "graphicData"])?.attr("uri")).is_some_and(|u| u.starts_with("http://schemas.microsoft.com/office/powerpoint/2016/") && u.ends_with("zoom")) {
                        self.p.warnings.insert("los zooms se guardan como imágenes con enlace: al presentar no se acercan ni vuelven".into());
                    }
                    let choice = s.child("Choice").filter(|_| s.child("Fallback").is_some());
                    if choice.is_some_and(|c| c.child("contentPart").is_some() || c.child("graphicFrame").and_then(|f| f.path(&["graphic", "graphicData", "model3d"])).is_some()) {
                        self.p.warnings.insert("la tinta y los modelos 3D se guardan como imágenes: ya no se pueden borrar los trazos ni girar el modelo".into());
                    }
                    // In place of a chart of Office 2016 there is only a picture, or a text.
                    let mut modern = |c: &Node| {
                        let g = c.child("graphicFrame").and_then(|f| f.path(&["graphic", "graphicData", "chart"]));
                        let r = g.and_then(|g| part.rels.get(g.rel("id")?)).filter(|r| !r.external);
                        r.is_some_and(|r| self.known_charts.shows(&r.target, || self.z.read(&r.target)))
                    };
                    if let Some(x) = s.child("Choice").filter(|c| modern(c) || ooxml::math_run::inside_node(c)).or(s.child("Fallback")).or(s.child("Choice")) {
                        self.tree(x, part, c, o, step, depth + 1, from_master);
                    }
                }
                "contentPart" => {
                    self.p.warnings.insert("la tinta dibujada a mano no se convierte".into());
                }
                _ => {}
            }
        }
    }

    fn shape(&mut self, s: &Node, part: &Part, c: &Layers, step: Step, _from_master: bool) -> Option<Shape> {
        let mut f = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
        let nv = s.children.iter().find(|h| h.name.starts_with("nv"))?;
        let cnv = nv.child("cNvPr");
        f.hidden = is_hidden(cnv);
        f.name = cnv.and_then(|c| c.attr("name")).unwrap_or("").into();
        f.id = cnv.and_then(|c| c.num::<u32>("id"));
        f.extras = super::extras::read_shape(nv);
        labels(cnv, &mut f);
        f.look = super::look::from_pptx(s, nv, &c.theme);
        self.keep(s, part, &mut f);
        if super::look::loses(s) || s.path(&["blipFill", "blip"]).is_some_and(|b| b.child("duotone").is_some()) {
            self.p.warnings.insert(if self.of_text { super::EFFECTS } else { super::KEPT_EFFECTS }.into());
        }
        if f.look.outline.is_none() && s.is("pic") && s.path(&["spPr", "custGeom"]).is_some() {
            let kept = super::extras::get(&f.extras, super::extras::OWN).is_some_and(|o| o.contains("<a:custGeom"));
            self.p.warnings.insert(if kept { super::SHAPED_PICTURE } else { super::FREE_PICTURE }.into());
        }
        f.click = cnv.and_then(|n| n.child("hlinkClick")).and_then(|h| self.link(&part.rels, h));
        self.hatch_actual = super::extras::get(&f.extras, "hatch").map(String::from);
        if s.is("cxnSp") {
            // Ends glued to other shapes: `a:stCxn` and `a:endCxn` (shape id and point).
            let c = nv.child("cNvCxnSpPr");
            let side = |k: &str| c.and_then(|c| c.child(k)).and_then(|e| Some((e.num::<u32>("id")?, e.num::<u32>("idx").unwrap_or(0))));
            let e = Link { begin: side("stCxn"), end: side("endCxn") };
            if e.begin.is_some() || e.end.is_some() {
                f.link = Some(e);
            }
        }
        // A connector with a label is a shape that says it there.
        if let Some(k) = f.extras.iter().position(|e| e.0 == "ends") {
            let v = f.extras.remove(k).1;
            let mut v = v.split(',').map(|e| e.split_once(':').and_then(|(id, k)| Some((id.parse().ok()?, k.parse::<u32>().ok()? % 4))));
            let e = Link { begin: v.next().flatten(), end: v.next().flatten() };
            if s.is("sp") && (e.begin.is_some() || e.end.is_some()) {
                f.link = Some(e);
            }
        }
        let ph = placeholder_of(s);
        // What is inherited: layout and master placeholder, with the relationships of each.
        let mut layers: Vec<(Node, Option<Rc<Part>>)> = vec![(s.clone(), None)];
        if let Some((class, idx, kind)) = ph {
            f.placeholder = Some(Bookmark { class, idx });
            if let Some(d) = &c.layout {
                if let Some(h) = inherited(&d.node, class, idx, kind, false).filter(|h| !std::ptr::eq(*h, s)) {
                    layers.push((h.clone(), Some(d.clone())));
                }
            }
            if let Some(m) = &c.master {
                if let Some(h) = inherited(&m.node, class, idx, kind, true).filter(|h| !std::ptr::eq(*h, s)) {
                    layers.push((h.clone(), Some(m.clone())));
                }
            }
        }
        let sppr: Vec<(&Node, &HashMap<String, Rel>)> = layers.iter().filter_map(|(x, p)| Some((x.child("spPr")?, p.as_ref().map_or(&part.rels, |p| &p.rels)))).collect();
        let x = sppr.iter().find_map(|p| p.0.child("xfrm"))?;
        f.bbox = step.carries(bbox(x));
        super::glue::from_extras(&mut f);
        let style = |k: &str| s.path(&["style", k]);
        match &*s.name {
            "pic" => {
                let bf = s.child("blipFill")?;
                let blip = bf.child("blip");
                let svg = blip.and_then(ooxml::parts::svg_blip).filter(|i| part.rels.get(*i).and_then(|r| self.z.read(&r.target)).is_some_and(|b| render::svg::readable(&b)));
                let Some(m) = blip.and_then(|b| self.blip(&part.rels, b, svg.or(ooxml::outside::named(b))?)) else {
                    self.p.warnings.insert("alguna imagen enlazada o dañada no se convierte".into());
                    return None;
                };
                let r = bf.child("srcRect");
                let v = |k: &str| num::<f64>(r, k).unwrap_or(0.) / 100_000.;
                f.map = cnv.and_then(ooxml::image_map::ImageMap::read).map(Box::new);
                f.kind = Kind::Image { middle: m, clip: [v("l"), v("t"), v("r"), v("b")] };
                if let Some(c) = cnv.and_then(|c| c.attr("ro:control")).filter(|_| self.of_text) {
                    f.extras.push((super::extras::CONTROL.into(), c.into()));
                }
                if let Some((ids, video)) = nv.child("nvPr").and_then(super::media::pptx_ids) {
                    f.clip = ids.iter().find_map(|i| self.middle(&part.rels, i)).map(|middle| Box::new(super::media::Clip { middle, video, play: Default::default(), more: None }));
                    if let (Some(c), Some(n)) = (&mut f.clip, nv.child("nvPr")) {
                        c.more = super::media::More::of_nvpr(n, &mut |i| self.middle(&part.rels, i));
                    }
                    if f.clip.is_none() {
                        self.p.warnings.insert("los vídeos y sonidos enlazados fuera del archivo se quedan en su imagen fija".into());
                    }
                }
                if f.placeholder.is_some_and(|m| m.class == Class::Image) {
                    f.placeholder = None;
                }
            }
            _ => {
                let geo = sppr.iter().find_map(|p| p.0.children.iter().find(|h| matches!(&*h.name, "prstGeom" | "custGeom")));
                f.kind = match geo {
                    Some(g) if g.is("custGeom") => {
                        let size = (f.bbox.w as f64, f.bbox.h as f64);
                        let guides = render::geometry::sized_guides(g, size.0 as f32, size.1 as f32);
                        f.area = text_area(g, &guides, size).map(Box::new);
                        Kind::Custom(paths(g, &guides))
                    }
                    Some(g) => {
                        let prst = g.attr("prst").unwrap_or("rect").to_string();
                        let aj = g.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).filter_map(|d| Some((d.attr("name")?.to_string(), d.attr("fmla")?.strip_prefix("val ")?.trim().parse::<i64>().ok()?))).collect();
                        if s.is("cxnSp") || matches!(prst.as_str(), "line" | "straightConnector1" | "bentConnector2" | "bentConnector3" | "bentConnector4" | "bentConnector5" | "curvedConnector2" | "curvedConnector3" | "curvedConnector4" | "curvedConnector5") {
                            let aj: Vec<(String, i64)> = aj;
                            if let Some(a) = aj.first().filter(|a| prst.ends_with("Connector3") && matches!(a.0.as_str(), "adj" | "adj1")) {
                                f.extras.push(("bend".into(), a.1.to_string()));
                            } else if prst.ends_with(['4', '5']) && !aj.is_empty() {
                                f.extras.push(("bends".into(), aj.iter().take(3).map(|a| a.1.to_string()).collect::<Vec<_>>().join(",")));
                            }
                            Kind::Connector(prst)
                        } else {
                            Kind::Geom { prst, aj }
                        }
                    }
                    None => Kind::Geom { prst: "rect".into(), aj: vec![] },
                };
            }
        }
        let of_group = sppr.iter().find_map(|p| p.0.children.iter().find(|h| h.name.ends_with("Fill"))).is_some_and(|h| h.is("grpFill"));
        // Fill: its own, the inherited one or the one from the shape style.
        self.area = Some(f.bbox);
        let blip = if s.is("pic") { None } else { s.child("blipFill").map(|b| wrap(b.clone())) };
        // An ODF shape cannot say that it has the background of the slide: it takes what there is behind it.
        let with_page = matches!(s.attr("useBgFill"), Some("1" | "true")) && !s.child("spPr").is_some_and(|p| p.children.iter().any(|f| f.name.ends_with("Fill")));
        f.fill = match blip {
            None if with_page => {
                let of = [&c.slide, &c.layout, &c.master].into_iter().flatten().find(|p| p.node.path(&["cSld", "bg"]).is_some()).cloned();
                let mut r = of.and_then(|p| self.background(&p, c)).unwrap_or(Fill::Solid(Color::from_rgb(c.theme.colors[1])));
                if let Fill::Gradient(g) = &mut r {
                    *g = g.section(&Rect { x: 0, y: 0, w: self.p.width, h: self.p.height, rot: 0., fh: false, fv: false }, &f.bbox).in_shape(&f.bbox);
                }
                Some(r)
            }
            Some(b) => self.fill(&b, c, &part.rels, None),
            None => {
                let mut r = None;
                for (p, rels) in &sppr {
                    if let Some(mut x) = self.fill(p, c, rels, None) {
                        still(p, &mut x, &f.bbox);
                        r = Some(x);
                        break;
                    }
                }
                r
            }
        };
        if let (true, Some(Fill::Gradient(g))) = (of_group, &mut f.fill) {
            *g = g.section(&self.group_box, &f.bbox).in_shape(&f.bbox);
        }
        self.area = None;
        if f.fill.is_none() && !s.is("pic") {
            if let Some(r) = style("fillRef") {
                let ph = color(&c.theme, r, None).map(|x| x.rgb);
                let i = r.num::<usize>("idx").unwrap_or(0);
                f.fill = if i == 0 { Some(Fill::Nothing) } else { self.from_theme(c, "fillStyleLst", i - 1).and_then(|n| {
                    let n = wrap(n);
                    let mut x = self.fill(&n, c, &HashMap::new(), ph)?;
                    still(&n, &mut x, &f.bbox);
                    Some(x)
                }) };
            }
        }
        let lns: Vec<&Node> = sppr.iter().filter_map(|p| p.0.child("ln")).collect();
        f.line = lns.iter().find_map(|l| self.line(l, c, None));
        // One that says how wide it is, but not its paint: it is that of the layout, and without any it is not seen.
        let paint = |x: &Node| ["noFill", "solidFill", "gradFill", "pattFill"].iter().any(|k| x.child(k).is_some());
        if let Some(l) = f.line.as_mut().filter(|_| !paint(lns[0])) {
            l.color = lns.iter().find(|x| paint(x)).and_then(|x| self.line(x, c, None)?.color);
        }
        if let Some(r) = style("lnRef") {
            let ph = color(&c.theme, r, None).map(|x| x.rgb);
            let i = r.num::<usize>("idx").unwrap_or(0);
            let from_style = if i == 0 { None } else { self.from_theme(c, "lnStyleLst", i - 1).and_then(|n| self.line(&n, c, ph)) };
            match (&mut f.line, from_style) {
                (None, d) => f.line = d,
                // What an `a:ln` does not say is that of the style; without a line there is nothing to say.
                (Some(l), Some(d)) if lns.iter().all(|x| x.child("noFill").is_none()) => {
                    if lns.iter().all(|x| x.child("solidFill").is_none()) {
                        l.color = d.color;
                    }
                    if lns.iter().all(|x| x.attr("w").is_none()) {
                        l.width = d.width;
                    }
                    if lns.iter().all(|x| x.child("prstDash").or(x.child("custDash")).is_none()) {
                        l.dash = d.dash;
                    }
                }
                _ => {}
            }
            // One that only says how its corners or its ends go.
            if let Some(l) = f.line.as_mut().filter(|l| l.color.is_some()) {
                let (cap, join) = lns.iter().map(|x| finish(x)).fold((None, None), |a, b| (a.0.or(b.0), a.1.or(b.1)));
                (l.cap, l.join) = (cap.or(l.cap), join.or(l.join));
            }
        }
        if f.line.is_none() && f.placeholder.is_none() {
            f.line = Some(Line::default());
        }
        if f.fill.is_none() && f.placeholder.is_none() && !s.is("pic") {
            f.fill = Some(Fill::Nothing);
        }
        // Text.
        let style_font_color = style("fontRef").and_then(|r| color(&c.theme, r, None));
        if let Some(tx) = s.child("txBody") {
            let lsts: Vec<Node> = layers.iter().skip(1).filter_map(|x| x.0.path(&["txBody", "lstStyle"]).cloned()).collect();
            let bodys: Vec<Node> = layers.iter().skip(1).filter_map(|x| x.0.path(&["txBody", "bodyPr"]).cloned()).collect();
            let mut cu = self.body(tx, c, style_font_color, f.placeholder.is_none(), f.placeholder.map(|m| m.class), &lsts);
            if let Some((Class::Body | Class::Object, idx, kind)) = ph {
                self.unlike_the_first(&mut cu, c, (f.placeholder.map_or(Class::Body, |m| m.class), idx, kind));
            }
            for b in &bodys {
                body_props(b, &mut cu, true);
            }
            f.extras.extend(super::look::letters_from_pptx(tx, &c.theme).map(|v| (super::extras::LETTERS.into(), v)));
            if f.placeholder.is_some() && cu.paragraphs.iter().all(|p| p.text().is_empty()) {
                f.empty = true;
            }
            if f.placeholder.is_none() && cu.paragraphs.iter().all(|p| p.runs.is_empty()) {
                if matches!(f.kind, Kind::Geom { .. } | Kind::Custom(_) | Kind::Connector(_)) {
                    cu.waiting = cu.paragraphs.first().filter(|p| p.align != Some(Align::Center) || tx.child("p").is_some_and(says_letters)).map(super::model::to_come);
                }
                cu.paragraphs.clear();
            }
            if cu.paragraphs.is_empty() {
                // Letters with nothing in them are not seen: the shape would be, filled with their colour.
                cu.warp = None;
            }
            if let (Some(w), Some(v)) = (&mut cu.warp, super::extras::get(&f.extras, super::extras::WARPED)) {
                super::fontwork::tell(w, v);
            }
            if cu.warp.is_some() {
                // Its shadow and its outline are those of the shape.
                super::table_style::each_letter(&mut cu, |l| (l.shadow, l.outline, l.own) = (None, None, ppt_kept::bare(&l.own)));
                // The paint of a fontwork is that of its letters (of the first one that has it).
                let rpr = tx.all_items("p").flat_map(|p| p.children.iter()).filter(|r| r.is("r") || r.is("fld")).filter_map(|r| r.child("rPr"));
                let color = cu.paragraphs.iter().flat_map(|p| &p.runs).find_map(|r| if let Run::Text(_, l) | Run::Field(_, _, l) = r { l.color } else { None });
                let painted: Vec<&Node> = rpr.collect();
                let boxed = f.fill.as_ref().is_some_and(|r| *r != Fill::Nothing) || f.line.as_ref().is_some_and(|l| l.color.is_some());
                let mut paints = vec![];
                for (r, t) in painted.iter().zip(cu.paragraphs.iter().flat_map(|p| &p.runs).filter_map(|r| if let Run::Text(_, l) | Run::Field(_, _, l) = r { Some(l.color) } else { None })) {
                    let v = (self.fill(r, c, &part.rels, None), t);
                    if !paints.contains(&v) {
                        paints.push(v);
                        if paints.len() > 1 {
                            break;
                        }
                    }
                }
                if boxed || paints.len() > 1 {
                    self.p.warnings.insert(super::ONE_PAINT.into());
                }
                f.fill = painted.iter().find_map(|r| self.fill(r, c, &part.rels, None)).or(Some(Fill::Solid(color.unwrap_or(Color::from_rgb(0)))));
                f.line = painted.iter().find_map(|r| r.child("ln")).and_then(|l| self.line(l, c, None)).or(Some(Line::default()));
                if let Some(d) = painted.iter().find_map(|r| super::look::shadow_of(r, &c.theme)) {
                    f.look.shadow = Some(d);
                }
            }
            if !cu.paragraphs.is_empty() || f.placeholder.is_some() || matches!(f.kind, Kind::Geom { .. } | Kind::Custom(_)) && (cu.centered || cu.places()) || cu.waiting.is_some() {
                f.text = Some(Box::new(cu));
            }
        } else if f.placeholder.is_some() {
            f.empty = true;
        }
        Some(f)
    }

    fn frame(&mut self, s: &Node, part: &Part, c: &Layers, step: Step, depth: usize) -> Option<Shape> {
        let x = s.child("xfrm")?;
        let mut f = Shape::fresh(Kind::Group(vec![]));
        f.bbox = step.carries(bbox(x));
        f.name = s.path(&["nvGraphicFramePr", "cNvPr"]).and_then(|n| n.attr("name")).unwrap_or("").into();
        f.id = s.path(&["nvGraphicFramePr", "cNvPr"]).and_then(|n| n.num::<u32>("id"));
        f.click = s.path(&["nvGraphicFramePr", "cNvPr", "hlinkClick"]).and_then(|h| self.link(&part.rels, h));
        f.hidden = is_hidden(s.path(&["nvGraphicFramePr", "cNvPr"]));
        labels(s.path(&["nvGraphicFramePr", "cNvPr"]), &mut f);
        f.look.held = s.child("nvGraphicFramePr").map(super::look::locks_of).unwrap_or_default();
        f.look.ratio = s.child("nvGraphicFramePr").is_some_and(super::look::ratio_of).then_some(true);
        f.extras = s.child("nvGraphicFramePr").map(super::extras::read_shape).unwrap_or_default();
        self.keep(s, part, &mut f);
        let d = s.path(&["graphic", "graphicData"])?;
        if let Some(t) = d.child("tbl") {
            let tb = self.table(t, c, &part.rels);
            f.look.shadow = t.child("tblPr").and_then(|p| super::look::shadow_of(p, &c.theme));
            f.kind = Kind::Table(tb);
            if f.bbox.rot != 0. {
                self.p.warnings.insert(super::UPRIGHT.into());
            }
            return Some(f);
        }
        // Embedded objects with their preview image.
        if let Some(p) = d.find("pic") {
            let mut g = self.shape(p, part, c, Step::default(), false)?;
            let turned = g.bbox;
            // The frame may be turned, and its picture in it.
            g.bbox = Rect { rot: (turned.rot + f.bbox.rot).rem_euclid(360.), fh: turned.fh, fv: turned.fv, ..f.bbox };
            g.look.held = f.look.held;
            let object = d.find("oleObj").filter(|_| matches!(g.kind, Kind::Image { .. })).and_then(|o| {
                let r = part.rels.get(o.rel("id")?).filter(|r| !r.external)?;
                let z = &mut self.z;
                self.objects.part(&r.target, || z.read(&r.target), o.attr("progId").unwrap_or(""))
            });
            match object {
                Some(o) => {
                    g.name = std::mem::take(&mut f.name);
                    g.id = f.id;
                    g.description = f.description.take();
                    self.p.set_object(&mut g, o);
                }
                None => drop(self.p.warnings.insert("los objetos incrustados se convierten en imágenes".into())),
            }
            return Some(g);
        }
        if let Some(g) = d.child("chart") {
            let path = g.rel("id").and_then(|i| part.rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone());
            if let Some(o) = path.and_then(|p| super::charts::from_part(self.z, &p, &c.theme, &mut self.charts, (f.bbox.w, f.bbox.h), !self.of_text)) {
                if o.link.is_some() && !self.of_text {
                    self.p.warnings.insert(crate::chart::link::UNSEEN.trim_end_matches('.').into());
                }
                f.kind = Kind::Chart(self.p.charts.len());
                self.p.charts.push(o);
                return Some(f);
            }
            self.p.warnings.insert("algún gráfico no se puede convertir".into());
        } else if let Some(r) = d.child("relIds") {
            let size = (f.bbox.w as f32 / 12_700., f.bbox.h as f32 / 12_700.);
            let read = ooxml::smartart::read(r, &mut self.diagrams, &mut |p| self.z.read(p), &|i| part.rels.get(i).filter(|r| !r.external).map(|r| r.target.clone()), size);
            if let Some(mut a) = read {
                ooxml::smartart::settle(&mut a.tree);
                let own = Part { node: Node::default(), rels: a.part.map(|p| self.rels_path(&p)).unwrap_or_default() };
                let mut children = vec![];
                self.tree(&a.tree, &own, c, &mut children, Step { sx: 1., sy: 1., dx: f.bbox.x as f64, dy: f.bbox.y as f64 }, depth + 1, false);
                if !children.is_empty() {
                    super::groups::turn(&mut children, &f.bbox);
                    self.p.warnings.insert("los diagramas SmartArt se convierten en grupos de formas".into());
                    f.bbox = super::read_odp::box_of(&children);
                    f.kind = Kind::Group(children);
                    return Some(f);
                }
            }
            self.p.warnings.insert("algún diagrama SmartArt no se puede convertir".into());
        } else {
            self.p.warnings.insert("algún objeto incrustado no se convierte".into());
        }
        None
    }

    fn table(&mut self, t: &Node, c: &Layers, rels: &HashMap<String, Rel>) -> Table {
        let cols = t.child("tblGrid").into_iter().flat_map(|g| g.all_items("gridCol")).take(200).map(|g| g.num::<i64>("w").unwrap_or(914_400).max(1)).collect();
        let mut tb = Table { cols, ..Default::default() };
        let pr = t.child("tblPr");
        tb.parts = super::table_style::FLAGS.map(|(k, _)| pr.is_some_and(|p| matches!(p.attr(k), Some("1" | "true"))));
        // What the style gives is written in the cells too: other programs do not know it.
        let id = pr.and_then(|p| p.child("tableStyleId")).map(|i| i.text.trim().to_string());
        let style = id.as_ref().and_then(|id| super::table_style::definition(id, self.table_styles.as_ref().map(|p| &p.node)));
        tb.style = id.filter(|_| style.is_some());
        // Behind the cells: what the table says, or its style by one of the fills of the theme.
        let back = pr.and_then(|p| self.fill(p, c, rels, None)).or_else(|| {
            let b = style.as_ref()?.child("tblBg")?;
            if let Some(f) = b.child("fill").and_then(|f| self.fill(f, c, rels, None)) {
                return Some(f);
            }
            let r = b.child("fillRef")?;
            let n = self.from_theme(c, "fillStyleLst", r.num::<usize>("idx")?.checked_sub(1)?)?;
            let ph = color(&c.theme, r, None).map(|x| x.rgb);
            self.fill(&wrap(n), c, &HashMap::new(), ph)
        });
        let size = (t.all_items("tr").count().min(1000), tb.cols.len());
        // Where the columns and the rows begin, for the part of it behind each cell.
        let sums = |v: Vec<i64>| -> Vec<i64> { std::iter::once(0).chain(v.iter().scan(0i64, |a, w| { *a = a.saturating_add(*w); Some(*a) })).collect() };
        let (xs, ys) = (sums(tb.cols.clone()), sums(t.all_items("tr").take(1000).map(|r| r.num::<i64>("h").unwrap_or(370_840).max(1)).collect()));
        for (f, r) in t.all_items("tr").take(1000).enumerate() {
            let mut cells = vec![];
            for (k, tc) in r.all_items("tc").take(200).enumerate() {
                let mut ce = Cell { cols: tc.num("gridSpan").unwrap_or(1u32).clamp(1, 200), rows: tc.num("rowSpan").unwrap_or(1u32).clamp(1, 1000), ..Default::default() };
                ce.covered = matches!(tc.attr("hMerge"), Some("1" | "true")) || matches!(tc.attr("vMerge"), Some("1" | "true"));
                let look = style.as_ref().filter(|_| !ce.covered).map(|s| super::table_style::look(s, &c.theme, &tb.parts, size, (f, k), (f + ce.rows as usize, k + ce.cols as usize))).unwrap_or_default();
                if let Some(tx) = tc.child("txBody") {
                    ce.body = self.body(tx, c, look.color, true, None, &[]);
                    if look.bold.is_some() {
                        super::table_style::each_letter(&mut ce.body, |l| l.bold = l.bold.or(look.bold));
                    }
                }
                if let Some(p) = tc.child("tcPr") {
                    self.hatch_actual = super::extras::cell_hatch(p);
                    ce.own = ppt_kept::of(&ppt_kept::CELL, Some(p));
                    ce.fill = self.fill(p, c, rels, None);
                    let m = |k: &str, d: i64| p.num::<i64>(k).unwrap_or(d);
                    ce.body.margins = Some([m("marL", 91_440), m("marT", 45_720), m("marR", 91_440), m("marB", 45_720)]);
                    ce.body.anchor = p.attr("anchor").map(anchor);
                    turned(p, &mut ce.body);
                    if ["lnTlToBr", "lnBlToTr"].iter().any(|k| p.child(k).and_then(|l| self.line(l, c, None)).is_some_and(|l| l.color.is_some())) {
                        self.p.warnings.insert("las líneas diagonales de las celdas se guardan, pero otros programas no las enseñan".into());
                    }
                    for (i, k) in ["lnL", "lnR", "lnT", "lnB"].iter().enumerate() {
                        ce.borders[i] = p.child(k).and_then(|l| self.line(l, c, None));
                    }
                }
                if !ce.covered {
                    ce.fill = ce.fill.or(look.fill);
                    if let Some(b) = &back {
                        let at = |v: &[i64], k: usize| v[k.min(v.len() - 1)];
                        let (x, y) = (at(&xs, k), at(&ys, f));
                        let own = Rect { x, y, w: at(&xs, k + ce.cols as usize) - x, h: at(&ys, f + ce.rows as usize) - y, ..Default::default() };
                        let all = Rect { w: at(&xs, usize::MAX), h: at(&ys, usize::MAX), ..Default::default() };
                        ce.fill = super::table_style::over(ce.fill.take(), b, &all, &own);
                    }
                    for (own, given) in ce.borders.iter_mut().zip(look.borders) {
                        *own = own.take().or(given);
                    }
                }
                cells.push(ce);
            }
            tb.rows.push((r.num::<i64>("h").unwrap_or(370_840).max(1), cells));
        }
        tb
    }

    /// `lstStyle`s inherited from the placeholders; `loose`: shape without a placeholder, which inherits what the
    /// presentation says and then `otherStyle`.
    fn body(&mut self, tx: &Node, c: &Layers, shape_color: Option<Color>, loose: bool, class: Option<Class>, inherited: &[Node]) -> Body {
        let mut cu = Body::default();
        if let Some(b) = tx.child("bodyPr") {
            body_props(b, &mut cu, false);
        }
        // Of the footer, the date and the number, the master only says how the first level looks.
        let foot = matches!(class, Some(Class::Footer | Class::Date | Class::Number));
        let mut lists: Vec<Node> = tx.child("lstStyle").cloned().into_iter().collect();
        // What these say of their own is of the layout and the master.
        let of_shape = lists.len();
        lists.extend(inherited.iter().cloned());
        let mut general: Vec<Node> = vec![];
        if loose || foot {
            // In this order: a master whose slides were resized says another size.
            general.extend(self.default.clone());
            general.extend(c.master.as_ref().and_then(|p| p.node.path(&["txStyles", "otherStyle"])).cloned());
        }
        for p in tx.all_items("p").take(super::MAX_PARAGRAPHS) {
            let ppr = p.child("pPr");
            let level = num::<u8>(ppr, "lvl").unwrap_or(0).min(8);
            let k = format!("lvl{}pPr", level + 1);
            let mut para = ppr.map(|x| Paragraph { own: ppt_kept::of_paragraph(Some(x)), ..self.ppr(x, c) }).unwrap_or_default();
            para.level = level;
            let mut base = Char::default();
            for (i, l) in lists.iter().chain(general.iter().filter(|_| loose || level > 0)).enumerate() {
                // The colour of the shape style comes before the master's.
                if i == lists.len() && base.color.is_none() {
                    base.color = shape_color;
                }
                if let Some(x) = l.child(&k) {
                    let q = self.ppr(x, c);
                    let mut l = self.letter(x.child("defRPr"), c, None);
                    if i < of_shape {
                        ppt_kept::join(&ppt_kept::NUMBERED, &mut para.own, &ppt_kept::of_paragraph(Some(x)));
                        l.own = ppt_kept::of(&ppt_kept::LETTERS, x.child("defRPr"));
                    }
                    para.overlay(&q);
                    base.overlay(&l);
                }
            }
            if base.color.is_none() {
                base.color = shape_color;
            }
            para.end = self.letter_own(p.child("endParaRPr"), c);
            ppt_kept::join(&ppt_kept::LETTERS, &mut para.end.own, &base.own);
            para.end.overlay(&base);
            for r in &p.children {
                match &*r.name {
                    "r" => {
                        let click = r.child("rPr").and_then(|x| x.child("hlinkClick")).and_then(|h| self.link(&c.slide.as_ref()?.rels, h));
                        let mut l = self.letter(r.child("rPr"), c, click);
                        let rels = c.slide.as_ref().map(|s| s.clone());
                        l.own = match (r.child("rPr"), rels) {
                            (Some(x), Some(s)) => ppt_kept::from_pptx(&ppt_kept::LETTERS, x, &mut |h| self.pointed(&s.rels, h)),
                            _ => None,
                        };
                        if l.own.as_ref().is_some_and(|o| o.contains("<a:hlinkMouseOver")) {
                            self.odd_action();
                        }
                        ppt_kept::join(&ppt_kept::LETTERS, &mut l.own, &base.own);
                        if l.link.is_some() {
                            // That of the theme, unless the link says that the one of the text goes.
                            let own = r.child("rPr").is_some_and(ooxml::link::own_colour);
                            l.color = l.color.filter(|_| own).or_else(|| c.theme.by_name("hlink").map(Color::from_rgb));
                            l.underline = l.underline.or(Some(Under::SIMPLE));
                        }
                        l.overlay(&base);
                        let t = r.child("t").map(|t| t.text.clone()).unwrap_or_default();
                        if let Some(Run::Text(s, l0)) = para.runs.last_mut() {
                            if *l0 == l {
                                s.push_str(&t);
                                continue;
                            }
                        }
                        para.runs.push(Run::Text(t, l));
                    }
                    "br" => {
                        let mut l = self.letter_own(r.child("rPr"), c);
                        ppt_kept::join(&ppt_kept::LETTERS, &mut l.own, &base.own);
                        l.overlay(&base);
                        para.runs.push(Run::Break(l));
                    }
                    "fld" => {
                        let mut l = self.letter_own(r.child("rPr"), c);
                        ppt_kept::join(&ppt_kept::LETTERS, &mut l.own, &base.own);
                        l.overlay(&base);
                        let t = r.child("t").map(|t| t.text.clone()).unwrap_or_default();
                        let field = match r.attr("type") {
                            Some("slidenum") => Some(Field::Number),
                            Some("slidecount") => Some(Field::Count),
                            Some(x) if x.starts_with("datetime") => super::dates::of_pptx(x).map(|n| if super::dates::is_time(n) { Field::Hour(n) } else { Field::Date(n) }),
                            Some("slidename") => Some(Field::PageName),
                            Some("author") => Some(Field::Author),
                            Some(k) => FILE_PARTS.iter().position(|p| p.0 == k).map(Field::File),
                            _ => None,
                        };
                        // Any other that follows the clock is today's date for the rest of the programs.
                        if let (Some(Field::Date(n) | Field::Hour(n)), Some(x)) = (&field, r.attr("type")) {
                            l.own = ppt_kept::with_field(&l.own, Some(x).filter(|x| *x != format!("datetime{n}")));
                        }
                        para.runs.push(match field {
                            Some(k) => Run::Field(k, t, l),
                            None => Run::Text(t, Char { own: ppt_kept::with_field(&l.own, r.attr("type")), ..l }),
                        });
                    }
                    _ => {
                        let Some((e, look, side)) = super::equations::from_pptx(r) else { continue };
                        let own = self.letter_own(look, c);
                        // Its font is that of equations.
                        let mut l = Char { size: own.size, color: own.color, ..Default::default() };
                        l.overlay(&base);
                        if side.is_some() && p.children.iter().all(|x| matches!(&*x.name, "pPr" | "endParaRPr") || std::ptr::eq(x, r)) {
                            para.align = side;
                        }
                        para.runs.push(Run::Equation(Box::new(e), l));
                    }
                }
            }
            cu.paragraphs.push(para);
        }
        cu
    }

    /// In ODF all the texts of a slide have the style that its master takes from the first one of the layout.
    /// Those of another place, as the lists under the headings of a comparison, say what is different.
    fn unlike_the_first(&mut self, cu: &mut Body, c: &Layers, (class, idx, kind): (Class, Option<u32>, &str)) {
        let Some(tree) = c.layout.as_ref().map(|d| &d.node) else { return };
        let Some(first) = first_body(tree, "body") else { return };
        if inherited(tree, class, idx, kind, false).is_none_or(|x| std::ptr::eq(x, first)) {
            return;
        }
        let Some(list) = first.path(&["txBody", "lstStyle"]).filter(|l| !l.children.is_empty()) else { return };
        let general = c.master.as_ref().and_then(|p| p.node.path(&["txStyles", "bodyStyle"]));
        for p in &mut cu.paragraphs {
            let k = format!("lvl{}pPr", p.level + 1);
            let Some(x) = list.child(&k) else { continue };
            let (said, letters) = (self.ppr(x, c), self.letter(x.child("defRPr"), c, None));
            let mut usual = Level::default();
            if let Some(x) = general.and_then(|g| g.child(&k)) {
                usual = self.ppr(x, c);
                usual.end = self.letter(x.child("defRPr"), c, None);
            }
            usual.overlay(&Level { align: Some(Align::Left), bullet: Some(Bullet::Nothing), margin_left: Some(0), indent: Some(0), ..Level::default() });
            usual.end.overlay(&Char { bold: Some(false), italic: Some(false), ..Char::default() });
            macro_rules! say {
                ($to:expr, $said:expr, $usual:expr, $($k:ident),*) => {$( if $said.$k.is_some() && $to.$k.is_none() { $to.$k = $usual.$k.clone(); } )*};
            }
            say!(p, said, usual, align, bullet, margin_left, indent, margin_right, line_spacing, before, after);
            for l in p.runs.iter_mut().map(|(Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l) | Run::Equation(_, l))| l).chain([&mut p.end]) {
                say!(l, letters, usual.end, font, size, bold, italic, caps, spacing, color);
            }
        }
    }

    fn link(&mut self, rels: &HashMap<String, Rel>, h: &Node) -> Option<String> {
        let link = super::links::from_pptx(h, |id| rels.get(id).map(|r| (r.target.clone(), r.external)), |part| self.slide_parts.iter().position(|p| p == part)).or_else(|| super::links::custom_show(h, &self.shows));
        if link.as_deref().is_some_and(super::links::odd) {
            self.odd_action();
        }
        let sound = h.child("snd").map(|e| self.sound(rels, e.rel("embed")?, e.attr("name").unwrap_or_default()));
        if sound == Some(None) {
            self.p.warnings.insert("los sonidos que están fuera del archivo no se convierten".into());
        }
        // That of a video plays it.
        if link.is_none() && !matches!(h.attr("action"), Some("ppaction://media" | "ppaction://noaction")) {
            self.p.warnings.insert("algunos enlaces que no se entienden se pierden".into());
        }
        if h.attr("action") == Some("ppaction://media") {
            return link;
        }
        super::links::ways_from_pptx(link, h, sound.flatten())
    }
    /// Where it leads to have the pointer over something. ODF has no place for its sound.
    fn pointed(&mut self, rels: &HashMap<String, Rel>, h: &Node) -> Option<String> {
        let link = self.link(rels, h)?;
        if super::links::sound(&link).is_some() {
            self.p.warnings.insert("los sonidos al pasar el ratón por encima de algo se pierden".into());
        }
        super::links::address(&link)
    }
    fn odd_action(&mut self) {
        self.p.warnings.insert("las acciones al pasar el ratón y las de macros, programas o pases personalizados se guardan, pero otros programas no las hacen".into());
    }
    /// What only PowerPoint says of an object.
    fn keep(&mut self, s: &Node, part: &Part, f: &mut Shape) {
        if self.of_text {
            return;
        }
        let Some(mut own) = ppt_kept::of_object(s, &mut |h| self.pointed(&part.rels, h)) else { return };
        if own.contains("<a:hlinkHover") {
            self.odd_action();
        }
        // The one of its group does not go with it.
        if own.contains("<a:grpFill/>") && !matches!(self.group_fill, Some(Fill::Solid(_) | Fill::Gradient(_) | Fill::Trama(_))) {
            own = own.replace("<a:grpFill/>", "").into();
        }
        f.extras.push((super::extras::OWN.into(), own.to_string()));
    }

    fn ppr(&mut self, p: &Node, c: &Layers) -> Paragraph {
        let spacing = |k: &str| -> Option<Space> {
            let e = p.child(k)?;
            if let Some(v) = e.child("spcPct").and_then(|x| x.num::<f32>("val")) {
                return Some(Space::Pct(v / 100_000.));
            }
            e.child("spcPts").and_then(|x| x.num::<f32>("val")).map(|v| Space::Pt(v / 100.))
        };
        let mut v = None;
        if p.child("buNone").is_some() {
            v = Some(Bullet::Nothing);
        } else if let Some(b) = p.child("buChar") {
            v = Some(Bullet::CharProps {
                c: b.attr("char").unwrap_or("•").chars().next().map(String::from).unwrap_or_default(),
                font: p.child("buFont").and_then(|f| f.attr("typeface")).map(|f| self.font(f, c)),
                color: p.child("buClr").and_then(|x| color(&c.theme, x, None)),
                size: BulletSize::from_pptx(p),
            });
        } else if let Some(b) = p.child("buAutoNum") {
            v = Some(Bullet::Num { kind: b.attr("type").unwrap_or("arabicPeriod").into(), start: b.num("startAt").unwrap_or(1), color: p.child("buClr").and_then(|x| color(&c.theme, x, None)), size: BulletSize::from_pptx(p) });
        } else if let Some(b) = p.child("buBlip") {
            // Its part, which `name_bullets` left there.
            v = Some(match self.z.exists(&b.text).then(|| self.p.middle(&b.text)).filter(|_| !b.text.is_empty()) {
                Some(middle) => Bullet::Image { middle, height: None, size: BulletSize::from_pptx(p) },
                None => Bullet::CharProps { c: "•".into(), font: None, color: None, size: None },
            });
        }
        Paragraph {
            align: p.attr("algn").map(|a| match a {
                "ctr" => Align::Center,
                "r" => Align::Right,
                "just" | "dist" | "justLow" | "thaiDist" => Align::Just,
                _ => Align::Left,
            }),
            bullet: v,
            margin_left: outside(p, "left").or(p.num("marL")),
            indent: p.num("indent"),
            margin_right: outside(p, "right").or(p.num("marR")),
            line_spacing: spacing("lnSpc").map(|s| match ooxml::odf_lines::OdfLines::read(p) {
                Some(ooxml::odf_lines::OdfLines::Least(v)) => Space::Least(v),
                Some(ooxml::odf_lines::OdfLines::Added(v)) => Space::Added(v),
                None => s,
            }),
            before: spacing("spcBef"),
            after: spacing("spcAft"),
            rtl: p.attr("rtl").map(|v| matches!(v, "1" | "true")),
            tabs: p.child("tabLst").map(|l| {
                let kind = |t: &Node| match t.attr("algn") {
                    Some("ctr") => TabKind::Center,
                    Some("r") => TabKind::Right,
                    Some("dec") => TabKind::Decimal,
                    _ => TabKind::Left,
                };
                l.all_items("tab").take(MAX_TABS).filter_map(|t| Some((t.num::<Emu>("pos")?, kind(t)))).collect()
            }),
            tab: p.num::<Emu>("defTabSz").filter(|t| super::tabs::DISTANCES.contains(t)),
            fills: super::tabs::from_pptx(p),
            // Only who asks for it needs it: almost all are of a master.
            own: None,
            ..Default::default()
        }
    }

    fn font(&self, f: &str, c: &Layers) -> String {
        match f {
            x if x.starts_with("+mj") => c.theme.major.clone(),
            x if x.starts_with("+mn") => c.theme.minor.clone(),
            x => ooxml::theme::font_name(x).into(),
        }
    }

    /// With what only PowerPoint says of them.
    fn letter_own(&self, r: Option<&Node>, c: &Layers) -> Char {
        Char { own: ppt_kept::of(&ppt_kept::LETTERS, r), ..self.letter(r, c, None) }
    }
    fn letter(&self, r: Option<&Node>, c: &Layers, link: Option<String>) -> Char {
        let Some(r) = r else { return Char { link, ..Default::default() } };
        let on = |k: &str| r.attr(k).map(|v| matches!(v, "1" | "true"));
        let ink = ooxml::letter_fx::hollow_ink(r);
        let outline = ink.is_some() || r.child("noFill").is_some() && r.child("ln").is_some_and(|l| l.child("noFill").is_none());
        let paint = ink.or_else(|| r.child("solidFill")).or_else(|| r.path(&["gradFill", "gsLst", "gs"]));
        let latin = r.child("latin").and_then(|l| l.attr("typeface")).filter(|f| !f.is_empty());
        // Those of the theme are often left blank: then it is the main one.
        let other = |k: &str| r.child(k).and_then(|l| l.attr("typeface")).filter(|f| !f.is_empty() && !f.starts_with('+') && Some(*f) != latin).map(|f| self.font(f, c));
        Char {
            font: latin.map(|f| self.font(f, c)),
            size: r.num::<f32>("sz").map(|s| s / 100.).filter(|s| *s > 0.),
            bold: on("b"),
            italic: on("i"),
            underline: r.attr("u").map(|u| Under { kind: Under::named(u), color: r.path(&["uFill", "solidFill"]).and_then(|f| color(&c.theme, f, None)).map(|c| c.rgb) }),
            strike: r.attr("strike").map(|u| match u {
                "noStrike" => 0,
                "dblStrike" => 2,
                _ => 1,
            }),
            caps: r.attr("cap").map(|k| match k {
                "all" => 1,
                "small" => 2,
                _ => 0,
            }),
            spacing: r.num::<f32>("spc").filter(|s| s.is_finite()).map(|s| (s / 100.).clamp(-200., 200.)),
            fill: r.child("highlight").and_then(|h| color(&c.theme, h, None)).map(|c| c.rgb),
            color: paint.and_then(|f| {
                let auto = self.p.from_odf && f.children.iter().any(|x| x.is("sysClr"));
                Some(Color { auto, ..color(&c.theme, f, None)? })
            }),
            base: r.num::<i32>("baseline").map(|b| b / 1000),
            link,
            lang: Lang::from_pptx(r.attr("lang"), r.attr("noProof")),
            outline: outline.then_some(true),
            shadow: r.child("effectLst").map(|e| e.child("outerShdw").is_some()),
            asian: other("ea"),
            complex: other("cs"),
            more: super::letters::from_pptx(r),
            own: None,
        }
    }
}

/// A margin that goes out of the text box, in an ODP: here it is none (`write_pptx::ppr`).
fn outside(p: &Node, side: &str) -> Option<Emu> {
    let v = p.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(super::extras::URI))?.child("odf")?.num::<Emu>(side)?;
    (p.attr(if side == "left" { "marL" } else { "marR" }) == Some("0") && (-51_206_400..0).contains(&v)).then_some(v)
}

fn anchor(a: &str) -> TextAnchor {
    match a {
        "ctr" => TextAnchor::Medium,
        "b" => TextAnchor::Bottom,
        _ => TextAnchor::Top,
    }
}

/// What `bodyPr` says; `inherited` only fills in what is missing.
fn body_props(b: &Node, cu: &mut Body, inherited: bool) {
    let m = |k: &str| b.num::<i64>(k);
    let ins = [m("lIns"), m("tIns"), m("rIns"), m("bIns")];
    if ins.iter().any(|x| x.is_some()) && (!inherited || cu.margins.is_none()) {
        let d = cu.margins.unwrap_or([91_440, 45_720, 91_440, 45_720]);
        cu.margins = Some([ins[0].unwrap_or(d[0]), ins[1].unwrap_or(d[1]), ins[2].unwrap_or(d[2]), ins[3].unwrap_or(d[3])]);
    }
    if cu.anchor.is_none() || !inherited {
        if let Some(a) = b.attr("anchor") {
            cu.anchor = Some(anchor(a));
        }
    }
    cu.centered |= matches!(b.attr("anchorCtr"), Some("1" | "true"));
    if let Some(a) = b.num::<f64>("rot").filter(|a| a.is_finite() && !inherited) {
        cu.turn = (a / 60_000.) % 360.;
    }
    cu.upright |= !inherited && matches!(b.attr("upright"), Some("1" | "true"));
    if cu.wrap.is_none() || !inherited {
        if let Some(w) = b.attr("wrap") {
            cu.wrap = Some(w != "none");
        }
    }
    if cu.columns.is_none() || !inherited {
        cu.columns = super::look::columns_from_pptx(b).or(cu.columns);
    }
    if !inherited {
        if let Some(w) = b.child("prstTxWarp").filter(|w| w.attr("prst").is_some_and(render::fontwork::is_warp)) {
            let adj = w.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).take(8).filter_map(|d| Some((d.attr("name")?.to_string(), d.attr("fmla")?.strip_prefix("val ")?.trim().parse::<i64>().ok()?))).collect();
            cu.warp = Some(TextWarp { preset: w.attr("prst").unwrap_or_default().into(), adj, ..Default::default() });
        }
    }
    if !cu.vertical {
        turned(b, cu);
    }
    if cu.fitting.is_none() || !inherited {
        if let Some(n) = b.child("normAutofit") {
            cu.fitting = Some(Wrap::Shrink(n.num::<f32>("fontScale").map_or(1., |v| (v / 100_000.).clamp(0.01, 1.)), n.num::<f32>("lnSpcReduction").map_or(0., |v| (v / 100_000.).clamp(0., 0.9))));
        } else if b.child("spAutoFit").is_some() {
            cu.fitting = Some(Wrap::Shape);
        } else if b.child("noAutofit").is_some() {
            cu.fitting = Some(Wrap::Nothing);
        }
    }
}

/// Which way the text of a `bodyPr` or of a cell reads.
fn turned(b: &Node, cu: &mut Body) {
    if matches!(b.attr("vert"), Some("vert" | "eaVert" | "vert270" | "wordArtVert" | "wordArtVertRtl" | "mongolianVert")) {
        cu.vertical = true;
        cu.upwards = b.attr("vert") == Some("vert270");
        cu.way = VERTICAL.into_iter().find(|v| b.attr("vert") == Some(v));
    }
}
fn is_hidden(cnv: Option<&Node>) -> bool {
    cnv.is_some_and(|c| matches!(c.attr("hidden"), Some("1" | "true")))
}
/// How the ends and the corners of an `a:ln` go, if it says so (`CAPS`, `JOINS`).
fn finish(ln: &Node) -> (Option<u8>, Option<u8>) {
    let cap = ln.attr("cap").and_then(|c| CAPS.iter().position(|x| x.0 == c));
    (cap.map(|c| c as u8), JOINS.iter().position(|j| ln.child(j).is_some()).map(|j| j as u8))
}

fn bbox(x: &Node) -> Rect {
    let n = |k: &str, h: &str| num::<i64>(x.child(k), h).unwrap_or(0).clamp(-100_000_000_000, 100_000_000_000);
    Rect {
        x: n("off", "x"),
        y: n("off", "y"),
        w: n("ext", "cx").max(0),
        h: n("ext", "cy").max(0),
        rot: x.num::<f64>("rot").filter(|r| r.is_finite()).map_or(0., |r| ((r / 60_000.) % 360. + 360.) % 360.),
        fh: matches!(x.attr("flipH"), Some("1" | "true")),
        fv: matches!(x.attr("flipV"), Some("1" | "true")),
    }
}

/// Mapping from the coordinates inside a group to those of the slide.
#[derive(Clone, Copy)]
struct Step {
    sx: f64,
    sy: f64,
    dx: f64,
    dy: f64,
}
impl Default for Step {
    fn default() -> Self {
        Step { sx: 1., sy: 1., dx: 0., dy: 0. }
    }
}
impl Step {
    fn carries(&self, c: Rect) -> Rect {
        // A group's child offset or scale may be absurd: the results stay in range.
        let emu = super::read_odp::emu;
        Rect { x: emu((c.x as f64 * self.sx + self.dx).round()), y: emu((c.y as f64 * self.sy + self.dy).round()), w: emu((c.w as f64 * self.sx).round()), h: emu((c.h as f64 * self.sy).round()), ..c }
    }
}

/// Where the text of a `custGeom` goes, if it is not the whole shape.
fn text_area(g: &Node, v: &HashMap<String, f64>, (w, h): (f64, f64)) -> Option<[f64; 4]> {
    let r = g.child("rect").filter(|_| w > 0. && h > 0.)?;
    let n = |k: &str, whole: f64| r.attr(k).map(|t| render::geometry::guide_value(v, t) / whole).filter(|x| x.is_finite());
    let a = [n("l", w)?, n("t", h)?, 1. - n("r", w)?, 1. - n("b", h)?].map(|x| x.clamp(-1., 1.));
    (a.iter().any(|x| x.abs() > 1e-4) && a[0] + a[2] < 1. && a[1] + a[3] < 1.).then_some(a)
}

/// `custGeom` paths, with their guides already worked out.
pub(crate) fn paths(g: &Node, v: &HashMap<String, f64>) -> Vec<Path> {
    let val = |n: &Node, k: &str| n.attr(k).map_or(0., |t| render::geometry::guide_value(v, t));
    let mut o = vec![];
    for p in g.child("pathLst").into_iter().flat_map(|l| l.all_items("path")).take(100) {
        let w = p.num::<f64>("w").unwrap_or(0.);
        let h = p.num::<f64>("h").unwrap_or(0.);
        let mut cmds = vec![];
        let pt = |n: &Node| (val(n, "x"), val(n, "y"));
        let mut pos = (0., 0.);
        for c in p.children.iter().take(60_000) {
            let pts: Vec<(f64, f64)> = c.all_items("pt").map(pt).collect();
            match (&*c.name, &pts[..]) {
                ("moveTo", [a, ..]) => {
                    cmds.push(Cmd::M(a.0, a.1));
                    pos = *a;
                }
                ("lnTo", [a, ..]) => {
                    cmds.push(Cmd::L(a.0, a.1));
                    pos = *a;
                }
                ("cubicBezTo", [a, b, d, ..]) => {
                    cmds.push(Cmd::C([a.0, a.1, b.0, b.1, d.0, d.1]));
                    pos = *d;
                }
                ("quadBezTo", [a, b, ..]) => {
                    cmds.push(Cmd::Q([a.0, a.1, b.0, b.1]));
                    pos = *b;
                }
                ("arcTo", _) => {
                    let n = |k: &str| val(c, k);
                    let (rx, ry, a0, b) = (n("wR"), n("hR"), (n("stAng") / 60_000.).to_radians(), (n("swAng") / 60_000.).to_radians());
                    let (cx, cy) = (pos.0 - rx * a0.cos(), pos.1 - ry * a0.sin());
                    super::geometry::arc(cx, cy, rx, ry, a0, b, &mut cmds);
                    pos = (cx + rx * (a0 + b).cos(), cy + ry * (a0 + b).sin());
                }
                ("close", _) => cmds.push(Cmd::Z),
                _ => {}
            }
        }
        // Without its own size, the path is in the EMU of the shape.
        let size = |own: f64, k: &str| if own > 0. { own } else { v.get(k).copied().unwrap_or(0.).max(1.) };
        o.push(Path { w: size(w, "w"), h: size(h, "h"), cmds, fill: p.attr("fill") != Some("none"), line: !matches!(p.attr("stroke"), Some("0" | "false")), shade: p.attr("fill").map_or(0., super::outlines::shade_of) });
    }
    o
}

/// For each slide, the name of the section that starts there (`p14:sectionLst`). The first slides
/// may be in none. And those without slides, with the slide that each one goes before.
fn sections(pres: &Node) -> (Vec<Option<String>>, Vec<(usize, String)>) {
    let ids: Vec<Option<&str>> = pres.child("sldIdLst").into_iter().flat_map(|l| l.all_items("sldId")).take(5000).map(|s| s.attr("id")).collect();
    let mut v = vec![None; ids.len()];
    let Some(l) = pres.child("extLst").and_then(|l| l.all_items("ext").find_map(|e| e.child("sectionLst"))) else { return (v, vec![]) };
    let (mut empty, mut waiting) = (vec![], 0);
    let at: HashMap<&str, usize> = ids.iter().enumerate().filter_map(|(k, i)| Some(((*i)?, k))).collect();
    for s in l.all_items("section").take(5000) {
        let title = || s.attr("name").unwrap_or("").chars().take(super::sections::MAX_NAME).collect::<String>();
        if s.child("sldIdLst").is_none_or(|l| l.child("sldId").is_none()) {
            empty.push((ids.len(), title()));
            continue;
        }
        let first = s.child("sldIdLst").and_then(|l| l.all_items("sldId").filter_map(|i| at.get(i.attr("id")?)).min());
        if let Some(k) = first {
            v[*k] = Some(title());
            empty[waiting..].iter_mut().for_each(|e: &mut (usize, String)| e.0 = *k);
            waiting = empty.len();
        }
    }
    (v, empty)
}

/// What the effects of a slide need from the file.
struct Effects<'r, 'z, 'b> {
    r: &'r mut Reader<'z, 'b>,
    rels: &'r HashMap<String, Rel>,
    theme: &'r Theme,
}
impl super::animations::Source for Effects<'_, '_, '_> {
    fn color(&mut self, n: &Node) -> Option<u32> {
        self.theme.color_alpha(n, None).map(|c| c.0)
    }
    fn sound(&mut self, rel: &str, name: &str) -> Option<usize> {
        self.r.sound(self.rels, rel, name)
    }
}

/// Whether the transition is one there is in ODF, or is not one at all.
fn known_transition(n: &str) -> bool {
    ["fade", "push", "wipe", "cover", "pull", "split", "dissolve", "blinds", "checker", "circle", "diamond", "plus", "wedge", "wheel", "randomBar", "random", "zoom", "strips", "cut", "newsflash", "comb", "morph", "sndAc", "extLst"].contains(&n)
}
/// What a transition of PowerPoint 2010 or later is in ODF.
fn later_transition(t: &Node) -> Option<[String; 4]> {
    let e = t.children.iter().find(|h| !matches!(&*h.name, "sndAc" | "extLst"))?;
    let l = super::LATER.iter().find(|l| {
        let name = l.0.split_once(':').map(|n| n.1);
        // Which way it goes does not matter, but for the two that would be another.
        name == Some(&*e.name) && (&*e.name != "prism" || matches!(e.attr("isInverted"), Some("1" | "true")) == !l.1.is_empty()) && (&*e.name != "prstTrans" || e.attr("prst") == Some("fallOver"))
    })?;
    Some([l.2, l.3, "", l.4].map(String::from))
}
/// What it was in the ODF it came from, if it is still the nearest to that.
fn kept_transition(node: &Node, t: &Transition) -> Option<[String; 4]> {
    let kept = node.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(super::extras::URI))?.child("odf")?.attr("smil")?;
    let mut parts = kept.splitn(4, '|').map(|p| p.chars().take(40).collect::<String>());
    let s: [String; 4] = std::array::from_fn(|_| parts.next().unwrap_or_default());
    let some = |i: usize| Some(s[i].as_str()).filter(|v| !v.is_empty());
    let near = super::transition_from_smil(some(0), some(1), some(2), some(3))?;
    ((&near.name, &near.attrs) == (&t.name, &t.attrs)).then_some(s)
}
fn transition(t: &Node) -> Option<Transition> {
    let dur_ms = t.num::<u32>("dur").or_else(|| match t.attr("spd") {
        Some("slow") => Some(1000),
        Some("fast") => Some(500),
        Some(_) => Some(750),
        // The schema's default.
        None => t.children.iter().any(|h| !matches!(&*h.name, "sndAc" | "extLst")).then_some(500),
    });
    let auto_ms = t.num::<u32>("advTm");
    let e = t.children.iter().find(|h| !matches!(&*h.name, "sndAc" | "extLst"));
    let (name, attrs) = match e {
        Some(e) => {
            // A `p14:` transition with no equivalent becomes a fade.
            if known_transition(&e.name) {
                let attrs = ["dir", "orient", "thruBlk", "spokes", "option"].iter().filter_map(|k| Some((k.to_string(), e.attr(k)?.to_string()))).collect();
                (e.name.to_string(), attrs)
            } else {
                ("fade".to_string(), vec![])
            }
        }
        None => (String::new(), vec![]),
    };
    let no_click = matches!(t.attr("advClick"), Some("0" | "false"));
    if name.is_empty() && auto_ms.is_none() && !no_click {
        return None;
    }
    Some(Transition { name, attrs, smil: None, dur_ms, auto_ms, no_click, clicks: vec![], sound: None, sound_loops: false, sound_ends: false })
}

/// Node that contains another one, to read a loose fill as if it were `spPr`.
fn wrap(n: Node) -> Node {
    let mut e = Node::default();
    e.children.push(n);
    e
}

/// Whether a paragraph without words says of them more than what every new shape does: its side and its language.
fn says_letters(p: &Node) -> bool {
    p.child("pPr").is_some_and(|x| !x.children.is_empty() || x.attributes().any(|a| a.0 != "algn"))
        || p.child("endParaRPr").is_some_and(|x| !x.children.is_empty() || x.attributes().any(|a| !matches!(a.0, "lang" | "altLang" | "dirty" | "err")))
}
