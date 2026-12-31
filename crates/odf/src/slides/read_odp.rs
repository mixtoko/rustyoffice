//! ODP (and OTP) to the model.
use super::dom::{self, El, Node};
use super::geometry::{self, Calc};
use super::language::Lang;
use super::ppt_kept::{self, Own, Rule};
use super::tips::LineSaid;
use super::model::*;
use ooxml::light_sort::LightSort as _;
use super::{transition_from_smil, Zip};
use ooxml::drawing_scale::{MeasureLook, MeasurePlace, Unit};
use std::cell::RefCell;
use std::collections::HashMap;

pub mod in_text;

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Content,
    Styles,
}

struct Odp<'a, 'b> {
    auto_c: HashMap<(&'a str, &'a str), &'a El>,
    auto_e: HashMap<(&'a str, &'a str), &'a El>,
    common: HashMap<(&'a str, &'a str), &'a El>,
    default: HashMap<&'a str, &'a El>,
    lists: HashMap<(u8, &'a str), &'a El>,
    /// `draw:gradient`, `draw:fill-image`, `draw:marker`, `draw:stroke-dash` by name.
    objects: HashMap<(&'a str, &'a str), &'a El>,
    /// Format of each data style of a date or a time (`dates`).
    data: HashMap<&'a str, u8>,
    fonts: HashMap<&'a str, String>,
    /// Text of each footer and its fields, if it has any.
    footers: HashMap<&'a str, (String, Option<String>)>,
    /// The document's author.
    author: Option<String>,
    zip: RefCell<&'a mut Zip<'b>>,
    charts: RefCell<crate::chart::Budget>,
    objects_inside: RefCell<crate::objects::Objects>,
    formulas: RefCell<super::equations::Formulas>,
    /// ODF `draw:id` or `xml:id` to a number, so connectors can name their shapes.
    ids: RefCell<HashMap<String, u32>>,
    /// Paragraph `xml:id` (or `text:id`) to its shape's number and its position, for effects
    /// that build a text paragraph by paragraph; one page at a time.
    paras: RefCell<HashMap<String, (u32, u32)>>,
    /// Media of the pictures used as bullets, by the address the file gives them.
    bullets: HashMap<&'a str, usize>,
    /// Those of the sounds of the links, the same way.
    sounds: HashMap<&'a str, usize>,
    /// Whether some style says something that only PowerPoint does.
    kept: bool,
    /// They are the shapes of a text.
    in_text: bool,
    /// What only PowerPoint says, already read.
    owns: RefCell<HashMap<&'a str, Own>>,
    /// The name of each page, for the links to them.
    pages: Vec<String>,
    /// Unit of the first dimension line that says one.
    unit: std::cell::Cell<Option<Unit>>,
    /// Saved by RustyOffice before it wrote the borders of tables as LibreOffice reads them.
    exact_borders: bool,
    /// Saved by any version of RustyOffice.
    ours: bool,
}

/// What the text inherits from its shape.
#[derive(Clone)]
struct Base<'a> {
    string: Vec<&'a El>,
    list: Option<&'a El>,
    scope: Scope,
    /// Text of a body placeholder: outside a list it has no bullet, and these are the margin and
    /// the first line that its style says.
    body: Option<[Emu; 2]>,
    /// How the style of its place aligns it.
    aligned: Option<&'a str>,
}

pub fn read(z: &mut Zip) -> Result<Pres, String> {
    let (mut content, cut) = dom::read_whole(&z.read("content.xml").ok_or("falta content.xml")?)?;
    let mut styles = z.read("styles.xml").and_then(|b| dom::read(&b).ok()).unwrap_or_default();
    let about = z.read("meta.xml");
    let meta = about.as_ref().and_then(|b| dom::read(b).ok());
    let settings = z.read("settings.xml").and_then(|b| dom::read(&b).ok());
    let themes = themes(&styles);
    settle_theme(&mut content, &themes);
    settle_theme(&mut styles, &themes);
    let mut p = read_trees(&content, &styles, meta.as_ref(), z)?;
    p.about = about.map(|b| crate::text::properties::Data::of_meta(&b)).unwrap_or_default();
    if let Some(s) = settings {
        p.guides = super::guides::from_odf(&s);
        p.tab = super::guides::tab_of(&s).or(p.tab);
        if let Some(u) = super::guides::unit_of(&s).filter(|_| !super::write_odp::every(&p).any(|f| super::extras::get(&f.extras, "measure").is_some())) {
            p.scale.unit = u;
        }
        p.greatest_gap = super::guides::gaps_add_up(&s).map_or(p.greatest_gap, |added| !added);
        p.scale = super::guides::scale_of(&s, p.scale.unit).unwrap_or(p.scale);
    }
    super::guides::color(&mut p.guides, &content);
    if cut {
        p.warnings.insert(crate::CUT.trim_end_matches('.').into());
    }
    if z.names.iter().any(|n| crate::macros::is_macro(n)) {
        // It gets its full stop with the others.
        p.warnings.insert(crate::macros::NOTICE.trim_end_matches('.').into());
    }
    Ok(p)
}

/// Different themes of a file that are looked at to know if a colour is of one.
const MAX_THEMES: usize = 100;
/// The colours of each master, without repeating them.
pub(super) fn themes(styles: &El) -> Vec<[u32; 12]> {
    let masters = styles.path(&["office:master-styles"]).into_iter().flat_map(|m| m.all_items("style:master-page"));
    let mut themes: Vec<[u32; 12]> = masters.map(|m| {
        let said = m.path(&["loext:theme", "loext:theme-colors"]).into_iter().flat_map(|c| c.all_items("loext:color"));
        crate::theme_color::colors(said.filter_map(|x| Some((x.attr("loext:name")?, x.attr("loext:color")?))))
    }).collect();
    themes.sort_unstable();
    themes.dedup();
    // Every colour is looked for in all of them.
    themes.truncate(MAX_THEMES);
    if themes.is_empty() {
        themes.push(ooxml::theme::Theme::default().colors);
    }
    themes
}
/// Leaves as of the theme only the colours that are seen as those of some master.
pub(super) fn settle_theme(root: &mut El, themes: &[[u32; 12]]) {
    let ok = |c| themes.iter().any(|t| crate::theme_color::is_seen(c, t));
    for x in root.h.iter_mut().filter_map(|h| if let dom::Node::E(x) = h { Some(x) } else { None }).filter(|x| x.is("office:styles") || x.is("office:automatic-styles")) {
        dom::only_theme(x, &ok);
    }
}

/// The styles and definitions that the shapes use.
fn open<'a, 'b>(content: &'a El, styles: &'a El, z: &'a mut Zip<'b>) -> Odp<'a, 'b> {
    let mut o = Odp { auto_c: HashMap::new(), auto_e: HashMap::new(), common: HashMap::new(), default: HashMap::new(), lists: HashMap::new(), objects: HashMap::new(), data: HashMap::new(), fonts: HashMap::new(), footers: HashMap::new(), author: None, zip: RefCell::new(z), charts: Default::default(), objects_inside: Default::default(), formulas: Default::default(), ids: RefCell::new(HashMap::new()), paras: RefCell::new(HashMap::new()), bullets: HashMap::new(), sounds: HashMap::new(), kept: false, in_text: false, owns: Default::default(), pages: vec![], unit: Default::default(), exact_borders: false, ours: false };
    for (root, style_scope) in [(styles, 1u8), (content, 0u8)] {
        for f in root.all_items("office:font-face-decls").flat_map(|d| d.all_items("style:font-face")) {
            if let (Some(n), Some(family)) = (f.attr("style:name"), f.attr("svg:font-family")) {
                o.fonts.insert(n, unquote(family));
            }
        }
        for (sec, mapping) in [("office:automatic-styles", style_scope), ("office:styles", 2)] {
            for e in root.all_items(sec).flat_map(|s| s.elems()) {
                let name = e.attr("style:name").or(e.attr("draw:name")).or_else(|| e.attr("table:name").filter(|_| e.is("table:table-template")));
                o.kept |= e.n.starts_with("style:") && e.elems().any(|x| x.attr("ro:ppt").is_some());
                match (&*e.n, name) {
                    ("style:style", Some(n)) => {
                        let k = (e.attr("style:family").unwrap_or(""), n);
                        match mapping {
                            0 => o.auto_c.insert(k, e),
                            1 => o.auto_e.insert(k, e),
                            _ => o.common.insert(k, e),
                        };
                    }
                    ("style:default-style", _) => {
                        o.default.insert(e.attr("style:family").unwrap_or(""), e);
                    }
                    ("number:date-style" | "number:time-style", Some(n)) => {
                        o.data.insert(n, super::dates::of_style(e));
                    }
                    ("text:list-style", Some(n)) => {
                        o.lists.insert((mapping, n), e);
                    }
                    ("table:table-template", Some(n)) => {
                        o.objects.insert(("table:table-template", n), e);
                    }
                    (k @ ("draw:gradient" | "draw:fill-image" | "draw:marker" | "draw:stroke-dash" | "draw:hatch" | "draw:opacity"), Some(n)) => {
                        o.objects.insert((k, n), e);
                    }
                    _ => {}
                }
            }
        }
    }
    o
}

/// The same, from the trees already read. In a flat ODF they are all the same one (`office:document`).
/// What `e` has that is not read.
fn left(e: &El, lost: &mut std::collections::BTreeSet<&'static str>) {
    lost.extend(crate::left_behind::in_slides((&e.n, &|k| e.attr(k))));
    // Those of the document go with its macros, and are said with them.
    e.elems().filter(|x| !x.is("office:scripts")).for_each(|x| left(x, lost));
}

pub fn read_trees(content: &El, styles: &El, meta: Option<&El>, z: &mut Zip) -> Result<Pres, String> {
    let mut fonts = super::embedded::Fonts::default();
    for root in [content, styles] {
        super::embedded::from_odf(root, z, &mut fonts);
    }
    let mut lost = std::collections::BTreeSet::new();
    [content, styles].into_iter().for_each(|e| left(e, &mut lost));
    let mut o = open(content, styles, z);
    let generator = meta.and_then(|m| m.path(&["office:meta", "meta:generator"])).map(|g| g.text()).unwrap_or_default();
    o.exact_borders = generator.trim() == "RustyOffice";
    o.ours = generator.trim().starts_with("RustyOffice");
    // A drawing (ODG) is the same without placeholders, notes or transitions.
    let pres_el = content.path(&["office:body", "office:presentation"]).or_else(|| content.path(&["office:body", "office:drawing"])).ok_or("no es una presentación ni un dibujo")?;
    o.pages = pres_el.all_items("draw:page").take(5000).map(|pg| pg.attr("draw:name").unwrap_or_default().to_string()).collect();
    for d in pres_el.all_items("presentation:footer-decl") {
        if let Some(n) = d.attr("presentation:name") {
            o.footers.insert(n, (d.text(), d.attr("ro:fields").map(String::from)));
        }
    }
    // Fixed dates; `None` is the current one, the master's field.
    let mut dates: HashMap<&str, Option<String>> = HashMap::new();
    let mut formats: HashMap<&str, u8> = HashMap::new();
    for d in pres_el.all_items("presentation:date-time-decl") {
        if let Some(n) = d.attr("presentation:name") {
            formats.extend(o.date_format(d).map(|f| (n, f)));
            dates.insert(n, (d.attr("presentation:source") != Some("current-date")).then(|| d.text()));
        }
    }
    o.author = meta.and_then(|m| m.child("office:meta")).and_then(|m| m.child("dc:creator").or(m.child("meta:initial-creator"))).map(|t| t.text());
    // What we wrote before saying it was seen with the spaces added up.
    let font_lines = pres_el.attr("ro:lines") != Some("even");
    let greatest_gap = super::guides::gaps_add_up(content).map_or(font_lines, |added| !added);
    let mut p = Pres { from_odf: true, font_lines, greatest_gap, layers: super::extras::read_layer_set(styles), guides: super::guides::from_odf(content), fonts: fonts.list, fonts_told: fonts.told, first: pres_el.attr("ro:first-number").and_then(|n| n.parse().ok()).filter(|n| *n != 1 && (0..=9999).contains(n)), ..Default::default() };
    // LibreOffice only looks at that of its settings. What we wrote without it was seen as in PowerPoint.
    p.tab = super::guides::tab_of(content).or_else(|| if o.ours { Some(super::tabs::OF_POWERPOINT) } else { styles.child("office:styles").and_then(tab_of_styles) }).or(Some(super::tabs::OF_LIBREOFFICE));
    // They get their full stop with the others.
    p.warnings.extend(lost.into_iter().map(|w| w.trim_end_matches('.').to_string()));
    p.new_shapes = o.common.get(&("graphic", "standard")).and_then(|e| super::new_shapes::NewShapes::from_odf(e));
    for root in [content, styles] {
        for part in ["office:styles", "office:automatic-styles"] {
            root.all_items(part).for_each(|s| o.bullet_pictures(s, 0, &mut p));
        }
    }
    if o.zip.borrow().names.iter().any(|n| super::media::is_sound_path(n)) {
        let mut found = vec![];
        for root in [content, styles] {
            super::links::sounds(root, 0, &mut |h| found.push(h));
        }
        for h in found {
            match internal_part(&super::media::unhref(h), &o.zip.borrow().names) {
                Some(x) => _ = o.sounds.insert(h, p.sound(&x, &super::media::file_name(h))),
                None => _ = p.warnings.insert("los sonidos que están fuera del archivo no se convierten".into()),
            }
        }
    }
    let own = |rule: &'static Rule, k: &str| ppt_kept::from_odf(rule, pres_el.attr(k));
    p.own = [own(&ppt_kept::PRESENTATION, "ro:ppt"), own(&ppt_kept::PROPERTIES, "ro:ppt-show"), own(&ppt_kept::VIEW, "ro:ppt-view")];
    let all: Vec<&El> = styles.all_items("office:styles").flat_map(|s| s.elems()).collect();
    p.object_styles = super::object_styles::from_odf(all.into_iter(), &|n| o.common.get(&("graphic", n)).copied(), |e| o.shape(e, Scope::Styles, &mut p));
    // Masters.
    let master_pages: Vec<&El> = styles.path(&["office:master-styles"]).into_iter().flat_map(|m| m.all_items("style:master-page")).collect();
    let places = super::page_sizes::masters(styles, &master_pages);
    // As LibreOffice: A4 for a drawing.
    let usual = if pres_el.is("office:drawing") { (21 * CM as Emu, 297 * CM as Emu / 10) } else { (10_080_000, 5_670_000) };
    let (page_places, clamped) = places.of_pages(pres_el.all_items("draw:page").take(5000).map(|pg| pg.attr("draw:master-page-name")), usual);
    // Their backgrounds depend on it.
    (p.width, p.height) = page_places.document;
    for (m, _) in master_pages.iter().zip(&places.list).filter(|x| !x.1.repeated) {
        let master_def = o.master(m, &mut p);
        p.masters.push(master_def);
    }
    if styles.path(&["office:master-styles"]).is_some_and(|m| m.all_items("style:handout-master").chain(master_pages.iter().filter_map(|m| m.child("presentation:notes"))).any(|n| n.elems().any(is_drawn))) {
        p.warnings.insert("las formas dibujadas en los patrones de notas y de documentos se pierden".into());
    }
    if p.masters.is_empty() {
        let master_def = o.master(&El::new("style:master-page"), &mut p);
        p.masters.push(Master { name: ooxml::word("Predeterminado").into(), ..master_def });
    }
    p.margins = super::page_sizes::margins(styles, master_pages.first().copied());
    if clamped {
        p.warnings.insert("el tamaño de la página no cabe en el motor y se ha ajustado".into());
    }
    if let Some((m, n)) = master_pages.first().and_then(|m| Some((m, m.child("presentation:notes")?))) {
        let layout = n.attr("style:page-layout-name").and_then(|n| styles.path(&["office:automatic-styles"])?.all_items("style:page-layout").find(|l| l.attr("style:name") == Some(n))).and_then(|l| l.child("style:page-layout-properties"));
        let side = |k: &str| layout.and_then(|l| length(l.attr(k)?)).unwrap_or(0);
        let shown = pres_el.child("draw:page").and_then(|p| p.child("presentation:notes")?.attr("draw:style-name")).and_then(|n| o.auto_c.get(&("drawing-page", n))).and_then(|e| e.child("style:drawing-page-properties"));
        let text = m.attr("style:name").and_then(|n| o.common.get(&("presentation", format!("{n}-notes").as_str())).copied()).and_then(|e| e.child("style:text-properties"));
        let font = text.and_then(|t| t.attr("fo:font-family")).map(|f| f.trim_matches(['\'', '"']).to_string()).filter(|f| !f.is_empty());
        let decl = |of: Option<&El>, k: &str, quote: &str| of.and_then(|n| n.attr(quote)).and_then(|n| pres_el.all_items(k).find(|d| d.attr("presentation:name") == Some(n))).map(|d| d.text());
        let declared = |of: Option<&El>, usual: bool| super::notes_master::Declared {
            header: decl(of, "presentation:header-decl", "presentation:use-header-name"),
            footer: decl(of, "presentation:footer-decl", "presentation:use-footer-name"),
            date: match of.and_then(|n| n.attr("presentation:use-date-time-name")).and_then(|n| Some((n, dates.get(n)?))) {
                Some((_, Some(s))) => Some(super::notes_master::Date::Fixed(s.clone())),
                Some((n, None)) => Some(super::notes_master::Date::Auto(formats.get(n).copied().unwrap_or(super::dates::DATE))),
                // Before it was declared, ours was today's.
                None => usual.then_some(super::notes_master::Date::Auto(super::dates::DATE)),
            },
        };
        let size = (side("fo:page-width"), side("fo:page-height"));
        let first = pres_el.child("draw:page").and_then(|p| p.child("presentation:notes"));
        let notes = super::notes_master::from_odf(n, size, shown, text, font, declared(first, o.ours));
        let handout = styles.path(&["office:master-styles"]).and_then(|m| m.child("style:handout-master")).map(|h| {
            let shown = h.attr("draw:style-name").and_then(|n| o.auto_e.get(&("drawing-page", n))).and_then(|e| e.child("style:drawing-page-properties"));
            super::notes_master::from_odf(h, size, shown, None, None, declared(Some(h), false)).or_of(&notes, shown)
        });
        p.notes_master = Some(notes.with_handout(handout));
    }
    for (i, pg) in pres_el.all_items("draw:page").enumerate() {
        if i >= 5000 {
            p.warnings.insert("solo se convierten las primeras 5000 diapositivas".into());
            break;
        }
        let (master, size) = page_places.pages.get(i).copied().unwrap_or_default();
        let mut l = Slide { master, size, name: pg.attr("draw:name").filter(|n| !is_auto_name(n) && pg.attr("ro:title") != Some(n)).map(String::from), section: pg.attr("ro:section").map(|s| s.chars().take(200).collect()), show_master_shapes: true, own: ppt_kept::from_odf(&ppt_kept::SLIDE, pg.attr("ro:ppt")), ..Default::default() };
        let mut morph = None;
        if let Some(e) = pg.attr("draw:style-name").and_then(|n| o.auto_c.get(&("drawing-page", n))) {
            let dp = e.child("style:drawing-page-properties");
            let a = |k: &str| dp.and_then(|d| d.attr(k));
            morph = a("ro:morph").map(|by| ["byWord", "byChar"].into_iter().find(|b| *b == by).unwrap_or("byObject").to_string());
            l.hidden = matches!(a("presentation:visibility"), Some("hidden"));
            l.show_master_shapes = !matches!(a("presentation:background-objects-visible"), Some("false"));
            if a("presentation:background-visible") != Some("false") {
                l.background = o.page_fill(&[e], "style:drawing-page-properties", &mut p).filter(|f| *f != Fill::Nothing);
            }
            l.transition = transition_from_smil(a("smil:type"), a("smil:subtype"), a("smil:direction"), a("smil:fadeColor"));
            if let Some(t) = &mut l.transition {
                t.dur_ms = match a("presentation:transition-speed") {
                    Some("slow") => Some(1000),
                    Some("fast") => Some(500),
                    Some(_) => Some(750),
                    None => None,
                };
            }
            if let Some(h) = dp.and_then(|d| d.child("presentation:sound")).and_then(|s| s.attr("xlink:href")) {
                let name = super::media::file_name(h);
                match internal_part(&super::media::unhref(h), &o.zip.borrow().names) {
                    Some(x) => {
                        let t = l.transition.get_or_insert_with(Default::default);
                        (t.sound, t.sound_loops) = (Some((p.sound(&x, &name), name)), a("ro:sound-loops") == Some("true"));
                    }
                    None => _ = p.warnings.insert("los sonidos que están fuera del archivo no se convierten".into()),
                }
            }
            if a("presentation:transition-type") == Some("automatic") {
                let auto = a("presentation:duration").and_then(duration_ms).unwrap_or(0);
                l.transition.get_or_insert_with(|| Transition::default()).auto_ms = Some(auto);
            }
            if a("ro:sound-ends") == Some("true") {
                l.transition.get_or_insert_with(Transition::default).sound_ends = true;
            }
            if a("ro:click") == Some("false") {
                l.transition.get_or_insert_with(Transition::default).no_click = true;
            }
            if let Some(v) = a("ro:clicks") {
                l.transition.get_or_insert_with(Transition::default).clicks = super::media::clicks_from_odp(v);
            }
            // Footer, date and number that the master shows on this slide.
            let master_def = p.masters.get(master).cloned().unwrap_or_default();
            for (k, class) in [("presentation:display-date-time", Class::Date), ("presentation:display-footer", Class::Footer), ("presentation:display-page-number", Class::Number)] {
                if a(k) != Some("true") {
                    continue;
                }
                let place = master_def.shapes.iter().find(|f| f.placeholder.is_some_and(|m| m.class == class));
                if place.is_none() && class == Class::Footer && pg.attr("presentation:use-footer-name").and_then(|n| o.footers.get(n)).is_some_and(|t| !t.0.trim().is_empty()) {
                    p.warnings.insert("el pie de las diapositivas cuyo patrón no tiene sitio para él se pierde".into());
                }
                if let Some(mut f) = place.cloned() {
                    if class == Class::Footer {
                        let t = pg.attr("presentation:use-footer-name").and_then(|n| o.footers.get(n)).cloned().unwrap_or_default();
                        let (t, fields) = t;
                        // The master's frame may hold its own text instead of the field.
                        let own = f.text.as_ref().is_some_and(|c| c.paragraphs.iter().any(|p| !p.text().trim().is_empty()));
                        if t.is_empty() && !own {
                            continue;
                        }
                        if !t.is_empty() {
                            f.text = Some(with_run(f.text, |c| Run::Text(t.clone(), c)));
                            if let (Some(s), Some(p)) = (fields, f.text.as_mut().and_then(|b| b.paragraphs.first_mut())) {
                                if let Some(Run::Text(_, c)) = p.runs.first().cloned() {
                                    p.runs = super::fields::read(&s, &t, &c);
                                }
                            }
                        }
                    }
                    if class == Class::Date {
                        let field = f.text.as_ref().is_some_and(|c| c.paragraphs.iter().flat_map(|p| &p.runs).any(|t| matches!(t, Run::Field(..))));
                        // A fixed date or the current one (also when the master's frame is empty). Without
                        // a declaration there is only the text the master may have.
                        let body = match pg.attr("presentation:use-date-time-name").and_then(|n| dates.get(n)) {
                            Some(Some(t)) if !t.trim().is_empty() => Some(with_run(f.text.clone(), |c| Run::Text(t.clone(), c))),
                            // Each slide may have a format of its own.
                            Some(None) if field => {
                                if let (Some(f0), Some(t)) = (pg.attr("presentation:use-date-time-name").and_then(|n| formats.get(n)), &mut f.text) {
                                    t.paragraphs.iter_mut().flat_map(|p| &mut p.runs).for_each(|r| if let Run::Field(Field::Date(n) | Field::Hour(n), ..) = r { *n = *f0 });
                                }
                                None
                            }
                            None if !field && f.text.as_ref().is_some_and(|c| c.paragraphs.iter().any(|p| !p.text().trim().is_empty())) => None,
                            None | Some(Some(_)) => continue,
                            Some(None) => (!field).then(|| with_run(f.text.clone(), |c| Run::Field(Field::Date(pg.attr("presentation:use-date-time-name").and_then(|n| formats.get(n)).copied().unwrap_or(super::dates::DATE)), String::new(), c))),
                        };
                        if body.is_some() {
                            f.text = body;
                        }
                    }
                    f.empty = false;
                    l.shapes.push(f);
                }
            }
        }
        // The transition can also come in the page's animation: next to the sequence of the effects,
        // which have wipes of their own.
        if let Some(f) = pg.all_items("anim:par").flat_map(|a| a.all_items("anim:par")).find_map(|a| a.child("anim:transitionFilter")) {
            let t = transition_from_smil(f.attr("smil:type"), f.attr("smil:subtype"), f.attr("smil:direction"), f.attr("smil:fadeColor"));
            if let Some(mut t) = t {
                t.dur_ms = f.attr("smil:dur").and_then(duration_ms).or(l.transition.as_ref().and_then(|x| x.dur_ms));
                t.auto_ms = l.transition.as_ref().and_then(|x| x.auto_ms);
                t.no_click = l.transition.as_ref().is_some_and(|x| x.no_click);
                (t.sound, t.clicks, t.sound_loops, t.sound_ends) = l.transition.take().map(|x| (x.sound, x.clicks, x.sound_loops, x.sound_ends)).unwrap_or_default();
                l.transition = Some(t);
            }
        }
        if let (Some(by), Some(t)) = (morph, l.transition.as_mut().filter(|t| t.name == "fade" && t.attrs.is_empty())) {
            (t.name, t.attrs) = ("morph".into(), vec![("option".into(), by)]);
        }
        let master_def = p.masters.get(master).cloned().unwrap_or_default();
        let mut shapes = vec![];
        o.paras.borrow_mut().clear();
        o.shapes(pg, Scope::Content, &mut p, &mut shapes, 0);
        // After the shapes: effects can name their paragraphs.
        let (animaciones, approx) = super::animations::from_odp(pg, &mut super::animations::OdpNames {
            shape: &|s| o.id(s),
            para: &|s| o.paras.borrow().get(s).copied(),
            sound: &mut |h| internal_part(&super::media::unhref(h), &o.zip.borrow().names).map(|x| p.sound(&x, &super::media::file_name(h))),
            ours: o.ours,
        });
        l.animations = animaciones;
        if approx {
            p.warnings.insert("algunas animaciones se cambian por la más parecida".into());
        }
        resolve_links(&mut shapes);
        for f in &mut shapes {
            super::model::shrink(f, &master_def);
            super::model::links_as_text(f, &master_def);
            inherit_fit(f, &master_def);
        }
        // What the master shows is behind what is drawn on the slide.
        let titles = shapes.iter().take_while(|f| f.placeholder.is_some()).count();
        shapes.splice(titles..titles, std::mem::take(&mut l.shapes));
        // There may be thousands of slides, each with its spare room.
        shapes.shrink_to_fit();
        l.shapes = shapes;
        l.comments = super::comments::from_odf(pg);
        if let Some(n) = pg.child("presentation:notes") {
            if n.elems().any(is_drawn) {
                p.warnings.insert("las formas dibujadas en las páginas de notas se pierden".into());
            }
            for fr in n.all_items("draw:frame").filter(|f| f.attr("presentation:class") == Some("notes")) {
                if let Some(tb) = fr.child("draw:text-box") {
                    let b = Base { string: vec![], list: None, scope: Scope::Content, body: None, aligned: None };
                    l.notes.extend(o.paragraphs(tb, &b));
                }
            }
        }
        p.slides.push(l);
    }
    if p.slides.is_empty() {
        p.slides.push(Slide { show_master_shapes: true, ..Default::default() });
    }
    let names: Vec<Option<&str>> = pres_el.all_items("draw:page").map(|pg| pg.attr("draw:name")).collect();
    p.empty_sections = super::sections::read(pres_el, &names, &mut p.slides);
    p.show = super::show::from_odp(pres_el, &names, o.ours);
    // What the placeholders do not say is in the styles of their master, which take it from here.
    p.lang = ["graphic", "presentation"].iter().filter_map(|k| o.default.get(k)?.child("style:text-properties")).find_map(|t| Lang::from_odf(t.attr("fo:language"), t.attr("fo:country"), t.attr("style:rfc-language-tag")));
    super::language::settle(&mut p);
    super::auto_color::settle(&mut p, &mut |h| o.zip.borrow_mut().read(h));
    p.scale.unit = o.unit.get().unwrap_or_default();
    Ok(p)
}

/// End of a connector glued to a shape without saying at which point.
const NO_POINT: u32 = u32::MAX;
/// Plus the identifier of one of the shape's own points.
const OWN_POINT: u32 = 1 << 31;

/// The connection that a glue point says, until its shape is known (`resolve_links`).
pub(crate) fn connection(point: Option<&str>) -> u32 {
    match point.and_then(|v| v.trim().parse::<u32>().ok()) {
        Some(k @ 0..=3) => [0, 3, 2, 1][k as usize],
        // One of its own: which one, once the shape is known.
        Some(k) if k < NO_POINT - OWN_POINT => OWN_POINT + k,
        _ => NO_POINT,
    }
}
/// Gives a connection point to the ends that lack one (the nearest side of the shape) and removes
/// those that point to a shape that is not on the page. One glued to a point that the file does not
/// describe, as those that the shapes of LibreOffice have, gets one of its own where it is.
pub(crate) fn resolve_links(shapes: &mut [Shape]) {
    type Site = (Rect, Vec<(u32, f64, f64)>, f64);
    fn bboxes(v: &[Shape], m: &mut HashMap<u32, Site>) {
        for f in v {
            if let Some(i) = f.id {
                m.insert(i, (f.bbox, f.glue.clone(), super::connectors::out_of(f)));
            }
            if let Kind::Group(h) = &f.kind {
                bboxes(h, m);
            }
        }
    }
    fn continues(v: &mut [Shape], m: &mut HashMap<u32, Site>) {
        for f in v {
            if let Kind::Group(h) = &mut f.kind {
                continues(h, m);
            }
            let lines = f.link.map_or([0.; 2], |l| [l.begin, l.end].map(|e| e.and_then(|e| m.get(&e.0)).map_or(0., |s| s.2)));
            super::connectors::settle(f, lines);
            let spaced = super::connectors::spaced(f);
            let Some(en) = f.link else {
                if !super::connectors::routed(f) {
                    super::connectors::bend(f, [0.; 2]);
                }
                continue;
            };
            let (a, b) = f.bbox.ends();
            let mut fix_end = |l: Option<(u32, u32)>, p: (f64, f64)| -> Option<(u32, u32)> {
                let (id, idx) = l?;
                let (c, glue, _) = m.get_mut(&id)?;
                if let Some(k) = (idx & OWN_POINT != 0 && idx != NO_POINT).then(|| super::glue::by_id(glue, idx - OWN_POINT)).flatten() {
                    return Some((id, k));
                }
                if idx < OWN_POINT {
                    return Some((id, idx));
                }
                if let Some(k) = (idx != NO_POINT).then(|| super::glue::put(glue, c.part_of(p)?)).flatten() {
                    return Some((id, k));
                }
                let d = |k: u32| c.connection(k).map_or(f64::MAX, |q| (q.0 - p.0).powi(2) + (q.1 - p.1).powi(2));
                Some((id, (0..4).min_by(|x, y| d(*x).total_cmp(&d(*y))).unwrap_or(0)))
            };
            let new = Link { begin: fix_end(en.begin, a), end: fix_end(en.end, b) };
            f.link = (new.begin.is_some() || new.end.is_some()).then_some(new);
            if let (true, Some((a, _)), Some((b, _))) = (spaced, new.begin, new.end) {
                super::connectors::keep_away(f, &m[&a].0, &m[&b].0);
            }
            if !super::connectors::routed(f) {
                super::connectors::orient(f);
                super::connectors::bend(f, lines);
            }
        }
    }
    if !shapes.iter().any(|f| f.link.is_some() || !f.extras.is_empty() || matches!(f.kind, Kind::Group(_))) {
        return;
    }
    let mut m = HashMap::new();
    bboxes(shapes, &mut m);
    continues(shapes, &mut m);
    fn put(v: &mut [Shape], m: &HashMap<u32, Site>) {
        for f in v {
            if let Some(s) = f.id.and_then(|i| m.get(&i)).filter(|s| s.1.len() > f.glue.len()) {
                f.glue = s.1.clone();
            }
            if let Kind::Group(h) = &mut f.kind {
                put(h, m);
            }
        }
    }
    put(shapes, &m);
}

/// LibreOffice calls unnamed slides `pageN`.
pub(super) fn is_auto_name(n: &str) -> bool {
    n.strip_prefix("page").is_some_and(|r| r.parse::<u32>().is_ok())
}

pub fn unquote(s: &str) -> String {
    s.split(',').next().unwrap_or("").trim().trim_matches(|c| c == '\'' || c == '"').to_string()
}

/// ODF length (`2.5cm`, `10mm`, `12pt`, `1in`) in EMU.
pub fn length(s: &str) -> Option<Emu> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let v: f64 = s[..i].trim().parse().ok().filter(|v: &f64| v.is_finite())?;
    let f = match &s[i..] {
        "cm" => CM,
        "mm" => CM / 10.,
        "in" | "inch" => 914_400.,
        "pt" => PT,
        "pc" => PT * 12.,
        "px" => 9525.,
        "" => CM / 100.,
        _ => return None,
    };
    // To the nearest one: cut short, a length would lose a bit each time it is saved.
    Some((v * f).clamp(-1e12, 1e12).round() as Emu)
}

fn pct(s: &str) -> Option<f32> {
    s.trim().strip_suffix('%')?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

pub fn color(s: &str) -> Option<u32> {
    crate::theme_color::parse(s)
}

/// `PT3S`, `PT0.5S`, `1s`, `0.75s`, `PT1M2S`.
pub fn duration_ms(s: &str) -> Option<u32> {
    Some(duration(s)? as u32)
}
/// The same, also of less than a millisecond.
pub fn duration(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Some(r) = s.strip_prefix("PT").or(s.strip_prefix("P0DT")) {
        let mut ms = 0f64;
        let mut n = String::new();
        for c in r.chars() {
            match c {
                'H' => ms += n.parse::<f64>().ok()? * 3_600_000.,
                'M' => ms += n.parse::<f64>().ok()? * 60_000.,
                'S' => ms += n.parse::<f64>().ok()? * 1000.,
                _ => {
                    n.push(c);
                    continue;
                }
            }
            n.clear();
        }
        return Some(ms.clamp(0., 3.6e6));
    }
    let (v, f) = if let Some(v) = s.strip_suffix("ms") { (v, 1.) } else if let Some(v) = s.strip_suffix('s') { (v, 1000.) } else { (s, 1000.) };
    v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v * f).clamp(0., 3.6e6))
}

/// ODF angle in degrees (without a unit, tenths of a degree as LibreOffice used to write).
pub(crate) fn degrees(s: &str) -> f64 {
    let s = s.trim();
    let v = |x: &str| x.trim().parse::<f64>().unwrap_or(0.);
    if let Some(x) = s.strip_suffix("deg") {
        v(x)
    } else if let Some(x) = s.strip_suffix("grad") {
        v(x) * 0.9
    } else if let Some(x) = s.strip_suffix("rad") {
        v(x).to_degrees()
    } else {
        v(s) / 10.
    }
}

/// Those of the ends of an arc, which without a unit have always been degrees.
fn arc_degrees(s: &str) -> f64 {
    s.trim().parse().ok().filter(|v: &f64| v.is_finite()).unwrap_or_else(|| degrees(s))
}

/// First value of a property attribute along the style chain.
fn prop<'x>(c: &[&'x El], kind: &str, k: &str) -> Option<&'x str> {
    c.iter().find_map(|e| {
        e.child(kind).and_then(|p| p.attr(k)).or_else(|| if kind == "style:graphic-properties" { e.child("loext:graphic-properties").and_then(|p| p.attr(k)) } else { None })
    })
}

/// `draw:id` or `xml:id` of a shape.
fn id_odf(e: &El) -> Option<&str> {
    e.attr("draw:id").or(e.attr("xml:id")).filter(|i| !i.is_empty())
}

/// Paragraphs of a shape's text in order, with their `xml:id` or `text:id` (nested shapes and
/// tables are not its text).
fn text_paragraphs<'e>(e: &'e El, o: &mut Vec<Option<&'e str>>, depth: usize) {
    if depth > 12 || o.len() >= super::MAX_PARAGRAPHS {
        return;
    }
    for c in e.elems() {
        match &*c.n {
            "text:p" | "text:h" => o.push(c.attr("xml:id").or(c.attr("text:id")).filter(|i| !i.is_empty())),
            "draw:text-box" | "text:list" | "text:list-item" | "text:list-header" => text_paragraphs(c, o, depth + 1),
            _ => {}
        }
    }
}

/// What a `draw:stroke-dash` is, for a line of this width.
pub(crate) fn dash_of<'a>(attr: &dyn Fn(&str) -> Option<&'a str>, width: Emu) -> DashStyle {
    // Those of a line of no width are as if it had the least one.
    let width = if width <= 0 { 9525 } else { width };
    let n1 = attr("draw:dots1").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let n2 = attr("draw:dots2").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let len = |k: &str| attr(k).map(|v| pct(v).map(|p| p as f64 / 100. * width as f64).or(length(v).map(|m| m as f64)).unwrap_or(0.)).unwrap_or(0.);
    // Those without a length are dots; how many go first does not matter.
    let w = width.max(1) as f64;
    let one = |n: u32, k: &str| (n > 0).then(|| (n, if attr(k).is_some() { len(k) / w } else { 1. }));
    let v: Vec<(u32, f64)> = [one(n1, "draw:dots1-length"), one(n2, "draw:dots2-length")].into_iter().flatten().collect();
    let long = v.iter().map(|x| x.1).fold(0., f64::max);
    let dots = v.iter().find(|x| x.1 < long * 0.6).map_or(0, |x| x.0);
    let gap = len("draw:distance") / w;
    match ooxml::dash::own_of(long, gap).filter(|_| dots == 0) {
        Some((a, b)) => DashStyle::Own(a, b),
        None => nearest_dash(dots, long, gap),
    }
}

impl<'a, 'b> Odp<'a, 'b> {
    /// Remembers the named paragraphs of a shape; such a shape gets a number if it had none.
    fn paragraph_ids(&self, e: &El, f: &mut Shape) {
        let mut v = vec![];
        text_paragraphs(e, &mut v, 0);
        let Some(first) = v.iter().flatten().next() else { return };
        let id = *f.id.get_or_insert_with(|| self.id(&format!("\u{1}{first}")));
        let mut m = self.paras.borrow_mut();
        for (k, p) in v.iter().enumerate() {
            if let Some(p) = p {
                m.insert(p.to_string(), (id, k as u32));
            }
        }
    }
    /// Number of an ODF id (the same for whoever defines it and whoever names it).
    fn id(&self, s: &str) -> u32 {
        let mut m = self.ids.borrow_mut();
        let n = m.len() as u32 + 1;
        *m.entry(s.to_string()).or_insert(n)
    }
    fn style(&self, family: &str, n: &str, style_scope: Scope) -> Option<&'a El> {
        let auto = if style_scope == Scope::Content { &self.auto_c } else { &self.auto_e };
        auto.get(&(family, n)).or_else(|| self.common.get(&(family, n))).copied()
    }
    /// The style, its parents and the family's default. `all` false: only the style itself.
    fn string(&self, family: &str, n: Option<&str>, style_scope: Scope, all: bool) -> Vec<&'a El> {
        let mut v = vec![];
        let mut e = n.and_then(|n| self.style(family, n, style_scope));
        while let Some(x) = e {
            v.push(x);
            if !all || v.len() > 20 {
                break;
            }
            e = x.attr("style:parent-style-name").and_then(|p| self.common.get(&(family, p)).copied());
        }
        if all {
            // LibreOffice writes one for both kinds of objects.
            if let Some(d) = self.default.get(family).or_else(|| self.default.get("graphic").filter(|_| family == "presentation")) {
                v.push(d);
            }
        }
        v
    }
    /// Whether it is a style with a name, and not one of a shape alone.
    fn named(&self, family: &str, e: &El) -> bool {
        e.attr("style:name").and_then(|n| self.common.get(&(family, n))).is_some_and(|c| std::ptr::eq(*c, e))
    }
    /// The same chain and the space around the text when nobody says it. A shape with no named style
    /// has `standard`, and LibreOffice puts its own if the file does not have one.
    fn based(&self, family: &str, chain: &[&'a El]) -> (Vec<&'a El>, [Emu; 4]) {
        let mut v = chain.to_vec();
        if family != "graphic" || chain.iter().any(|e| self.named(family, e)) {
            return (v, [0; 4]);
        }
        let Some(s) = self.common.get(&("graphic", "standard")) else { return (v, [90_000, 45_000, 90_000, 45_000]) };
        v.insert(v.iter().position(|e| e.is("style:default-style")).unwrap_or(v.len()), s);
        (v, [0; 4])
    }
    fn list(&self, n: &str, style_scope: Scope) -> Option<&'a El> {
        let a = if style_scope == Scope::Content { 0 } else { 1 };
        self.lists.get(&(a, n)).or_else(|| self.lists.get(&(2, n))).copied()
    }

    fn bullet_pictures(&mut self, e: &'a El, depth: usize, p: &mut Pres) {
        if e.is("text:list-level-style-image") {
            if let Some((h, part)) = e.attr("xlink:href").and_then(|h| Some((h, self.picture(h)?))) {
                self.bullets.insert(h, p.middle(&part));
            }
        } else if depth < 8 {
            e.elems().for_each(|h| self.bullet_pictures(h, depth + 1, p));
        }
    }

    /// What only PowerPoint says, in the nearest of the styles that says something. Not in those of a master.
    fn own(&self, rule: &'static Rule, c: &[&'a El], kind: &str, common: bool) -> Own {
        let masters = |e: &El| e.attr("style:family").and_then(|f| Some((f, e.attr("style:name")?))).is_some_and(|(f, n)| (f == "presentation" || n == "standard") && self.named(f, e));
        if !self.kept {
            return None;
        }
        let s = c.iter().find_map(|e| Some((e, e.child(kind)?.attr("ro:ppt")?)).filter(|x| common || !masters(x.0)))?.1;
        self.owns.borrow_mut().entry(s).or_insert_with(|| ppt_kept::from_odf(rule, Some(s))).clone()
    }
    /// What a click on something with this link does, with how it is.
    fn click(&self, link: Option<String>, e: &El) -> Option<String> {
        super::links::ways_from_odf(link, e, &mut |h| self.sounds.get(h).copied())
    }

    fn fill(&self, c: &[&El], kind: &str, p: &mut Pres) -> Option<Fill> {
        self.fill_or(c, kind, p, None)
    }
    /// That of the background of a page, which has its size.
    fn page_fill(&self, c: &[&El], kind: &str, p: &mut Pres) -> Option<Fill> {
        let mut f = self.fill(c, kind, p)?;
        match &mut f {
            Fill::Gradient(g) => g.circle_from_odf(p.width, p.height),
            Fill::Image { tile: Some(t), .. } => _ = super::pictures::parts(t, &Rect { w: p.width, h: p.height, ..Default::default() }, |k| prop(c, kind, k)),
            _ => {}
        }
        Some(f)
    }
    /// The same, with the kind of fill if nobody says it.
    fn fill_or(&self, c: &[&El], kind: &str, p: &mut Pres, unsaid: Option<&str>) -> Option<Fill> {
        let alpha = prop(c, kind, "draw:opacity").and_then(pct).map_or(1., |v| (v / 100.).clamp(0., 1.));
        let veil = prop(c, kind, "draw:opacity-name").and_then(|n| self.objects.get(&("draw:opacity", n)));
        let fill = self.opaque_fill(c, kind, p, alpha, unsaid)?;
        Some(match (fill, veil) {
            (Fill::Solid(q), Some(v)) => Fill::Gradient(see_through(v, q.rgb)),
            (Fill::Gradient(mut g), Some(v)) => {
                self::veil(&mut g, see_through(v, 0));
                Fill::Gradient(g)
            }
            (f, _) => f,
        })
    }

    /// A square, rectangular or elliptical gradient as it says it: its style, its angle in degrees, its centre
    /// and its border in per cent.
    fn way_it_runs(&self, c: &[&El]) -> Option<String> {
        let of = |k: &str, kind| prop(c, "style:graphic-properties", k).and_then(|n| self.objects.get(&(kind, n)));
        let g = if prop(c, "style:graphic-properties", "draw:fill") == Some("gradient") { of("draw:fill-gradient-name", "draw:gradient") } else { of("draw:opacity-name", "draw:opacity") }?;
        let style = g.attr("draw:style").filter(|s| matches!(*s, "square" | "rectangular" | "ellipsoid"))?;
        let n = |k: &str, d: f32| g.attr(k).and_then(pct).unwrap_or(d).clamp(0., 100.);
        Some(format!("{style} {} {} {} {}", degrees(g.attr("draw:angle").unwrap_or("0")).rem_euclid(360.), n("draw:cx", 50.), n("draw:cy", 50.), n("draw:border", 0.)))
    }

    fn opaque_fill(&self, c: &[&El], kind: &str, p: &mut Pres, alpha: f32, unsaid: Option<&str>) -> Option<Fill> {
        Some(match prop(c, kind, "draw:fill").or(unsaid)? {
            "none" => Fill::Nothing,
            "solid" => Fill::Solid(Color { rgb: prop(c, kind, "draw:fill-color").and_then(color).unwrap_or(0x729FCF), alpha, auto: false }),
            "gradient" => {
                let Some(g) = prop(c, kind, "draw:fill-gradient-name").and_then(|n| self.objects.get(&("draw:gradient", n))) else {
                    return Some(Fill::Solid(Color { rgb: prop(c, kind, "draw:fill-color").and_then(color).unwrap_or(0x729FCF), alpha, auto: false }));
                };
                Fill::Gradient(gradient(g, alpha))
            }
            "bitmap" => {
                let img = prop(c, kind, "draw:fill-image-name").and_then(|n| self.objects.get(&("draw:fill-image", n))).and_then(|i| i.attr("xlink:href"));
                match img.and_then(|h| self.picture(h)) {
                    Some(h) => {
                        let own = self.zip.borrow_mut().natural_size(&h);
                        let tile = super::pictures::from_odf(&|k| prop(c, kind, k).map(String::from), own);
                        let pattern = tile.as_ref().filter(|t| alpha > 0.999 && super::pictures::of_pattern(t)).and_then(|_| self.zip.borrow_mut().as_pattern(&h, own));
                        Fill::Image { middle: p.middle(pattern.as_ref().unwrap_or(&h)), tile, alpha }
                    }
                    None => Fill::Nothing,
                }
            }
            "hatch" => {
                let background = (prop(c, kind, "draw:fill-hatch-solid") == Some("true")).then(|| Color { rgb: prop(c, kind, "draw:fill-color").and_then(color).unwrap_or(0x729FCF), alpha, auto: false });
                match prop(c, kind, "draw:fill-hatch-name").and_then(|n| self.objects.get(&("draw:hatch", n))) {
                    Some(h) => Fill::Trama(super::hatch::from_odf(h, background)),
                    None => Fill::Solid(Color { rgb: 0x808080, alpha, auto: false }),
                }
            }
            _ => return None,
        })
    }

    fn line(&self, said: &LineSaid, unsaid: Option<&str>) -> Option<Line> {
        let stroke = said.stroke.or(unsaid)?;
        if stroke == "none" {
            return Some(Line::default());
        }
        let alpha = said.opacity.and_then(|v| pct(v).map(|p| p / 100.).or_else(|| v.parse().ok())).unwrap_or(1f32).clamp(0., 1.);
        let col = Color { rgb: said.color.and_then(color).unwrap_or(0x3465A4), alpha, auto: false };
        let width = said.width.and_then(length).filter(|w| *w >= 0).unwrap_or(0).min(20 * 12_700 * 100);
        let dash = if stroke == "dash" {
            match said.dash.and_then(|n| self.objects.get(&("draw:stroke-dash", n))) {
                Some(d) => dash_of(&|k| d.attr(k), width),
                None => DashStyle::Dash,
            }
        } else {
            DashStyle::Solid
        };
        let arrowhead = |n: Option<&str>| n.filter(|n| !n.is_empty()).map(|n| self.arrowhead(n));
        // As LibreOffice writes them, two, three or five times the line, which counts as 0.07 cm at least.
        let head = |w: Option<&str>| {
            let times = w.and_then(length).filter(|w| *w > 0).map_or(3., |w| w as f64 / width.max(MIN_HEADED) as f64);
            [if times < 2.5 { -1 } else if times > 4. { 1 } else { 0 }; 2]
        };
        let (begin, end) = (arrowhead(said.heads[0].name), arrowhead(said.heads[1].name));
        let heads = [begin.map_or([0; 2], |_| head(said.heads[0].width)), end.map_or([0; 2], |_| head(said.heads[1].width))];
        let cap = said.cap.and_then(|v| CAPS.iter().position(|x| x.1 == v)).map(|c| c as u8);
        let join = said.join.and_then(|v| JOINS.iter().position(|x| *x == v)).map(|c| c as u8);
        Some(Line { color: Some(col), width, dash, begin, end, heads, cap, join, double: false })
    }

    /// How a dimension line says its length.
    fn measure_look(&self, c: &[&El]) -> MeasureLook {
        let g = |k: &str| prop(c, "style:graphic-properties", k);
        let decimals = g("draw:decimal-places").and_then(|v| v.trim().parse::<u8>().ok());
        let distance = match g("draw:line-distance") {
            Some(v) => length(v).unwrap_or(0),
            // The versions that drew it over the points did not say it.
            None if self.ours => 0,
            None => 288_000,
        };
        let distance = if super::measured::is_below(g) { -distance } else { distance };
        let unit = Some(g("draw:unit").and_then(Unit::read).unwrap_or_default());
        MeasureLook {
            decimals: decimals.unwrap_or(2).min(MeasureLook::MOST_DECIMALS),
            unit: unit.filter(|u| self.unit.get().is_some_and(|x| x != *u)),
            show_unit: g("draw:show-unit") == Some("true"),
            place: match g("draw:measure-vertical-align") {
                Some("center") => MeasurePlace::Middle,
                Some("below") => MeasurePlace::Below,
                _ => MeasurePlace::Above,
            },
            distance: (distance as f32 / 12_700.).clamp(-MeasureLook::FARTHEST, MeasureLook::FARTHEST),
        }
    }

    /// That of the data style of a field.
    fn date_format(&self, e: &El) -> Option<u8> {
        self.data.get(e.attr("style:data-style-name")?).copied()
    }

    fn arrowhead(&self, n: &str) -> ArrowHead {
        let d = self.objects.get(&("draw:marker", n)).and_then(|m| m.attr("draw:display-name")).unwrap_or(n).to_ascii_lowercase();
        if d.contains("circle") || d.contains("oval") {
            ArrowHead::Oval
        } else if d.contains("square") || d.contains("diamond") {
            ArrowHead::Diamond
        } else if d.contains("line") || d.contains("open") {
            ArrowHead::Arrow
        } else if d.contains("concave") || d.contains("stealth") {
            ArrowHead::Stealth
        } else {
            ArrowHead::Triangle
        }
    }

    fn master(&self, m: &El, p: &mut Pres) -> Master {
        let name = m.attr("style:name").unwrap_or(ooxml::word("Predeterminado"));
        let visible = m.attr("style:display-name").map(String::from).unwrap_or_else(|| decode(name));
        let mut master_def = Master { name: visible, own: ppt_kept::from_odf(&ppt_kept::MASTER, m.attr("ro:ppt")), ..Default::default() };
        if let Some(e) = m.attr("draw:style-name").and_then(|n| self.style("drawing-page", n, Scope::Styles)) {
            master_def.background = self.page_fill(&[e], "style:drawing-page-properties", p);
        }
        // Old-style background, in the "-background" presentation style: LibreOffice shows it
        // whatever the page says.
        let c = self.string("presentation", Some(&format!("{name}-background")), Scope::Styles, true);
        if let Some(f) = self.page_fill(&c, "style:graphic-properties", p).filter(|f| master_def.background.is_none() || *f != Fill::Nothing) {
            master_def.background = Some(f);
        }
        let level = |suffix: &str| -> Level {
            let c = self.string("presentation", Some(&format!("{name}-{suffix}")), Scope::Styles, true);
            let mut n = para_props(&c);
            n.end = self.letter(&c);
            (n.own, n.end.own) = (self.own(&ppt_kept::NUMBERED, &c, "style:paragraph-properties", true), self.own(&ppt_kept::LETTERS, &c, "style:text-properties", true));
            n
        };
        master_def.title = level("title");
        master_def.subtitle = level("subtitle");
        // As it is written in its layout: with no bullet, what its style says of margins is said by each paragraph.
        (master_def.subtitle.bullet, master_def.subtitle.margin_left, master_def.subtitle.indent) = (Some(Bullet::Nothing), Some(0), Some(0));
        let list = self.string("presentation", Some(&format!("{name}-outline1")), Scope::Styles, true).iter().find_map(|e| e.child("style:graphic-properties")?.child("text:list-style"));
        master_def.body = (1..=9)
            .map(|i| {
                let mut n = level(&format!("outline{i}"));
                if let Some(l) = list {
                    let (v, margin, sang) = bullet(l, i - 1, self);
                    n.bullet = v.or(Some(Bullet::Nothing));
                    n.margin_left = margin.or(n.margin_left);
                    n.indent = sang.or(n.indent);
                }
                n
            })
            .collect();
        let c = self.string("graphic", Some("standard"), Scope::Styles, true);
        master_def.other = para_props(&c);
        master_def.other.end = self.letter(&c);
        master_def.other.own = self.own(&ppt_kept::NUMBERED, &c, "style:paragraph-properties", true);
        master_def.other.end.own = self.own(&ppt_kept::LETTERS, &c, "style:text-properties", true);
        // A drawing has no styles for a title or an outline: its letters, those of the theme too, are the ordinary ones,
        // and not those of the style LibreOffice writes for when there is no other.
        if !self.common.contains_key(&("presentation", &*format!("{name}-outline1"))) {
            for l in [&mut master_def.title, &mut master_def.subtitle].into_iter().chain(&mut master_def.body) {
                l.end.font = master_def.other.end.font.clone();
            }
        }
        // In PPTX what a level does not say is taken from the ordinary text, and here it is not.
        let (centred, before, after) = (!matches!(master_def.other.align, None | Some(Align::Left)), master_def.other.before.is_some(), master_def.other.after.is_some());
        for l in [&mut master_def.title, &mut master_def.subtitle].into_iter().chain(&mut master_def.body) {
            if centred {
                l.align.get_or_insert(if l.rtl == Some(true) { Align::Right } else { Align::Left });
            }
            if before {
                l.before.get_or_insert(Space::Pt(0.));
            }
            if after {
                l.after.get_or_insert(Space::Pt(0.));
            }
        }
        self.shapes(m, Scope::Styles, p, &mut master_def.shapes, 0);
        resolve_links(&mut master_def.shapes);
        if let Some(c) = m.path(&["loext:theme", "loext:theme-colors"]) {
            let one = |n: &str| c.all_items("loext:color").find(|x| x.attr("loext:name") == Some(n)).and_then(|x| x.attr("loext:color")).and_then(color);
            master_def.colors = Some(THEME.map(|(_, n, usual)| one(n).unwrap_or(usual)));
            let name = |k: &str| m.child("loext:theme").and_then(|t| t.attr(k)).unwrap_or("").chars().take(MAX_THEME_NAME).collect();
            master_def.theme = Some(["ro:colors", "ro:letters", "ro:headings", "ro:text"].map(name));
        }
        master_def
    }

    fn letter(&self, c: &[&'a El]) -> Char {
        let own = self.own(&ppt_kept::LETTERS, c, "style:text-properties", false);
        let t = "style:text-properties";
        let a = |k: &str| prop(c, t, k);
        // The nearest style that says one: LibreOffice names the family in those with a name, and only the font in the rest.
        let font = c.iter().filter_map(|e| e.child(t)).find_map(|p| p.attr("fo:font-family").map(unquote).or_else(|| p.attr("style:font-name").map(|n| self.fonts.get(n).cloned().unwrap_or_else(|| n.to_string())))).filter(|f| !f.is_empty());
        let alpha = a("loext:opacity").and_then(pct).map_or(1., |v| (v / 100.).clamp(0., 1.));
        // The nearest style that says something: a colour or the automatic one.
        let col = c.iter().find(|e| says_color(e).is_some()).and_then(|e| e.child(t)).filter(|p| p.attr("style:use-window-font-color") != Some("true"));
        let col = col.and_then(|p| color(p.attr("fo:color")?)).map(|rgb| Color { rgb, alpha: if alpha == 0. { 1. } else { alpha }, auto: false });
        let mut c = Char {
            font,
            size: font_size(c.iter().filter_map(|e| e.child(t)?.attr("fo:font-size")), None),
            bold: a("fo:font-weight").map(is_bold),
            italic: a("fo:font-style").map(|s| s != "normal"),
            underline: under(&a, None),
            strike: struck(&a, None),
            caps: match (a("fo:font-variant"), a("fo:text-transform")) {
                (Some("small-caps"), _) => Some(2),
                (_, Some("uppercase")) => Some(1),
                (None, None) => None,
                _ => Some(0),
            },
            spacing: a("fo:letter-spacing").and_then(|s| if s == "normal" { Some(0.) } else { length(s).map(|v| v as f32 / 12700.) }),
            fill: a("fo:background-color").and_then(color),
            color: col,
            base: a("style:text-position").map(rise),
            link: None,
            lang: Lang::from_odf(a("fo:language"), a("fo:country"), a("style:rfc-language-tag").map(String::from).or_else(|| Some(super::language::whole_tag(a("fo:language")?, Some(a("fo:script")?), a("fo:country"), None))).as_deref()),
            outline: a("style:text-outline").map(|v| v == "true").filter(|v| *v),
            shadow: a("fo:text-shadow").map(|v| v != "none"),
            asian: None,
            complex: None,
            more: None,
            own,
        };
        c.more = super::letters::from_odf(a, &c);
        c
    }

    fn shapes(&self, content: &El, style_scope: Scope, p: &mut Pres, o: &mut Vec<Shape>, depth: usize) {
        if depth > 30 {
            return;
        }
        for e in content.elems() {
            if o.len() > 20_000 {
                p.warnings.insert(super::TOO_MANY.into());
                return;
            }
            match &*e.n {
                "draw:g" => {
                    let mut children = vec![];
                    self.shapes(e, style_scope, p, &mut children, depth + 1);
                    if children.is_empty() {
                        continue;
                    }
                    let mut f = Shape::fresh(Kind::Group(vec![]));
                    f.name = e.attr("draw:name").unwrap_or("").into();
                    f.id = id_odf(e).map(|i| self.id(i));
                    f.click = self.click(super::links::from_listeners(e, &self.pages), e);
                    f.extras.extend(ppt_kept::object_from_odf(e.attr("ro:ppt")).map(|v| (super::extras::OWN.into(), v.to_string())));
                    labels(e, &mut f);
                    let style = self.string("graphic", e.attr("draw:style-name"), style_scope, true);
                    f.look.held = super::look::held_from_odf(prop(&style, "style:graphic-properties", "style:protect"));
                    f.look.decorative = prop(&style, "style:graphic-properties", "loext:decorative") == Some("true");
                    f.look.ratio = e.attr("ro:keep-ratio").map(|v| v == "true");
                    // LibreOffice only looks at that of each shape.
                    f.hidden = is_hidden(e) || children.iter().all(|c| c.hidden);
                    if f.hidden {
                        children.iter_mut().for_each(|c| c.hidden = false);
                    }
                    f.bbox = box_of(&children);
                    f.kind = Kind::Group(children);
                    o.push(f);
                }
                "draw:a" => {
                    let n = o.len();
                    self.shapes(e, style_scope, p, o, depth + 1);
                    let link = self.click(super::links::from_a(e, &self.pages), e);
                    o[n..].iter_mut().filter(|f| f.click.is_none()).for_each(|f| f.click = link.clone());
                }
                "dr3d:scene" => {
                    p.warnings.insert("los objetos 3D no se convierten".into());
                }
                "draw:control" if self.in_text => {
                    // Who reads the text knows what it is.
                    let mut f = Shape::fresh(Kind::Image { middle: usize::MAX, clip: [0.; 4] });
                    f.name = e.attr("draw:name").unwrap_or("").into();
                    f.id = id_odf(e).map(|i| self.id(i));
                    labels(e, &mut f);
                    f.bbox = odf_box(e);
                    o.push(f);
                }
                "draw:control" => {
                    p.warnings.insert("los controles no se convierten".into());
                }
                "draw:page-thumbnail" => {
                    p.warnings.insert("las miniaturas de otras páginas puestas en una diapositiva se pierden".into());
                }
                n if n.starts_with("draw:") && n != "draw:layer-set" => {
                    if let Some(mut f) = self.shape(e, style_scope, p) {
                        // Written as an ordinary one because of what it has of its own.
                        let foot = e.attr("ro:place").and_then(class_of).filter(|c| depth == 0 && f.placeholder.is_none() && matches!(c, Class::Footer | Class::Date | Class::Number));
                        f.placeholder = f.placeholder.or(foot.map(|class| Bookmark { class, idx: None }));
                        if let Some(Fill::Gradient(g)) = &mut f.fill {
                            // In ODF a gradient neither turns nor is mirrored with its shape.
                            let (w, h) = f.bbox.around();
                            g.circle_from_odf(w as Emu, h as Emu);
                            *g = g.in_shape(&f.bbox);
                            if let Some(e) = f.extras.iter_mut().find(|e| e.0 == super::extras::RUNS) {
                                // Said even if it is not turned: one chosen here does turn, so this is not for it.
                                g.stays = true;
                                e.1 = format!("{}|{}", e.1, g.runs());
                            }
                        }
                        o.push(f);
                    }
                }
                _ => {}
            }
        }
    }
    /// A picture, that may be outside of the file.
    fn picture(&self, h: &str) -> Option<String> {
        let inside = internal_part(h, &self.zip.borrow().names);
        inside.or_else(|| self.zip.borrow_mut().outside(crate::outside::of_odf(h), "png"))
    }
    /// The video or sound of a frame: LibreOffice puts a plugin in it, next to its picture.
    fn film(&self, e: &El, p: &mut Pres) -> Option<Box<super::media::Clip>> {
        let x = e.child("draw:plugin")?;
        let part = |h: &str| internal_part(h, &self.zip.borrow().names);
        let outside = |h: &str| self.zip.borrow_mut().outside(crate::outside::of_odf(h), super::media::kind_of(h, true));
        let Some(c) = x.attr("xlink:href").and_then(|h| part(h).or_else(|| Some(h).filter(|h| crate::outside::is_out(h)).and_then(outside))) else {
            p.warnings.insert("los vídeos y sonidos enlazados fuera del archivo se quedan en su imagen fija".into());
            return None;
        };
        let middle = p.middle(&c);
        let more = super::media::More::from_odp(x, &mut |h| part(h).filter(|h| h.to_ascii_lowercase().ends_with(".vtt")).map(|h| p.middle(&h)));
        Some(Box::new(super::media::Clip { middle, video: super::media::is_video(&p.media[middle].ext), play: super::media::Play::from_odp(x), more }))
    }

    fn shape(&self, e: &El, style_scope: Scope, p: &mut Pres) -> Option<Shape> {
        let class = e.attr("presentation:class").and_then(class_of);
        // In the master's notes and in handouts they are not needed.
        if matches!(class, Some(Class::SlideImage)) {
            return None;
        }
        let placeholder = class.map(|c| Bookmark { class: c, idx: None });
        let (family, est) = match e.attr("presentation:style-name") {
            Some(s) if class.is_some() => ("presentation", Some(s)),
            Some(s) if e.attr("draw:style-name").is_none() => ("presentation", Some(s)),
            _ => ("graphic", e.attr("draw:style-name")),
        };
        let string = self.string(family, est, style_scope, true);
        // Slide placeholders inherit from the master: only their automatic style counts.
        let auto = if style_scope == Scope::Content { &self.auto_c } else { &self.auto_e };
        let custom: Vec<&El> = if placeholder.is_some() && style_scope == Scope::Content { est.and_then(|n| auto.get(&(family, n)).copied()).into_iter().collect() } else { string.clone() };
        let mut f = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
        f.name = e.attr("draw:name").unwrap_or("").into();
        if let Some(l) = e.attr("draw:layer").filter(|l| style_scope == Scope::Content && !l.is_empty() && *l != "layout") {
            f.extras.push(("layer".into(), l.chars().take(200).collect()));
        }
        f.id = id_odf(e).map(|i| self.id(i));
        self.paragraph_ids(e, &mut f);
        f.placeholder = placeholder;
        f.hidden = is_hidden(e);
        if let Some(k) = display(e).filter(|k| matches!(*k, "screen" | "printer")) {
            f.extras.push((super::extras::DISPLAY.into(), k.into()));
        }
        labels(e, &mut f);
        if family == "graphic" {
            f.extras.extend(string.iter().find(|x| self.named(family, x)).and_then(|x| super::object_styles::of_shape(x)));
        }
        // Unless a style says that it has none, a shape with a named style has a fill and a line.
        // Pictures, tables and other objects are left without them. In a text no style has a name:
        // LibreOffice Writer writes so what is drawn there, with the blue fill of every new shape.
        let drawn = family == "graphic" && placeholder.is_none() && (&*e.n != "draw:frame" || e.child("draw:text-box").is_some());
        // The subtitle has no place in the master to take its look from: its style has it.
        let styled = class == Some(Class::Subtitle) && style_scope == Scope::Content;
        let mut look = if drawn { self.based(family, &custom).0 } else if styled { string.clone() } else { custom.clone() };
        if self.in_text && drawn && &*e.n != "draw:frame" {
            // Those of a text are for its frames. With "Add text box" the shape gets the one of them,
            // which has no fill, and LibreOffice does not look at it.
            look.retain(|e| !self.named(family, e));
        }
        let unsaid = (drawn && (self.in_text || look.iter().any(|e| self.named(family, e)))).then_some("solid");
        f.fill = self.fill_or(&look, "style:graphic-properties", p, unsaid);
        if let Some(Fill::Trama(h)) = &f.fill {
            f.extras.push(("hatch".into(), super::hatch::spec(h)));
        }
        if let Some(r) = f.fill.as_ref().filter(|f| matches!(f, Fill::Gradient(g) if g.radial)).and_then(|_| self.way_it_runs(&look)) {
            f.extras.push((super::extras::RUNS.into(), r));
        }
        // Most frames have no line, and nothing else has to be looked for.
        let stroke = prop(&look, "style:graphic-properties", "draw:stroke").or(unsaid);
        let said = if stroke.is_none_or(|s| s == "none") { LineSaid { stroke, ..Default::default() } } else { LineSaid::of(&look) };
        f.line = self.line(&said, unsaid);
        if let Some(l) = f.line.as_ref().filter(|l| l.begin.is_some() || l.end.is_some()) {
            let t = super::tips::from_odf(&said, |n| self.objects.get(&("draw:marker", n)).copied(), l);
            f.extras.extend(t.map(|t| (super::extras::TIPS.into(), t)));
        }
        if let (Some(l), Some(d)) = (&f.line, said.dash.filter(|_| stroke == Some("dash")).and_then(|n| self.objects.get(&("draw:stroke-dash", n)))) {
            f.extras.extend(super::tips::dashes_from_odf(d, l.dash).map(|d| (super::extras::DASHES.into(), d)));
        }
        f.bbox = odf_box(e);
        super::glue::read(e, &mut f);
        if let Some(Fill::Image { tile: Some(t), .. }) = &mut f.fill {
            f.extras.extend(super::pictures::parts(t, &f.bbox, |k| prop(&look, "style:graphic-properties", k)).map(|v| (super::extras::TILE.into(), v)));
        }
        f.look = super::look::from_odf(e, |k| prop(&custom, "style:graphic-properties", k));
        if e.child("draw:image").is_some() && f.line.as_ref().is_some_and(|l| l.color.is_some()) {
            f.extras.push((super::extras::RIM.into(), "1".into()));
        }
        if let Some(k) = slant(e).filter(|_| e.child("draw:image").is_some() && placeholder.is_none()) {
            // Its middle moves along its side, which may be turned.
            let by = k * f.bbox.h as f64 / 2.;
            let (s, c) = f.bbox.rot.to_radians().sin_cos();
            f.bbox.x = emu(f.bbox.x as f64 + by * c);
            f.bbox.y = emu(f.bbox.y as f64 + by * s);
            f.extras.push((super::extras::LEANS.into(), format!("{k:.5}")));
        }
        if let Some(t) = super::look::letters_from_odf(|k| prop(&look, "style:text-properties", k)) {
            f.extras.push((super::extras::LETTERS.into(), t));
        }
        if let Some(t) = super::look::tint(|k| prop(&custom, "style:graphic-properties", k)).filter(|_| e.child("draw:image").is_some()) {
            f.extras.push((super::extras::TINT.into(), t));
        }
        f.click = self.click(super::links::from_listeners(e, &self.pages), e);
        f.extras.extend(ppt_kept::object_from_odf(e.attr("ro:ppt")).map(|v| (super::extras::OWN.into(), v.to_string())));
        let shape_list = e
            .attr("draw:style-name")
            .and_then(|n| self.style("graphic", n, style_scope))
            .and_then(|s| s.attr("style:list-style-name"))
            .and_then(|n| self.list(n, style_scope))
            .or_else(|| string.iter().find_map(|x| x.child("style:graphic-properties")?.child("text:list-style")));
        // What the paragraphs of the shape have if they do not say something else.
        let mut texts = self.string("paragraph", e.attr("draw:text-style-name"), style_scope, false);
        texts.extend(if placeholder.is_some() { &custom } else { &string });
        let body = matches!(class, Some(Class::Body | Class::Object)).then(|| {
            let p = para_props(&string);
            [p.margin_left.unwrap_or(0), p.indent.unwrap_or(0)]
        });
        let base = Base { string: texts, list: shape_list, scope: style_scope, body, aligned: prop(&string, "style:paragraph-properties", "fo:text-align") };
        let with_text = |f: &mut Shape, content: &El| {
            let pars = self.paragraphs(content, &base);
            let mut cu = body_props(&custom, Some(self.ours).filter(|_| !self.in_text));
            if self.in_text && !self.ours && cu.vertical && !cu.upwards && prop(&custom, "style:paragraph-properties", "loext:writing-mode").is_none() {
                cu.way = cu.way.or(Some("eaVert"));
            }
            let (mut whole, mut usual) = self.based(family, &string);
            if self.in_text && &*e.n != "draw:frame" {
                // LibreOffice Writer leaves no room round the letters of a shape, unless it says so.
                whole.retain(|e| !self.named(family, e));
                usual = [0; 4];
            }
            // The subtitle has no place in the master to take it from.
            if class == Some(Class::Subtitle) && cu.anchor.is_none() {
                cu.anchor = body_props(&string, Some(self.ours)).anchor;
            }
            cu.margins = padding(&custom, &whole, placeholder.is_some() && style_scope == Scope::Content, usual);
            cu.paragraphs = pars;
            f.text = Some(Box::new(cu));
        };
        // The text written over a picture.
        let mut over = None;
        match &*e.n {
            "draw:frame" => {
                let inside = e.child("draw:object").or_else(|| e.child("draw:object-ole")).and_then(|x| x.attr("xlink:href"));
                let document = inside.is_some_and(|h| self.objects_inside.borrow_mut().is_document(h, &mut |p| self.zip.borrow_mut().read(p)));
                let chart = if document { None } else { super::charts::from_frame(e, &mut self.zip.borrow_mut(), &mut self.charts.borrow_mut()) };
                if self.charts.borrow_mut().missed() {
                    p.warnings.insert(crate::chart::TOO_MANY.trim_end_matches('.').into());
                }
                let formula = if document || chart.is_some() { None } else { self.formulas.borrow_mut().of_frame(e, &mut self.zip.borrow_mut()) };
                let has_object = chart.is_none() && formula.is_none() && (e.child("draw:object").is_some() || e.child("draw:object-ole").is_some());
                let object = inside.filter(|_| has_object).and_then(|h| {
                    let mut z = self.zip.borrow_mut();
                    self.objects_inside.borrow_mut().at(h, &mut |p| z.read(p))
                });
                if let Some(tb) = e.child("draw:text-box") {
                    with_text(&mut f, tb);
                    if let Some((prst, aj)) = e.attr("ro:shape").filter(|_| placeholder.is_some()).and_then(outline_of_place) {
                        f.kind = Kind::Geom { prst, aj };
                    }
                    // `fo:wrap-option` is for shapes: a box wraps unless it grows sideways.
                    if let Some(t) = &mut f.text {
                        t.wrap = Some(prop(&custom, "style:graphic-properties", "draw:auto-grow-width") != Some("true"));
                    }
                    f.empty = e.attr("presentation:placeholder") == Some("true") && f.text.as_ref().is_none_or(|t| t.paragraphs.iter().all(|p| p.text().is_empty()));
                    // Out of a list for having nothing to be seen, unless it says that it has to be so.
                    if let ([w], Some(q)) = (f.text.iter_mut().filter(|_| f.empty).flat_map(|t| &mut t.paragraphs).collect::<Vec<_>>().as_mut_slice(), tb.child("text:p")) {
                        w.bullet = if q.attr("ro:list") == Some("none") { Some(Bullet::Nothing) } else { None };
                        // Nor the margins of being out of it.
                        if (w.bullet.is_none(), w.margin_left, w.indent) == (true, Some(0), Some(0)) {
                            (w.margin_left, w.indent) = (None, None);
                        }
                    }
                    if placeholder.is_none() && f.fill.is_none() {
                        f.fill = Some(Fill::Nothing);
                    }
                } else if let Some(t) = e.child("table:table") {
                    let mut t = self.table(t, style_scope, p);
                    fill_frame(&mut t, f.bbox.h);
                    if let Some(a) = e.attr(super::TURN).and_then(|a| a.parse::<f64>().ok()).filter(|a| a.is_finite()) {
                        f.bbox.rot = a.rem_euclid(360.);
                    }
                    if let Some(n) = e.child("table:table").and_then(|t| t.attr("table:template-name")).filter(|n| super::table_style::TEMPLATES.contains(n)) {
                        f.extras.push((super::extras::TEMPLATE.into(), n.into()));
                    }
                    f.kind = Kind::Table(t);
                } else if let Some(r) = formula {
                    super::equations::into_shape(&mut f, &r);
                    e.attr("ro:alone").and_then(|v| super::equations::alone_again(&mut f, v));
                } else if let Some(c) = chart {
                    f.kind = Kind::Chart(p.charts.len());
                    p.charts.push(c);
                    f.fill = None;
                    f.line = None;
                } else if let Some(img) = image_of(e, &mut |h| self.zip.borrow_mut().read(h).is_some_and(|b| render::svg::readable(&b))).filter(|i| e.child("draw:plugin").is_none() || i.attr("xlink:href").is_some_and(|h| crate::outside::is_out(h) || internal_part(h, &self.zip.borrow().names).is_some())) {
                    let Some(h) = img.attr("xlink:href").and_then(|h| self.picture(h)) else {
                        p.warnings.insert(ooxml::outside::UNSEEN.trim_end_matches('.').into());
                        return None;
                    };
                    let size = (f.bbox.w as f32 / 12_700., f.bbox.h as f32 / 12_700.);
                    // LibreOffice names them after the object.
                    let stand = has_object.then(|| self.zip.borrow_mut().stand(&h));
                    let key = object.as_ref().filter(|_| stand.is_some_and(|s| s.nothing)).map(|o| o.key(size));
                    let marked = key.is_some();
                    let h = key.map_or(h.clone(), |k| self.zip.borrow_mut().of_object(&k, Some(&h)));
                    let m = p.middle(&h);
                    if let Some(s) = stand.filter(|_| !marked && !h.contains('.')) {
                        p.media[m].ext = s.ext.unwrap_or("png").into();
                    }
                    match object {
                        Some(o) => p.set_object(&mut f, o),
                        None if has_object => {
                            crate::outside::object(inside);
                            p.warnings.insert("los objetos incrustados se convierten en imágenes".into());
                        }
                        None => {}
                    }
                    f.clip = self.film(e, p);
                    if e.child("draw:image-map").is_some() {
                        let own = self.zip.borrow_mut().natural_size(&h).map(|(w, h)| (w as f64 / 12_700., h as f64 / 12_700.));
                        let (map, lost) = crate::image_map::of_slide(e, own);
                        f.map = map;
                        if lost {
                            p.warnings.insert("hay zonas con enlace en alguna imagen que no se conservan: son demasiadas o no se entienden".into());
                        }
                    }
                    let clip = prop(&string, "style:graphic-properties", "fo:clip").and_then(|c| self.clip(c, &h)).unwrap_or([0.; 4]);
                    f.kind = Kind::Image { middle: m, clip };
                    // The picture is mirrored inside its frame, before turning it, as in OOXML.
                    let mirror = prop(&string, "style:graphic-properties", "style:mirror").unwrap_or("");
                    f.bbox.fh ^= mirror.split_whitespace().any(|w| w == "horizontal");
                    f.bbox.fv ^= mirror.split_whitespace().any(|w| w == "vertical");
                    if placeholder.is_none() {
                        f.fill = f.fill.filter(|r| *r != Fill::Nothing);
                        f.line = f.line.filter(|l| l.color.is_some());
                        if img.all_items("text:p").any(|p| !p.text().trim().is_empty()) {
                            let mut w = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
                            (w.fill, w.bbox) = (Some(Fill::Nothing), Rect { fh: false, fv: false, ..f.bbox });
                            with_text(&mut w, img);
                            // As in the oldest shapes, it is not wrapped.
                            if let Some(t) = &mut w.text {
                                unwrapped(t, prop(&custom, "style:graphic-properties", "draw:textarea-horizontal-align"));
                            }
                            over = Some(w);
                        }
                    }
                } else if let Some(o) = object {
                    let k = o.key((f.bbox.w as f32 / 12_700., f.bbox.h as f32 / 12_700.));
                    let h = self.zip.borrow_mut().of_object(&k, None);
                    f.kind = Kind::Image { middle: p.middle(&h), clip: [0.; 4] };
                    p.set_object(&mut f, o);
                } else if e.child("draw:plugin").is_some() && !has_object {
                    // One that comes without its frame, or whose frame is not there, is seen as a card.
                    f.clip = self.film(e, p);
                    let video = f.clip.as_ref().is_none_or(|c| c.video);
                    let (name, png) = super::media::card(f.bbox.w, f.bbox.h, video);
                    let h = self.zip.borrow_mut().drawn_once(&name, png)?;
                    f.kind = Kind::Image { middle: p.middle(&h), clip: [0.; 4] };
                    // LibreOffice draws neither for them, though their style may say so.
                    (f.fill, f.line) = (None, None);
                } else if e.child("draw:object").is_some() || e.child("draw:object-ole").is_some() {
                    p.warnings.insert("los objetos y vídeos sin imagen de muestra no se convierten".into());
                    return None;
                } else if placeholder.is_some() {
                    f.empty = true;
                } else {
                    return None;
                }
            }
            "draw:custom-shape" => {
                with_text(&mut f, e);
                let g = e.child("draw:enhanced-geometry");
                f.area = g.and_then(|g| text_area(g, &f.bbox)).map(Box::new);
                f.kind = g.map(|g| self.geometry(g, &f.bbox, p)).unwrap_or(Kind::Geom { prst: "rect".into(), aj: vec![] });
                if let (Kind::Custom(_), Some(k)) = (&f.kind, g.and_then(super::native::of)) {
                    f.extras.push((super::native::KEY.into(), k));
                }
                // Fontwork: the text is the drawing, along the paths of its type.
                if let Some(w) = g.and_then(super::fontwork::read) {
                    f.kind = Kind::Geom { prst: "rect".into(), aj: vec![] };
                    let side = prop(&custom, "style:graphic-properties", "draw:textarea-horizontal-align");
                    f.extras.extend(super::fontwork::told(&w, side).map(|v| (super::extras::WARPED.into(), v)));
                    f.text.get_or_insert_with(Default::default).warp = Some(w);
                }
                if let (Some(a), Some(t)) = (g.and_then(|g| g.attr("draw:text-rotate-angle")).and_then(|a| a.trim().trim_end_matches("deg").trim().parse::<f64>().ok()).filter(|a| a.is_finite() && *a != 0.), &mut f.text) {
                    // Turned back as much as the shape, it stays level.
                    t.upright = ((a - f.bbox.rot + 180.).rem_euclid(360.) - 180.).abs() < 0.5;
                    t.turn = if t.upright { 0. } else { -a % 360. };
                }
                if let Some(g) = g {
                    let [h, v] = ["draw:mirror-horizontal", "draw:mirror-vertical"].map(|k| g.attr(k) == Some("true"));
                    f.bbox.fh ^= h;
                    f.bbox.fv ^= v;
                    f.bbox.rot = super::groups::mirrored_turn(f.bbox.rot, h != v);
                }
                if e.attr("ro:picture") == Some("true") {
                    if let (Kind::Geom { prst, aj }, Some(Fill::Image { middle, tile: None, alpha })) = (&f.kind, &f.fill) {
                        f.look.outline = (prst != "rect").then(|| (prst.clone(), aj.clone()));
                        f.look.seen.alpha = *alpha;
                        f.kind = Kind::Image { middle: *middle, clip: [0.; 4] };
                        f.fill = None;
                    }
                }
            }
            "draw:rect" | "draw:caption" => {
                with_text(&mut f, e);
                if let Some(r) = e.attr("draw:corner-radius").and_then(length).filter(|r| *r > 0) {
                    let ss = f.bbox.w.min(f.bbox.h).max(1);
                    f.kind = Kind::Geom { prst: "roundRect".into(), aj: vec![("adj".into(), (r * 100_000 / ss).clamp(0, 50_000))] };
                }
                if e.is("draw:caption") {
                    super::caption::from_odf(&mut f, e, |k| prop(&look, "style:graphic-properties", k));
                }
            }
            "draw:ellipse" | "draw:circle" => {
                with_text(&mut f, e);
                let kind = e.attr("draw:kind").unwrap_or("full");
                let (a0, a1) = (e.attr("draw:start-angle").map(arc_degrees).unwrap_or(0.), e.attr("draw:end-angle").map(arc_degrees).unwrap_or(360.));
                // Here an angle is that of the circle before it is squashed; there, the one that is seen.
                let (w, h) = (f.bbox.w.max(1) as f64, f.bbox.h.max(1) as f64);
                let seen = |g: f64| (h * g.to_radians().sin()).atan2(w * g.to_radians().cos()).to_degrees();
                let ooxml = |g: f64| ((-seen(g)).rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000;
                if kind == "arc" {
                    // It is only a line; here it would be filled as a slice.
                    f.fill = Some(Fill::Nothing);
                }
                f.kind = match kind {
                    "section" => Kind::Geom { prst: "pie".into(), aj: vec![("adj1".into(), ooxml(a1)), ("adj2".into(), ooxml(a0))] },
                    "cut" => Kind::Geom { prst: "chord".into(), aj: vec![("adj1".into(), ooxml(a1)), ("adj2".into(), ooxml(a0))] },
                    "arc" => Kind::Geom { prst: "arc".into(), aj: vec![("adj1".into(), ooxml(a1)), ("adj2".into(), ooxml(a0))] },
                    _ => Kind::Geom { prst: "ellipse".into(), aj: vec![] },
                };
            }
            "draw:line" | "draw:connector" | "draw:measure" => {
                if e.is("draw:measure") {
                    // Its text is the measured length, drawn by the slide engine.
                    if self.unit.get().is_none() {
                        // One that says none is in centimetres, whatever the others say.
                        self.unit.set(Some(prop(&custom, "style:graphic-properties", "draw:unit").and_then(Unit::read).unwrap_or_default()));
                    }
                    let look = self.measure_look(&custom).written();
                    f.extras.extend(super::measured::from_odf(|k| prop(&custom, "style:graphic-properties", k), &look).map(|v| (super::extras::MEASURED.into(), v)));
                    f.extras.push(("measure".into(), look));
                    f.extras.extend(super::measured::words_from_odf(e).map(|v| (super::extras::BESIDE.into(), v)));
                    let said = self.paragraphs(e, &base);
                    let line = f.line.as_ref().and_then(|l| l.color.as_ref()).map_or(0, |c| c.rgb & 0xFF_FFFF);
                    f.extras.extend(said.iter().flat_map(|p| &p.runs).find_map(|r| if let Run::Text(_, c) = r { Some(c) } else { None }).and_then(|c| super::measured::letters_from_odf(c, line)).map(|v| (super::extras::FIGURES.into(), v)));
                } else {
                    with_text(&mut f, e);
                }
                let v = |k: &str| e.attr(k).and_then(length).unwrap_or(0);
                let (x1, y1, x2, y2) = (v("svg:x1"), v("svg:y1"), v("svg:x2"), v("svg:y2"));
                f.bbox = Rect { x: x1.min(x2), y: y1.min(y2), w: (x2 - x1).abs(), h: (y2 - y1).abs(), rot: 0., fh: x2 < x1, fv: y2 < y1 };
                let prst = match (&*e.n, e.attr("draw:type")) {
                    ("draw:line" | "draw:measure", _) => "line",
                    (_, Some("line" | "lines")) => "straightConnector1",
                    (_, Some("curve")) => "curvedConnector3",
                    _ => "bentConnector3",
                };
                f.kind = Kind::Connector(prst.into());
                f.fill = None;
                if e.is("draw:line") && f.text.is_some() {
                    f.extras.extend(super::curved::from_odf(&custom).map(|v| (super::extras::CURVED.into(), v)));
                }
                // The text of a line goes along it, from its beginning; that of a connector is level.
                let waits = e.find("text:p").is_some_and(|p| p.attr("ro:waiting") == Some("true"));
                if e.is("draw:line") && f.text.as_ref().is_some_and(|t| waits || t.paragraphs.iter().any(|p| !p.runs.is_empty())) {
                    let (dx, dy) = ((x2 - x1) as f64, (y2 - y1) as f64);
                    let long = emu(dx.hypot(dy));
                    f.bbox = Rect { x: emu((x1 as f64 + x2 as f64 - long as f64) / 2.), y: emu((y1 as f64 + y2 as f64) / 2.), w: long, h: 0, rot: dy.atan2(dx).to_degrees().rem_euclid(360.), fh: false, fv: false };
                }
                if let Some(r) = e.attr("ro:route").filter(|_| e.is("draw:connector")) {
                    super::connectors::follow(&mut f, r);
                }
                if e.is("draw:connector") {
                    if e.attr("draw:type") == Some("lines") {
                        f.extras.push((super::extras::STUBS.into(), "1".into()));
                    }
                    let far = super::extras::SPACINGS.map(|k| prop(&custom, "style:graphic-properties", k).and_then(length).unwrap_or(0));
                    if far != [0; 4] {
                        if e.attr("ro:route").is_none() && e.attr("draw:line-skew").is_none() {
                            f.extras.push(("spaced".into(), String::new()));
                        }
                        f.extras.push((super::extras::SPACING.into(), far.map(|v| v.to_string()).join(" ")));
                    }
                    super::connectors::said(&mut f, e.attr("draw:line-skew").unwrap_or(""), e.attr("svg:d").unwrap_or(""));
                    // Without a point, or if so noted, LibreOffice and the editor choose the side again.
                    let said = |k: &str| if e.attr(k).is_some() { "1" } else { "" };
                    let v = match e.attr("ro:sides").filter(|v| matches!(*v, "1," | ",1" | "1,1" | ",")) {
                        Some(v) => v.to_string(),
                        None => format!("{},{}", said("draw:start-glue-point"), said("draw:end-glue-point")),
                    };
                    if v != "1,1" && (e.attr("draw:start-shape").is_some() || e.attr("draw:end-shape").is_some()) {
                        f.extras.push(("sides".into(), v));
                    }
                    // ODF connection point (0 top, 1 right, 2 bottom, 3 left) to the OOXML one
                    // (0 top, 1 left, 2 bottom, 3 right). Without a point of its own, the nearest
                    // side is chosen later (`NO_POINT`).
                    let side = |shape: &str, point: &str| {
                        let id = self.id(e.attr(shape)?);
                        Some((id, connection(e.attr(point))))
                    };
                    let en = Link { begin: side("draw:start-shape", "draw:start-glue-point"), end: side("draw:end-shape", "draw:end-glue-point") };
                    if en.begin.is_some() || en.end.is_some() {
                        f.link = Some(en);
                    }
                }
            }
            "draw:polygon" | "draw:polyline" | "draw:path" => {
                with_text(&mut f, e);
                let vb: Vec<f64> = e.attr("svg:viewBox").unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
                let [vx, vy, vw, vh] = vb[..] else { return None };
                let mut c = if e.is("draw:path") {
                    geometry::svg_path(e.attr("svg:d").unwrap_or(""), vw, vh)
                } else {
                    let pts: Vec<(f64, f64)> = e.attr("draw:points").unwrap_or("").split_whitespace().filter_map(|p| {
                        let (x, y) = p.split_once(',')?;
                        Some((x.parse().ok()?, y.parse().ok()?))
                    }).take(50_000).collect();
                    let mut cmds: Vec<Cmd> = pts.iter().enumerate().map(|(i, &(x, y))| if i == 0 { Cmd::M(x, y) } else { Cmd::L(x, y) }).collect();
                    if e.is("draw:polygon") {
                        cmds.push(Cmd::Z);
                    }
                    Path { w: vw, h: vh, cmds, fill: true, line: true, shade: 0. }
                };
                // As in LibreOffice, only what is closed has an inside.
                if e.is("draw:polyline") || !closed(&c.cmds) {
                    c.fill = false;
                }
                move_to(&mut c, -vx, -vy);
                if let Some(k) = slant(e) {
                    lean(&mut c, &mut f.bbox, k);
                }
                f.kind = Kind::Custom(vec![c]);
            }
            "draw:regular-polygon" => {
                with_text(&mut f, e);
                let n = e.attr("draw:corners").and_then(|v| v.parse::<usize>().ok()).unwrap_or(5).clamp(3, 100);
                let star = e.attr("draw:concave") == Some("true");
                let ratio = e.attr("draw:sharpness").and_then(pct).map_or(0.5, |v| 1. - v as f64 / 100.);
                let (w, h) = (f.bbox.w as f64, f.bbox.h as f64);
                let mut cmds = vec![];
                let k = if star { n * 2 } else { n };
                for i in 0..k {
                    let a = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::TAU / k as f64;
                    let r = if star && i % 2 == 1 { ratio } else { 1. };
                    let (x, y) = (w / 2. * (1. + r * a.cos()), h / 2. * (1. + r * a.sin()));
                    cmds.push(if i == 0 { Cmd::M(x, y) } else { Cmd::L(x, y) });
                }
                cmds.push(Cmd::Z);
                f.kind = Kind::Custom(vec![Path { w, h, cmds, fill: true, line: true, shade: 0. }]);
            }
            _ => return None,
        }
        let leans = slant(e).filter(|_| matches!(&*e.n, "draw:rect" | "draw:ellipse" | "draw:circle" | "draw:custom-shape")).is_some_and(|k| lean_whole(&mut f, k));
        if !leans && slant(e).is_some() && matches!(&*e.n, "draw:rect" | "draw:ellipse" | "draw:circle" | "draw:custom-shape") {
            p.warnings.insert("algunas formas inclinadas salen derechas".into());
        }
        // LibreOffice never wraps the text of its oldest shapes, nor makes them grow with it.
        if matches!(&*e.n, "draw:rect" | "draw:ellipse" | "draw:circle" | "draw:polygon" | "draw:polyline" | "draw:path" | "draw:regular-polygon" | "draw:line" | "draw:connector") {
            if let Some(t) = &mut f.text {
                if !matches!(t.fitting, Some(Wrap::Shrink(..))) {
                    unwrapped(t, prop(&custom, "style:graphic-properties", "draw:textarea-horizontal-align"));
                }
            }
            if matches!(&*e.n, "draw:rect" | "draw:ellipse" | "draw:circle") && !leans || matches!(&*e.n, "draw:polygon" | "draw:polyline" | "draw:path") {
                f.extras.push((super::extras::PLAIN.into(), "1".into()));
            }
        }
        if let Some(t) = &mut f.text {
            if t.paragraphs.iter().all(|p| p.runs.is_empty()) && placeholder.is_none() {
                // Only a shape of today says it for what is typed later; the oldest ones say it all the time.
                // Margins that nobody says are none, but not chosen.
                let said = ["fo:padding", "fo:padding-left"].iter().any(|k| prop(&custom, "style:graphic-properties", k).is_some());
                if !said {
                    t.margins = None;
                }
                let asked = t.centered && prop(&custom, "style:graphic-properties", "ro:centered") == Some("true");
                let waits = e.find("text:p").is_some_and(|p| p.attr("ro:waiting") == Some("true"));
                t.waiting = t.paragraphs.first().filter(|_| waits).map(super::model::to_come);
                if e.is("draw:custom-shape") && (asked || t.places()) {
                } else if t.waiting.is_some() {
                    // The oldest shapes say the rest without anybody having asked for it.
                    if !matches!(&*e.n, "draw:custom-shape" | "draw:line" | "draw:connector") {
                        **t = Body { waiting: t.waiting.take(), anchor: t.anchor, ..Default::default() };
                    }
                } else {
                    f.text = None;
                }
            } else if placeholder.is_some() && t.paragraphs.iter().all(|p| p.text().is_empty()) && e.attr("presentation:placeholder") == Some("true") {
                f.empty = true;
            }
        }
        if f.text.is_some() && prop(&base.string, "style:paragraph-properties", "style:font-independent-line-spacing") == Some("true") {
            f.extras.push((super::extras::EVEN.into(), "1".into()));
        }
        if drawn && matches!(&f.kind, Kind::Geom { .. } | Kind::Custom(_)) {
            let path = matches!(&*e.n, "draw:polygon" | "draw:polyline" | "draw:path");
            let kept = super::frame::from_odf(&look, &f, e.is("draw:frame"), || prop(&base.string, "style:paragraph-properties", "fo:text-align").map(|v| v.trim().to_string()), || if path { super::write_odp::path_place(&f) } else { super::write_odp::place(&f) });
            f.extras.extend(kept.map(|v| (super::extras::FRAME.into(), v)));
            // Not that of a custom shape, whatever its style says.
            if f.text.is_some() && !e.is("draw:custom-shape") {
                f.extras.extend(super::curved::from_odf(&look).map(|v| (super::extras::CURVED.into(), v)));
            }
        }
        if let Some(w) = over {
            return Some(written_over(f, w));
        }
        Some(f)
    }

    /// `rect(top, right, bottom, left)` in fractions of the image's natural size.
    fn clip(&self, c: &str, h: &str) -> Option<[f64; 4]> {
        let v: Vec<Emu> = c.trim().strip_prefix("rect(")?.strip_suffix(')')?.split([',', ' ']).filter(|x| !x.trim().is_empty()).filter_map(|x| if x.trim() == "auto" { Some(0) } else { length(x) }).collect();
        let [t, r, b, l] = v[..] else { return None };
        if t == 0 && r == 0 && b == 0 && l == 0 {
            return None;
        }
        let (w, hh) = self.zip.borrow_mut().natural_size(h)?;
        let f = |x: Emu, d: Emu| (x as f64 / d as f64).clamp(-1., 1.);
        Some([f(l, w), f(t, hh), f(r, w), f(b, hh)])
    }

    fn geometry(&self, g: &El, bbox: &Rect, p: &mut Pres) -> Kind {
        let equations = g.all_items("draw:equation").filter_map(|e| Some((e.attr("draw:name")?, e.attr("draw:formula")?))).take(2000).collect();
        // The shape of a curved text is only that of its text.
        let curved = g.attr("draw:text-path") == Some("true");
        outline(&|k| g.attr(k), equations, bbox, &mut |w| {
            if !curved {
                p.warnings.insert(w);
            }
        })
    }

    fn table(&self, t: &El, style_scope: Scope, p: &mut Pres) -> Table {
        let mut tb = Table::default();
        let width = |e: &El| e.attr("table:style-name").and_then(|n| self.style("table-column", n, style_scope)).and_then(|s| s.child("style:table-column-properties")?.attr("style:column-width")).and_then(length).unwrap_or(2 * CM as Emu);
        for c in t.all_items("table:table-column").chain(t.all_items("table:table-columns").flat_map(|x| x.all_items("table:table-column"))) {
            let n = c.attr("table:number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 200);
            for _ in 0..n {
                tb.cols.push(width(c));
            }
        }
        tb.parts = super::table_style::FLAGS.map(|(_, k)| t.attr(&format!("table:{k}")) == Some("true"));
        tb.style = t.attr("table:template-name").filter(|n| ooxml::table_styles::known(n).is_some()).map(String::from);
        let rows = t.all_items("table:table-row").chain(t.all_items("table:table-rows").flat_map(|x| x.all_items("table:table-row"))).chain(t.all_items("table:table-header-rows").flat_map(|x| x.all_items("table:table-row")));
        let rows: Vec<&El> = rows.take(1000).collect();
        let template = t.attr("table:template-name").and_then(|n| self.objects.get(&("table:table-template", n))).copied();
        let size = (rows.len(), tb.cols.len());
        for (i, r) in rows.iter().enumerate() {
            let height = r.attr("table:style-name").and_then(|n| self.style("table-row", n, style_scope)).and_then(|s| s.child("style:table-row-properties")?.attr("style:row-height").or(s.child("style:table-row-properties")?.attr("style:min-row-height"))).and_then(length).unwrap_or(CM as Emu);
            let default = r.attr("table:default-cell-style-name");
            let mut cells = vec![];
            for c in r.elems().filter(|c| c.is("table:table-cell") || c.is("table:covered-table-cell")).take(200) {
                let rep = c.attr("table:number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 200);
                let name = c.attr("table:style-name").or(default);
                let own = self.string("table-cell", name, style_scope, true);
                // A table with no design takes the look of the ordinary shapes: its rows name their style.
                let plain = name.filter(|n| template.is_none() && self.style("table-cell", n, style_scope).is_none() && self.common.contains_key(&("graphic", *n))).map(|n| self.string("graphic", Some(n), Scope::Styles, true));
                let (own, unsaid) = plain.map_or((own, None), |v| (v, Some("solid")));
                for _ in 0..rep {
                    // What its place in the table gives to it, after what it says itself.
                    let part = template.filter(|_| !own.iter().any(|e| self.named("table-cell", e))).and_then(|t| super::table_style::template_part(t, &tb.parts, size, (i, cells.len())));
                    let mut style_chain = own.clone();
                    if let Some(n) = part {
                        let k = style_chain.iter().position(|e| e.is("style:default-style")).unwrap_or(style_chain.len());
                        style_chain.splice(k.., self.string("table-cell", Some(n), Scope::Styles, true));
                    }
                    let mut ce = Cell { cols: 1, rows: 1, ..Default::default() };
                    ce.covered = c.is("table:covered-table-cell");
                    ce.own = ppt_kept::from_odf(&ppt_kept::CELL, c.attr("ro:ppt"));
                    ce.cols = c.attr("table:number-columns-spanned").and_then(|v| v.parse().ok()).unwrap_or(1u32).clamp(1, 200);
                    ce.rows = c.attr("table:number-rows-spanned").and_then(|v| v.parse().ok()).unwrap_or(1u32).clamp(1, 1000);
                    ce.fill = self.fill_or(&style_chain, "style:graphic-properties", p, unsaid);
                    let mut cu = body_props(&style_chain, None);
                    match prop(&style_chain, "style:table-cell-properties", "style:rotation-angle").map(|a| a.trim_end_matches("deg")) {
                        Some("90") => (cu.vertical, cu.upwards) = (true, true),
                        Some("270") => cu.vertical = true,
                        _ => {}
                    }
                    let base = Base { string: style_chain.clone(), list: None, scope: style_scope, body: None, aligned: None };
                    cu.paragraphs = self.paragraphs(c, &base);
                    ce.body = cu;
                    // The nearest style that says something of that side, by itself or with the others.
                    ce.borders = ["fo:border-left", "fo:border-right", "fo:border-top", "fo:border-bottom"].map(|k| {
                        let said = |e: &&'a El| ["style:paragraph-properties", "style:table-cell-properties"].iter().find_map(|p| e.child(p).and_then(|p| p.attr(k).or(p.attr("fo:border"))));
                        style_chain.iter().find_map(said).and_then(|s| odf_border(s, self.exact_borders))
                    });
                    cells.push(ce);
                }
            }
            tb.rows.push((height, cells));
        }
        let n = tb.rows.iter().map(|f| f.1.len()).max().unwrap_or(0);
        while tb.cols.len() < n {
            tb.cols.push(2 * CM as Emu);
        }
        if !self.ours {
            super::table_style::share_borders(&mut tb);
        }
        tb
    }

    fn paragraphs(&self, content: &El, b: &Base<'a>) -> Vec<Paragraph> {
        let mut v = vec![];
        self.block(content, b, 0, None, &mut v);
        v
    }

    fn block(&self, content: &El, b: &Base<'a>, level: u8, list: Option<&'a El>, o: &mut Vec<Paragraph>) {
        for e in content.elems() {
            if o.len() >= super::MAX_PARAGRAPHS {
                return;
            }
            match &*e.n {
                "text:p" | "text:h" => {
                    let mut p = self.paragraph(e, b, 0, None, b.body.is_some());
                    if let Some([margin, first]) = b.body {
                        p.margin_left.get_or_insert(margin);
                        p.indent.get_or_insert(first);
                    }
                    o.push(p);
                }
                "text:list" => {
                    let l = e.attr("text:style-name").and_then(|n| self.list(n, b.scope)).or(list).or(b.list);
                    self.items(e, b, level, l, o);
                }
                _ => {}
            }
        }
    }

    fn items(&self, lst: &El, b: &Base<'a>, level: u8, l: Option<&'a El>, o: &mut Vec<Paragraph>) {
        if level > 9 {
            return;
        }
        for it in lst.elems() {
            let header = it.is("text:list-header");
            if !header && !it.is("text:list-item") {
                continue;
            }
            let start = it.attr("text:start-value").and_then(|v| v.parse::<u32>().ok());
            for e in it.elems() {
                match &*e.n {
                    "text:p" | "text:h" => {
                        let mut p = self.paragraph(e, b, level.min(8), if header { None } else { l }, header);
                        if let (Some(i), Some(Bullet::Num { start, .. })) = (start, &mut p.bullet) {
                            *start = i;
                        }
                        o.push(p);
                    }
                    "text:list" => {
                        let l2 = e.attr("text:style-name").and_then(|n| self.list(n, b.scope)).or(l);
                        self.items(e, b, level + 1, l2, o);
                    }
                    _ => {}
                }
            }
        }
    }

    /// `list` with a style: the paragraph carries its bullet; `sin` and outside a list: explicitly none.
    fn paragraph(&self, e: &El, b: &Base<'a>, level: u8, list: Option<&'a El>, sin: bool) -> Paragraph {
        let style_chain = self.string("paragraph", e.attr("text:style-name"), b.scope, true);
        let style_chain: Vec<&El> = style_chain.into_iter().filter(|x| !x.is("style:default-style")).collect();
        let mut p = para_props(&style_chain);
        p.own = self.own(&ppt_kept::NUMBERED, &style_chain, "style:paragraph-properties", false);
        let mut all: Vec<&El> = style_chain.clone();
        all.extend(b.string.iter().copied());
        // Told only its direction, it goes on being in the middle if that is what the shape says.
        let said = |c: &[&'a El]| prop(c, "style:paragraph-properties", "fo:text-align");
        if p.rtl == Some(true) && said(&style_chain).is_none() && matches!(said(&b.string).or(b.aligned), Some("center" | "justify")) {
            p.align = None;
        }
        p.overlay(&para_props(&b.string));
        // They may be a part of those of the shape, or none over them.
        margins(&all, &mut p);
        p.level = level;
        if let Some(l) = list {
            let (v, margin, sang) = bullet(l, level as usize, self);
            p.bullet = v;
            if p.bullet.as_ref().is_some_and(|v| *v != Bullet::Nothing) {
                p.margin_left = margin.or(p.margin_left);
                p.indent = sang.or(p.indent);
            }
        } else if sin {
            p.bullet = Some(Bullet::Nothing);
        }
        // They are measured from the margin; those of OOXML, from the edge of the text.
        let left = p.margin_left.unwrap_or(0);
        p.tabs.iter_mut().flatten().for_each(|t| t.0 = t.0.saturating_add(left).max(0));
        let letter = self.letter(&all);
        p.end = letter.clone();
        let mut space = true;
        self.runs(e, &letter, None, &mut p.runs, &mut space, 0, b.scope);
        // The place of a footer has no words, only a letter; there may be a space around it.
        if p.runs.iter().all(|r| matches!(r, Run::Text(s, _) if s.trim().is_empty())) {
            if let Some(l) = p.runs.iter().find_map(|r| if let Run::Text(s, l) = r { s.is_empty().then_some(l) } else { None }) {
                p.end = l.clone();
            }
        }
        p.runs.retain(|t| !matches!(t, Run::Text(s, _) if s.is_empty()));
        p
    }

    #[allow(clippy::too_many_arguments)]
    fn runs(&self, e: &El, letter: &Char, link: Option<&str>, o: &mut Vec<Run>, space: &mut bool, depth: usize, style_scope: Scope) {
        if depth > 20 {
            return;
        }
        let con = |l: &Char| {
            let mut l = l.clone();
            if let Some(h) = link {
                l.link = Some(h.into());
            }
            l
        };
        for h in &e.h {
            match h {
                Node::T(t) => {
                    let mut s = String::with_capacity(t.len());
                    for c in t.chars() {
                        if matches!(c, ' ' | '\t' | '\n' | '\r') {
                            if !*space {
                                s.push(' ');
                                *space = true;
                            }
                        } else {
                            s.push(c);
                            *space = false;
                        }
                    }
                    set(o, s, con(letter));
                }
                Node::E(x) => match &*x.n {
                    "text:span" => {
                        let own = self.string("text", x.attr("text:style-name"), style_scope, true);
                        let mut l = self.letter(&own);
                        l.overlay(letter);
                        // They may say only a part of their lines.
                        let a = |k: &str| prop(&own, "style:text-properties", k);
                        (l.underline, l.strike) = (under(&a, letter.underline), struck(&a, letter.strike));
                        // A part of the size of the paragraph.
                        let sizes = own.iter().filter_map(|e| e.child("style:text-properties")?.attr("fo:font-size"));
                        l.size = font_size(sizes, letter.size.or(Some(18.))).or(l.size);
                        // The automatic one, over a paragraph with a colour.
                        if own.iter().find_map(|e| says_color(e)) == Some(true) {
                            l.color = None;
                        }
                        if let Some(e) = super::equations::of_span(x) {
                            o.push(Run::Equation(Box::new(e), con(&l)));
                            *space = false;
                            continue;
                        }
                        self.runs(x, &l, link, o, space, depth + 1, style_scope);
                    }
                    "text:a" => {
                        let h = self.click(super::links::from_a(x, &self.pages), x);
                        self.runs(x, letter, h.as_deref().or(link), o, space, depth + 1, style_scope);
                    }
                    "text:s" => {
                        let n = x.attr("text:c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
                        set(o, " ".repeat(n), con(letter));
                        *space = false;
                    }
                    "text:tab" => {
                        set(o, "\t".into(), con(letter));
                        *space = false;
                    }
                    "text:line-break" => {
                        o.push(Run::Break(con(letter)));
                        *space = true;
                    }
                    "text:page-number" => {
                        o.push(Run::Field(Field::Number, x.text(), con(letter)));
                        *space = false;
                    }
                    "presentation:footer" => o.push(Run::Text(String::new(), con(letter))),
                    "text:page-count" => {
                        o.push(Run::Field(Field::Count, x.text(), con(letter)));
                        *space = false;
                    }
                    "text:date" | "presentation:date-time" => {
                        let own = x.attr("ro:date").and_then(|n| n.parse().ok()).filter(|n| (1..super::dates::TIME).contains(n));
                        o.push(Run::Field(Field::Date(self.date_format(x).or(own).unwrap_or(super::dates::DATE)), x.text(), con(letter)));
                        *space = false;
                    }
                    "text:time" => {
                        o.push(Run::Field(Field::Hour(self.date_format(x).filter(|n| super::dates::is_time(*n)).unwrap_or(super::dates::TIME)), x.text(), con(letter)));
                        *space = false;
                    }
                    "text:page-name" | "loext:page-name" => {
                        o.push(Run::Field(Field::PageName, x.text(), con(letter)));
                        *space = false;
                    }
                    "text:file-name" => {
                        let part = FILE_PARTS.iter().position(|p| Some(p.1) == x.attr("text:display")).unwrap_or(0);
                        o.push(Run::Field(Field::File(part), x.text(), con(letter)));
                        *space = false;
                    }
                    "text:author-name" => {
                        // A fixed one names whoever it says, who may not be the document's author.
                        // LibreOffice puts one more space before a name of one word each time it saves it.
                        let t = x.text().trim().to_string();
                        let other = x.attr("text:fixed") == Some("true") && !t.is_empty() && self.author.as_deref().is_some_and(|a| a.trim() != t);
                        if other {
                            set(o, t, con(letter));
                        } else {
                            o.push(Run::Field(Field::Author, t, con(letter)));
                        }
                        *space = false;
                    }
                    "text:note" | "office:annotation" | "office:annotation-end" | "text:bookmark" | "text:bookmark-start" | "text:bookmark-end" | "text:soft-page-break" => {}
                    _ => self.runs(x, letter, link, o, space, depth + 1, style_scope),
                },
            }
        }
    }
}

/// If a style says the colour of the letters, and whether it is the automatic one.
fn says_color(e: &El) -> Option<bool> {
    let p = e.child("style:text-properties")?;
    let auto = p.attr("style:use-window-font-color");
    (auto.is_some() || p.attr("fo:color").is_some()).then_some(auto == Some("true"))
}

fn set(o: &mut Vec<Run>, s: String, l: Char) {
    if s.is_empty() {
        return;
    }
    if let Some(Run::Text(t, l0)) = o.last_mut() {
        if *l0 == l {
            t.push_str(&s);
            return;
        }
    }
    o.push(Run::Text(s, l));
}

/// `_20_` and friends in style names.
pub(super) fn decode(n: &str) -> String {
    let mut o = String::new();
    let mut r = n;
    while let Some(i) = r.find('_') {
        o.push_str(&r[..i]);
        let rest = &r[i + 1..];
        match rest.find('_').and_then(|f| u32::from_str_radix(&rest[..f], 16).ok().and_then(char::from_u32).map(|c| (c, f))) {
            Some((c, f)) => {
                o.push(c);
                r = &rest[f + 1..];
            }
            None => {
                o.push('_');
                r = rest;
            }
        }
    }
    o.push_str(r);
    o
}

fn class_of(c: &str) -> Option<Class> {
    Some(match c {
        "title" => Class::Title,
        "subtitle" => Class::Subtitle,
        "outline" => Class::Body,
        "notes" => Class::Notes,
        "graphic" => Class::Image,
        "object" | "orgchart" => Class::Object,
        "chart" => Class::Chart,
        "table" => Class::Table,
        "page" | "handout" => Class::SlideImage,
        "header" => Class::Header,
        "footer" => Class::Footer,
        "date-time" => Class::Date,
        "page-number" => Class::Number,
        _ => return None,
    })
}

/// The image of a frame: its SVG if all of it is understood; if not, the first one that is not an
/// SVG or a metafile of LibreOffice.
fn image_of<'a>(e: &'a El, readable: &mut dyn FnMut(&str) -> bool) -> Option<&'a El> {
    let mut imgs: Vec<&El> = e.all_items("draw:image").collect();
    for o in e.all_items("draw:object").chain(e.all_items("draw:object-ole")) {
        imgs.extend(o.all_items("draw:image"));
    }
    let bad = |i: &&El| i.attr("xlink:href").is_none_or(|h| {
        let h = h.to_ascii_lowercase();
        h.ends_with(".svg") || h.ends_with(".svm")
    });
    let svg = |i: &&&El| i.attr("xlink:href").is_some_and(|h| h.to_ascii_lowercase().ends_with(".svg"));
    let svg = imgs.iter().find(svg).filter(|i| imgs.len() == 1 || i.attr("xlink:href").is_some_and(|h| readable(h.trim_start_matches("./"))));
    svg.or(imgs.iter().find(|i| !bad(i))).or(imgs.first()).copied()
}

/// Path inside the package, only if it exists there.
fn internal_part(h: &str, names: &[String]) -> Option<String> {
    let h = h.trim().trim_start_matches("./");
    if h.contains("://") || h.starts_with('/') || h.contains("..") {
        return None;
    }
    names.iter().find(|n| n.as_str() == h).cloned()
}

pub(super) fn move_to(c: &mut Path, dx: f64, dy: f64) {
    if dx == 0. && dy == 0. {
        return;
    }
    for m in &mut c.cmds {
        match m {
            Cmd::M(x, y) | Cmd::L(x, y) => {
                *x += dx;
                *y += dy;
            }
            Cmd::C(p) => {
                for i in 0..3 {
                    p[i * 2] += dx;
                    p[i * 2 + 1] += dy;
                }
            }
            Cmd::Q(p) => {
                for i in 0..2 {
                    p[i * 2] += dx;
                    p[i * 2 + 1] += dy;
                }
            }
            Cmd::Z => {}
        }
    }
}

/// A weight that is seen as bold (`fo:font-weight`).
pub(super) fn is_bold(w: &str) -> bool {
    w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600)
}
/// How far letters are raised (`style:text-position`), in per cent.
pub(crate) fn rise(s: &str) -> i32 {
    match s.split_whitespace().next().unwrap_or("0") {
        "super" => 33,
        "sub" => -33,
        x => pct(x).unwrap_or(0.) as i32,
    }
}
/// A picture with a text of its own, which OOXML does not have: both in a group, that has what is said of
/// the whole.
fn written_over(mut f: Shape, text: Shape) -> Shape {
    let (id, name) = (f.id.take(), std::mem::take(&mut f.name));
    let (glue, click, hidden) = (std::mem::take(&mut f.glue), f.click.take(), std::mem::take(&mut f.hidden));
    let extras: Vec<_> = f.extras.extract_if(.., |e| e.0 == "layer" || e.0 == super::extras::WAYS).collect();
    let children = vec![f, text];
    let mut g = Shape::fresh(Kind::Group(vec![]));
    g.bbox = box_of(&children);
    (g.id, g.name, g.glue, g.click, g.hidden) = (id, name, glue, click, hidden);
    g.extras.extend(extras);
    g.kind = Kind::Group(children);
    g
}
/// The alternative text and the title of a shape or group.
fn labels(e: &El, f: &mut Shape) {
    let label = |k: &str| e.child(k).map(|d| d.text()).filter(|d| !d.is_empty());
    f.description = label("svg:desc");
    if let Some(t) = label("svg:title") {
        f.extras.push(("title".into(), t));
    }
}
pub fn box_of(v: &[Shape]) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (Emu::MAX, Emu::MAX, Emu::MIN, Emu::MIN);
    for f in v {
        x0 = x0.min(f.bbox.x);
        y0 = y0.min(f.bbox.y);
        x1 = x1.max(f.bbox.x.saturating_add(f.bbox.w));
        y1 = y1.max(f.bbox.y.saturating_add(f.bbox.h));
    }
    if x0 > x1 {
        return Rect::default();
    }
    Rect { x: x0, y: y0, w: x1.saturating_sub(x0), h: y1.saturating_sub(y0), ..Default::default() }
}

/// A coordinate computed in floating point, within the range `length` gives (NaN is 0).
pub(super) fn emu(v: f64) -> Emu {
    v.clamp(-1e12, 1e12) as Emu
}

/// Something drawn by hand in a page of notes or handouts, which has no place in it.
fn is_drawn(e: &El) -> bool {
    (e.n.starts_with("draw:") || e.n.starts_with("dr3d:")) && &*e.n != "draw:page-thumbnail" && e.attr("presentation:class").is_none()
}
/// In ODF the text is made to fit as the master says; in PPTX only if the shape says so itself.
fn inherit_fit(f: &mut Shape, m: &Master) {
    let (Some(b), Some(t)) = (f.placeholder, &mut f.text) else { return };
    let kind = |c: Class| if c == Class::Object { Class::Body } else { c };
    if !matches!(t.fitting, None | Some(Wrap::Nothing)) {
        return;
    }
    let same = m.shapes.iter().find(|s| s.placeholder.is_some_and(|p| kind(p.class) == kind(b.class)));
    match same.and_then(|s| s.text.as_ref()?.fitting) {
        Some(w @ Wrap::Shrink(..)) if !t.never_shrinks => t.fitting = Some(w),
        Some(Wrap::Shrink(..)) => t.fitting = Some(Wrap::Nothing),
        // There is nothing to say it does not do.
        _ => t.never_shrinks = false,
    }
}

/// The text of a master's footer or date with another run, keeping its alignment and its font.
fn with_run(body: Option<Box<Body>>, run: impl FnOnce(Char) -> Run) -> Box<Body> {
    let mut b = body.unwrap_or_default();
    b.paragraphs.truncate(1);
    if b.paragraphs.is_empty() {
        b.paragraphs.push(Paragraph::default());
    }
    let p = &mut b.paragraphs[0];
    let letter = match p.runs.first() {
        Some(r) => r.letter().clone(),
        None => p.end.clone(),
    };
    p.runs = vec![run(letter)];
    b
}

/// The box of the path of a `draw:enhanced-geometry`, and what its coordinates are computed with.
fn calc<'a>(attr: &dyn Fn(&str) -> Option<&'a str>, bbox: &Rect, mods: Vec<f64>, c: &mut Calc<'a>) -> [f64; 4] {
    let numbers = |k: &str| attr(k).map(|s| s.split_whitespace().filter_map(|x| x.parse::<f64>().ok()).collect::<Vec<_>>());
    // Without its own box, the path is in hundredths of a millimetre of the shape (or in `sub-view-size`).
    let logical = ((bbox.w as f64 / 360.).max(1.), (bbox.h as f64 / 360.).max(1.));
    let mut view = match numbers("svg:viewBox").as_deref() {
        Some(&[x, y, w, h]) if w > 0. && h > 0. => [x, y, w, h],
        said => match numbers("drawooo:sub-view-size").as_deref() {
            Some([w, h, ..]) if *w > 0. && *h > 0. => [0., 0., *w, *h],
            // What LibreOffice does not write is what its own shapes have.
            _ if said.is_none() => [0., 0., 21600., 21600.],
            _ => [0., 0., logical.0, logical.1],
        },
    };
    // A path that stretches keeps its corners as they are in a square: the longer side has more units.
    let edges = [view[2], view[3]];
    let long = logical.0 / logical.1;
    if long > 1. && attr("draw:path-stretchpoint-x").is_some() {
        view[2] *= long;
    }
    if long < 1. && attr("draw:path-stretchpoint-y").is_some() {
        view[3] /= long;
    }
    *c = Calc::new(view, logical, std::mem::take(&mut c.equations), mods);
    c.far = [(edges[0], view[2]), (edges[1], view[3])];
    view
}

/// The outline of a placeholder that is not a rectangle: its name and its numbers.
fn outline_of_place(s: &str) -> Option<(String, Vec<(String, i64)>)> {
    let mut v = s.split(' ');
    let prst = v.next().filter(|p| render::geometry::preset(p, &|_| None, 100., 100.).is_some())?;
    let v: Vec<i64> = v.take(20).map_while(|x| x.parse().ok()).collect();
    Some((prst.into(), geometry::adjust_names(prst, v.len()).into_iter().zip(v).collect()))
}

/// The outline of a `draw:enhanced-geometry`, from its attributes and its equations.
pub(super) fn outline<'a>(attr: &dyn Fn(&str) -> Option<&'a str>, equations: HashMap<&'a str, &'a str>, bbox: &Rect, warn: &mut dyn FnMut(String)) -> Kind {
    let kind = attr("draw:type").unwrap_or("non-primitive");
    let mods: Vec<f64> = attr("draw:modifiers").unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if let Some(prst) = kind.strip_prefix("ooxml-").or_else(|| kind.strip_prefix(in_text::PRESET)).filter(|t| *t != "non-primitive") {
        let names = geometry::adjust_names(prst, mods.len());
        return Kind::Geom { prst: prst.into(), aj: names.into_iter().zip(mods.iter().map(|m| *m as i64)).collect() };
    }
    let own = attr("draw:enhanced-path").is_some_and(|p| !p.trim().is_empty()) && attr("svg:viewBox").is_none_or(|v| v.split_whitespace().eq(["0", "0", "21600", "21600"]));
    if let Some(aj) = geometry::native_adjust(kind, &mods, own) {
        let prst = geometry::NATIVE.iter().find(|n| n.0 == kind).map_or("rect", |n| n.1);
        return Kind::Geom { prst: prst.into(), aj };
    }
    if kind == "round-rectangle" || kind == "round-quadrat" {
        let m = mods.first().copied().unwrap_or(3600.);
        return Kind::Geom { prst: "roundRect".into(), aj: vec![("adj".into(), (m / 21600. * 100_000.).clamp(0., 50_000.) as i64)] };
    }
    if (kind == "isosceles-triangle" || kind == "triangle") && mods.first().is_none_or(|m| (*m - 10800.).abs() < 1.) {
        return Kind::Geom { prst: "triangle".into(), aj: vec![] };
    }
    let path = attr("drawooo:enhanced-path").or(attr("draw:enhanced-path")).unwrap_or("");
    if path.trim().is_empty() || path.trim() == "M" {
        if kind != "non-primitive" && kind != "ooxml-non-primitive" && !kind.is_empty() {
            warn(format!("la forma «{kind}» se ve como un rectángulo"));
        }
        return Kind::Geom { prst: "rect".into(), aj: vec![] };
    }
    let mut c = Calc::new([0.; 4], (0., 0.), equations, vec![]);
    let view = calc(attr, bbox, mods, &mut c);
    let mut v = geometry::odf_path(path, &mut c, view[2], view[3]);
    for x in &mut v {
        move_to(x, -view[0], -view[1]);
    }
    geometry::faces(kind, &mut v);
    if v.is_empty() {
        return Kind::Geom { prst: "rect".into(), aj: vec![] };
    }
    Kind::Custom(v)
}

/// How much a shape leans to the right for each unit down, when the first thing its transform does
/// is `skewX`.
fn slant(e: &El) -> Option<f64> {
    let (angle, _) = e.attr("draw:transform")?.trim_start().strip_prefix("skewX")?.trim_start().strip_prefix('(')?.split_once(')')?;
    Some(-angle.trim().parse::<f64>().ok()?.tan()).filter(|k| (0.01..=20.).contains(&k.abs()))
}
/// OOXML cannot skew a shape, so it is its points that move, and its box grows to hold them.
fn lean(c: &mut Path, b: &mut Rect, k: f64) {
    if c.w <= 0. || c.h <= 0. || b.w <= 0 || b.h <= 0 {
        return;
    }
    let (w, h) = (b.w as f64, b.h as f64);
    // The same slant, in the units of the path.
    let q = k * (h / c.h) / (w / c.w);
    let from = (q * c.h).min(0.);
    let go = |p: &mut [f64]| p.chunks_exact_mut(2).for_each(|p| p[0] += q * p[1] - from);
    for m in &mut c.cmds {
        match m {
            Cmd::M(x, y) | Cmd::L(x, y) => *x += q * *y - from,
            Cmd::C(p) => go(p),
            Cmd::Q(p) => go(p),
            Cmd::Z => {}
        }
    }
    c.w += q.abs() * c.h;
    let wide = w + k.abs() * h;
    // The centre moves along the side of the shape, which may be turned.
    let (s, co) = b.rot.to_radians().sin_cos();
    let (cx, cy) = (b.x as f64 + w / 2. + k * h / 2. * co, b.y as f64 + h / 2. + k * h / 2. * s);
    b.w = emu(wide);
    b.x = emu((cx - wide / 2.).round());
    b.y = emu((cy - h / 2.).round());
}

/// The same for a rectangle, an ellipse or a shape of paths. False if it is another, left as it was.
fn lean_whole(f: &mut Shape, k: f64) -> bool {
    let (w, h) = (f.bbox.w as f64, f.bbox.h as f64);
    if f.bbox.fh || f.bbox.fv || w <= 0. || h <= 0. {
        return false;
    }
    let path = |cmds| Path { w, h, cmds, fill: true, line: true, shade: 0. };
    let mut paths = match &f.kind {
        Kind::Geom { prst, .. } if prst == "rect" => vec![path(vec![Cmd::M(0., 0.), Cmd::L(w, 0.), Cmd::L(w, h), Cmd::L(0., h), Cmd::Z])],
        Kind::Geom { prst, .. } if prst == "ellipse" => {
            // How far the handles of a quarter of a circle are.
            const ROUND: f64 = 0.552_284_75;
            let (x, y) = (w / 2., h / 2.);
            let (dx, dy) = (x * ROUND, y * ROUND);
            vec![path(vec![
                Cmd::M(x, 0.),
                Cmd::C([x + dx, 0., w, y - dy, w, y]),
                Cmd::C([w, y + dy, x + dx, h, x, h]),
                Cmd::C([x - dx, h, 0., y + dy, 0., y]),
                Cmd::C([0., y - dy, x - dx, 0., x, 0.]),
                Cmd::Z,
            ])]
        }
        Kind::Custom(v) => v.clone(),
        _ => return false,
    };
    let before = f.bbox.clone();
    for c in &mut paths {
        f.bbox = before.clone();
        lean(c, &mut f.bbox, k);
    }
    f.kind = Kind::Custom(paths);
    // What it was made of says nothing of this.
    f.extras.retain(|e| e.0 != super::native::KEY);
    true
}

/// Position of a shape, with its rotation (`draw:transform`).
fn odf_box(e: &El) -> Rect {
    let v = |k: &str| e.attr(k).and_then(length).unwrap_or(0);
    let (w, h) = (v("svg:width").max(0), v("svg:height").max(0));
    let mut c = Rect { x: v("svg:x"), y: v("svg:y"), w, h, ..Default::default() };
    let Some(t) = e.attr("draw:transform") else { return c };
    // Matrix [a b; d e] and translation (tx, ty): x' = a x + b y + tx.
    let (mut a, mut b, mut d, mut ee, mut tx, mut ty) = (1f64, 0f64, 0f64, 1f64, c.x as f64, c.y as f64);
    let mut r = t;
    let mut turns = 0;
    while let Some(i) = r.find('(') {
        turns += 1;
        if turns > 20 {
            break;
        }
        let op = r[..i].trim().trim_start_matches(',').trim();
        let Some(f) = r[i..].find(')') else { break };
        let args: Vec<&str> = r[i + 1..i + f].split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|x| !x.is_empty()).collect();
        r = &r[i + f + 1..];
        let num = |k: usize| args.get(k).map(|s| length(s).map(|m| m as f64).unwrap_or_else(|| s.parse::<f64>().unwrap_or(0.)));
        match op {
            "rotate" => {
                let al = args.first().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.);
                let (s, co) = al.sin_cos();
                // Rotates what has been built so far: x' = x cos + y sin, y' = -x sin + y cos.
                let m = |x: f64, y: f64| (x * co + y * s, -x * s + y * co);
                let (na, nd) = m(a, d);
                let (nb, ne) = m(b, ee);
                let (ntx, nty) = m(tx, ty);
                (a, d, b, ee, tx, ty) = (na, nd, nb, ne, ntx, nty);
            }
            "translate" => {
                tx += num(0).unwrap_or(0.);
                ty += num(1).unwrap_or(0.);
            }
            "scale" => {
                let sx = args.first().and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.);
                let sy = args.get(1).and_then(|s| s.parse::<f64>().ok()).unwrap_or(sx);
                (a, b, tx) = (a * sx, b * sx, tx * sx);
                (d, ee, ty) = (d * sy, ee * sy, ty * sy);
            }
            _ => {}
        }
    }
    let (sx, sy) = ((a * a + d * d).sqrt(), (b * b + ee * ee).sqrt());
    let (w2, h2) = (w as f64 * sx, h as f64 * sy);
    let (cx, cy) = (a * w as f64 / 2. + b * h as f64 / 2. + tx, d * w as f64 / 2. + ee * h as f64 / 2. + ty);
    let al = (b / sy.max(1e-9)).atan2(a / sx.max(1e-9));
    let rot = ((-al.to_degrees()) % 360. + 360.) % 360.;
    // A huge scale must not turn into coordinates that overflow when added.
    c.w = emu(w2);
    c.h = emu(h2);
    c.x = emu((cx - w2 / 2.).round());
    c.y = emu((cy - h2 / 2.).round());
    c.rot = if rot.abs() < 0.01 || (360. - rot).abs() < 0.01 { 0. } else { rot };
    c
}

/// The space around the text. `own` are the styles of the shape and `whole`, with those of its
/// master too; `inherits`, that saying nothing leaves it to the master. What nobody says is `usual`.
fn padding(own: &[&El], whole: &[&El], inherits: bool, usual: [Emu; 4]) -> Option<[Emu; 4]> {
    const SIDES: [&str; 4] = ["fo:padding-left", "fo:padding-top", "fo:padding-right", "fo:padding-bottom"];
    let t = "style:graphic-properties";
    let says = |c: &[&El]| SIDES.iter().chain(&["fo:padding"]).any(|k| prop(c, t, k).is_some());
    if inherits && !says(own) {
        return None;
    }
    Some([0, 1, 2, 3].map(|i| {
        // The nearest style that says that side or all of them.
        whole.iter().find_map(|e| [SIDES[i], "fo:padding"].iter().find_map(|k| prop(&[*e], t, k))).and_then(length).unwrap_or(usual[i])
    }))
}
fn is_hidden(e: &El) -> bool {
    // Only for the printer: LibreOffice neither shows it nor exports it.
    matches!(display(e), Some("none" | "printer"))
}
/// Where a shape is seen: `always`, `screen`, `printer` or `none`.
fn display(e: &El) -> Option<&str> {
    e.attr("drawooo:display").or(e.attr("draw:display"))
}
/// Where the text of a shape goes, when it has an outline of its own and it is not all of it.
fn text_area(g: &El, bbox: &Rect) -> Option<[f64; 4]> {
    let v: Vec<&str> = g.attr("draw:text-areas")?.split_whitespace().take(4).collect();
    let equations = g.all_items("draw:equation").filter_map(|e| Some((e.attr("draw:name")?, e.attr("draw:formula")?))).take(2000).collect();
    let mods = g.attr("draw:modifiers").unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() < 4 {
        return None;
    }
    let mut c = Calc::new([0.; 4], (0., 0.), equations, vec![]);
    let [x, y, w, h] = calc(&|k| g.attr(k), bbox, mods, &mut c);
    let mut n = |k: usize| c.place(v[k], k);
    let a = [(n(0) - x) / w, (n(1) - y) / h, 1. - (n(2) - x) / w, 1. - (n(3) - y) / h];
    (a.iter().all(|v| v.is_finite() && v.abs() <= 1.) && a.iter().any(|v| v.abs() > 0.002) && a[0] + a[2] < 1. && a[1] + a[3] < 1.).then_some(a)
}
/// The colour of a gradient at a place.
fn shade_at(stops: &[(f32, Color)], at: f32) -> Color {
    let k = stops.iter().position(|s| s.0 >= at).unwrap_or(stops.len());
    let (Some(b), Some(a)) = (stops.get(k).or(stops.last()), stops.get(k.saturating_sub(1))) else { return Color::from_rgb(0) };
    let f = if b.0 - a.0 > 1e-6 { ((at - a.0) / (b.0 - a.0)).clamp(0., 1.) } else { 1. };
    let one = |s: u32| {
        let c = |v: u32| (v >> s & 255) as f32;
        ((c(a.1.rgb) + (c(b.1.rgb) - c(a.1.rgb)) * f).round() as u32) << s
    };
    Color { rgb: one(16) | one(8) | one(0), alpha: a.1.alpha + (b.1.alpha - a.1.alpha) * f, auto: false }
}

/// `shape`: it is that of a shape, and not of a cell, and whether the file is one of ours.
fn body_props(c: &[&El], shape: Option<bool>) -> Body {
    let t = "style:graphic-properties";
    let a = |k: &str| prop(c, t, k);
    let mut cu = Body {
        anchor: a("draw:textarea-vertical-align").map(|v| match v {
            "middle" => TextAnchor::Medium,
            "bottom" => TextAnchor::Bottom,
            _ => TextAnchor::Top,
        }),
        ..Default::default()
    };
    let m = |k: &str| a(k).and_then(length);
    if let (Some(l), Some(t), Some(r), Some(b)) = (m("fo:padding-left"), m("fo:padding-top"), m("fo:padding-right"), m("fo:padding-bottom")) {
        cu.margins = Some([l, t, r, b]);
    } else if let Some(p) = m("fo:padding") {
        cu.margins = Some([p; 4]);
    }
    if a("style:shrink-to-fit") == Some("true") || matches!(a("draw:fit-to-size"), Some("shrink-to-fit" | "true")) {
        let part = |k: &str| a(k).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 100.);
        cu.fitting = Some(Wrap::Shrink(part("ro:font-scale").unwrap_or(1.).clamp(0.01, 1.), part("ro:line-reduction").unwrap_or(0.).clamp(0., 0.9)));
    } else if a("draw:auto-grow-height") == Some("true") || a("ro:grows") == Some("true") {
        cu.fitting = Some(Wrap::Shape);
    } else if a("draw:auto-grow-height") == Some("false") {
        cu.fitting = Some(Wrap::Nothing);
    }
    cu.never_shrinks = a("draw:fit-to-size") == Some("false");
    cu.wrap = a("fo:wrap-option").map(|w| w != "no-wrap");
    cu.columns = super::look::columns_from_odf(c);
    cu.centered = a("draw:textarea-horizontal-align") == Some("center");
    let loext = prop(c, "style:paragraph-properties", "loext:writing-mode").or_else(|| a("loext:writing-mode"));
    cu.upwards = loext == Some("bt-lr");
    cu.way = VERTICAL.into_iter().find(|v| a("ro:vertical") == Some(v));
    cu.vertical = cu.upwards || loext == Some("tb-rl90") || matches!(prop(c, "style:paragraph-properties", "style:writing-mode"), Some("tb-rl" | "tb"));
    if let (true, None, Some(ours)) = (cu.vertical, loext, shape) {
        // Its letters stand upright and its lines go from right to left: what is above for them is on the right, but
        // ODF speaks of the sides of the shape. We said it the other way round before 0.14.3, with "justify"
        // or without a side.
        let side = a("draw:textarea-horizontal-align");
        cu.way = cu.way.or((a("ro:vertical") != Some("vert")).then_some("eaVert"));
        if !ours || !matches!(side, None | Some("justify")) {
            cu.centered = cu.anchor == Some(TextAnchor::Medium);
            cu.anchor = Some(match side {
                Some("right") => TextAnchor::Top,
                Some("center") => TextAnchor::Medium,
                _ => TextAnchor::Bottom,
            });
        }
    }
    cu
}

/// A text that goes in lines as long as its paragraphs, held by the side that `across` says.
fn unwrapped(t: &mut Body, across: Option<&str>) {
    t.wrap = Some(false);
    if t.fitting == Some(Wrap::Shape) {
        t.fitting = Some(Wrap::Nothing);
    }
    if t.in_columns() {
        return;
    }
    // With no side of its own ("justify"), each paragraph goes where it says in the box.
    t.centered = match across {
        Some("left" | "right") => false,
        Some("center") => true,
        _ => t.paragraphs.iter().all(|p| p.align == Some(Align::Center)),
    };
    // Of a single line, its side is that of its paragraph.
    if let (Some(side @ ("left" | "right")), [p]) = (across, &mut t.paragraphs[..]) {
        p.align = Some(if side == "left" { Align::Left } else { Align::Right });
    }
}

/// The rows of a table fill its frame when it is taller than them, as LibreOffice shows it.
fn fill_frame(t: &mut Table, h: Emu) {
    let sum: f64 = t.rows.iter().map(|r| r.0.max(0) as f64).sum();
    // What rounding to hundredths of a millimetre leaves is not a difference.
    if sum > 0. && h as f64 > sum + 1000. * t.rows.len() as f64 {
        t.rows.iter_mut().for_each(|r| r.0 = (r.0.max(0) as f64 * h as f64 / sum).round() as Emu);
    }
}

fn space(s: &str) -> Option<Space> {
    if let Some(p) = pct(s) {
        return Some(Space::Pct(p / 100.));
    }
    length(s).map(|m| Space::Pt(m as f32 / PT as f32))
}

/// What one style says of the height of the lines, in one of three ways.
fn line_space(p: &El) -> Option<Space> {
    let points = |k: &str| p.attr(k).and_then(length).filter(|m| *m >= 0).map(|m| m as f32 / PT as f32);
    p.attr("fo:line-height").and_then(|v| if v == "normal" { Some(Space::Pct(1.)) } else { space(v) }).filter(|e| *e != Space::Pct(0.)).or_else(|| points("style:line-height-at-least").map(Space::Least)).or_else(|| points("style:line-spacing").map(Space::Added))
}

/// The underline that some letters say; what they do not say of it is as in the one that they `had`.
fn under<'s>(a: &impl Fn(&str) -> Option<&'s str>, had: Option<Under>) -> Option<Under> {
    let (style, double, width) = (a("style:text-underline-style"), a("style:text-underline-type"), a("style:text-underline-width"));
    let (mode, hue) = (a("style:text-underline-mode"), a("style:text-underline-color"));
    if [style, double, width, mode, hue].iter().all(Option::is_none) {
        return had;
    }
    let was = had.and_then(|u| u.kind).unwrap_or("none");
    let known = UNDERLINES.iter().find(|u| u.0 == if was == "words" { "sng" } else { was });
    let s = style.or(known.map(|u| u.1));
    if s.is_none() && had.is_none() {
        return None;
    }
    let s = s.unwrap_or("none");
    let double = double.map_or(known.is_some_and(|u| u.2 == "double"), |d| d == "double");
    let heavy = width.map_or(known.is_some_and(|u| u.3 == "bold"), |w| matches!(w, "bold" | "thick"));
    let words = mode.map_or(was == "words", |m| m == "skip-white-space");
    let kind = (s != "none").then(|| {
        if words && s == "solid" && !double && !heavy {
            return "words";
        }
        let same = |u: &&(&'static str, &str, &str, &str)| u.1 == s && (u.2 == "double") == double;
        UNDERLINES.iter().filter(same).find(|u| (u.3 == "bold") == heavy).or_else(|| UNDERLINES.iter().find(same)).or_else(|| UNDERLINES.iter().find(|u| u.1 == s)).map_or("sng", |u| u.0)
    });
    Some(Under { kind, color: hue.map_or(had.and_then(|u| u.color), color) })
}
/// Whether some letters are struck through, once or twice, over what they `had`.
fn struck<'s>(a: &impl Fn(&str) -> Option<&'s str>, had: Option<u8>) -> Option<u8> {
    let double = a("style:text-line-through-type").map(|t| t == "double");
    match a("style:text-line-through-style") {
        Some("none") => Some(0),
        None if double.is_none() || had.unwrap_or(0) == 0 => had,
        _ => Some(1 + double.unwrap_or(had == Some(2)) as u8),
    }
}
/// The size of some letters, from the nearest style: a length, or a part of that of the next one or of `base`.
fn font_size<'s>(said: impl Iterator<Item = &'s str>, base: Option<f32>) -> Option<f32> {
    let mut part = 1.;
    let mut any = false;
    for s in said {
        match pct(s) {
            Some(p) => (part, any) = (part * p / 100., true),
            None => return length(s).map(|v| v as f32 / PT as f32 * part).filter(|v| *v > 0. && *v < 4000.),
        }
    }
    base.filter(|_| any).map(|b| b * part).filter(|v| *v > 0. && *v < 4000.)
}
/// A margin of a paragraph: said alone or with the four (`fo:margin`), and perhaps as a part of that of the parent style.
fn margin(c: &[&El], k: &str) -> Option<Emu> {
    let mut part = 1.;
    let mut any = false;
    for p in c.iter().filter_map(|e| e.child("style:paragraph-properties")) {
        let Some(v) = p.attr(k).or_else(|| p.attr("fo:margin").filter(|_| k != "fo:text-indent")) else { continue };
        match pct(v) {
            Some(v) => (part, any) = (part * v as f64 / 100., true),
            None => return length(v).map(|v| if any { (v as f64 * part).round().clamp(-51_206_400., 51_206_400.) as Emu } else { v }),
        }
    }
    any.then_some(0)
}

/// The distance between tabs of the style that the others are over.
fn tab_of_styles(s: &El) -> Option<Emu> {
    let e = s.all_items("style:default-style").find(|e| e.attr("style:family") == Some("graphic"))?;
    length(e.child("style:paragraph-properties")?.attr("style:tab-stop-distance")?).filter(|t| super::tabs::DISTANCES.contains(t))
}
fn margins(c: &[&El], p: &mut Paragraph) {
    p.margin_left = margin(c, "fo:margin-left");
    // To say that there is none is only of use over another one.
    p.margin_right = margin(c, "fo:margin-right").filter(|m| *m != 0 || c.iter().any(|e| margin(&[e], "fo:margin-right").is_some_and(|m| m != 0)));
    p.indent = margin(c, "fo:text-indent");
    let space = |k: &str| margin(c, k).map(|m| Space::Pt(m as f32 / PT as f32));
    (p.before, p.after) = (space("fo:margin-top"), space("fo:margin-bottom"));
}
fn para_props(c: &[&El]) -> Paragraph {
    let stops = c.iter().find_map(|e| e.child("style:paragraph-properties")?.child("style:tab-stops"));
    let t = "style:paragraph-properties";
    let a = |k: &str| prop(c, t, k);
    let rtl = a("style:writing-mode").filter(|w| matches!(*w, "rl-tb" | "lr-tb" | "rl" | "lr")).map(|w| w.starts_with("rl"));
    // The side that is seen: a right-to-left paragraph starts on the right.
    let (start, end) = if rtl == Some(true) { (Align::Right, Align::Left) } else { (Align::Left, Align::Right) };
    let mut p = Paragraph {
        align: a("fo:text-align").or((rtl == Some(true)).then_some("start")).map(|v| match v {
            "center" => Align::Center,
            "end" => end,
            "right" => Align::Right,
            "left" => Align::Left,
            "justify" => Align::Just,
            _ => start,
        }),
        line_spacing: c.iter().filter_map(|e| e.child(t)).find_map(line_space),
        rtl,
        // The second one is how we said it before 0.14.3.
        tab: a("loext:tab-stop-distance").and_then(length).or_else(|| a("ro:ppt")?.split_once(" defTabSz=\"")?.1.split('"').next()?.parse().ok()).filter(|t| super::tabs::DISTANCES.contains(t)),
        fills: stops.and_then(super::tabs::from_odf),
        tabs: stops.map(|l| {
            let kind = |t: &El| match t.attr("style:type") {
                Some("center") => TabKind::Center,
                Some("right") => TabKind::Right,
                Some("char") => TabKind::Decimal,
                _ => TabKind::Left,
            };
            l.all_items("style:tab-stop").take(MAX_TABS).filter_map(|t| Some((t.attr("style:position").and_then(length)?, kind(t)))).collect()
        }),
        ..Default::default()
    };
    margins(c, &mut p);
    p
}

/// The kind of number of PPTX for a format of ODF, with what goes before and after.
fn numbered(f: &str, pre: &str, suf: &str) -> String {
    let base = match f {
        "a" => "alphaLc",
        "A" => "alphaUc",
        "i" => "romanLc",
        "I" => "romanUc",
        f if f.starts_with('\u{2460}') => "circleNumDb",
        _ => "arabic",
    };
    let end = match (pre, suf) {
        _ if base == "circleNumDb" => "Plain",
        ("(", ")") => "ParenBoth",
        (_, ")") => "ParenR",
        (_, "") if base == "arabic" => "Plain",
        _ => "Period",
    };
    format!("{base}{end}")
}
/// Whether ODF says that kind of number, and not only one like it.
pub(super) fn says_number(kind: &str) -> bool {
    let (f, pre, suf) = super::write_odp::numbering(kind);
    numbered(f, pre, suf) == kind
}

/// Bullet, left margin and indent of one level (0-based) of a list style.
fn bullet(l: &El, level: usize, o: &Odp<'_, '_>) -> (Option<Bullet>, Option<Emu>, Option<Emu>) {
    let n = (level + 1).to_string();
    let Some(x) = l.elems().find(|e| e.attr("text:level") == Some(&n)) else { return (None, None, None) };
    let props = x.child("style:list-level-properties");
    let (mut margin, mut sang) = (None, None);
    if let Some(pp) = props {
        if let Some(al) = pp.child("style:list-level-label-alignment") {
            margin = al.attr("fo:margin-left").and_then(length);
            sang = al.attr("fo:text-indent").and_then(length);
        } else {
            let before = pp.attr("text:space-before").and_then(length).unwrap_or(0);
            let width = pp.attr("text:min-label-width").and_then(length).unwrap_or(0);
            margin = Some(before + width);
            sang = Some(-width);
        }
    }
    let tp = x.child("style:text-properties");
    let col = tp.filter(|t| t.attr("style:use-window-font-color") != Some("true") && t.attr("ro:color") != Some("text")).and_then(|t| t.attr("fo:color")).and_then(color).map(Color::from_rgb);
    let size = tp.and_then(|t| BulletSize::from_odf_own(t.attr("ro:size")).or_else(|| t.attr("fo:font-size").and_then(pct).map(|p| BulletSize::Part(p / 100.))));
    let font = tp.and_then(|t| t.attr("fo:font-family").map(unquote).or_else(|| t.attr("style:font-name").map(|n| o.fonts.get(n).cloned().unwrap_or_else(|| n.to_string()))));
    let v = match &*x.n {
        "text:list-level-style-bullet" => match x.attr("text:bullet-char") {
            Some(c) if !c.is_empty() => Bullet::CharProps { c: c.chars().next().map(String::from).unwrap_or_default(), font, color: col, size },
            _ => Bullet::Nothing,
        },
        "text:list-level-style-number" => {
            let f = x.attr("style:num-format").unwrap_or("");
            if f.is_empty() {
                Bullet::Nothing
            } else {
                let suf = x.attr("style:num-suffix").unwrap_or("");
                let pre = x.attr("style:num-prefix").unwrap_or("");
                Bullet::Num { kind: numbered(f, pre, suf), start: x.attr("text:start-value").and_then(|v| v.parse().ok()).unwrap_or(1), color: col, size: size.filter(|s| *s != BulletSize::Part(1.)) }
            }
        }
        "text:list-level-style-image" => match x.attr("xlink:href").and_then(|h| o.bullets.get(h)) {
            Some(m) => Bullet::Image { middle: *m, height: super::pictures::bullet_height(x), size: BulletSize::from_odf_own(props.and_then(|p| p.attr("ro:size"))) },
            None => Bullet::CharProps { c: "•".into(), font: None, color: col, size },
        },
        _ => return (None, margin, sang),
    };
    (Some(v), margin, sang)
}

pub(crate) fn gradient(g: &El, alpha: f32) -> Gradient {
    let begin = g.attr("draw:start-color").and_then(color).unwrap_or(0);
    let end = g.attr("draw:end-color").and_then(color).unwrap_or(0xFFFFFF);
    let c = |rgb| Color { rgb, alpha, auto: false };
    let mut stops: Vec<(f32, Color)> = g
        .all_items("loext:gradient-stop")
        .filter_map(|s| Some((s.attr("svg:offset")?.parse::<f32>().ok()?.clamp(0., 1.), c(color(s.attr("loext:color-value")?)?))))
        .take(50)
        .collect();
    if stops.len() < 2 {
        stops = vec![(0., c(begin)), (1., c(end))];
    }
    // How strong the first colour and the last one are: less is darker.
    let strong = |k: &str| g.attr(k).and_then(pct).map_or(1., |v| v.clamp(0., 100.) / 100.);
    let last = stops.len() - 1;
    for (k, i) in [("draw:start-intensity", 0), ("draw:end-intensity", last)] {
        let v = strong(k);
        if v < 1. {
            let rgb = stops[i].1.rgb;
            stops[i].1.rgb = [16, 8, 0].iter().map(|n| (((rgb >> n & 0xFF) as f32 * v).round() as u32) << n).sum();
        }
    }
    blend(g, stops)
}

/// A gradient with the transparency of another one.
pub(crate) fn veil(g: &mut Gradient, v: Gradient) {
    if v.radial == g.radial && v.center == g.center && (v.radial || (v.angle - g.angle).abs() < 0.5) {
        // Both run the same way: each one has its stops.
        let at: Vec<f32> = g.stops.iter().chain(&v.stops).map(|s| s.0).collect();
        let mut stops: Vec<(f32, Color)> = at.into_iter().map(|p| (p, Color { rgb: shade_at(&g.stops, p).rgb, alpha: shade_at(&v.stops, p).alpha, auto: false })).collect();
        stops.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        stops.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4 && a.1 == b.1);
        g.stops = stops;
    } else {
        // Two that cross are not possible: the middle of the transparency.
        let mean = v.stops.iter().map(|s| s.1.alpha).sum::<f32>() / v.stops.len().max(1) as f32;
        g.stops.iter_mut().for_each(|s| s.1.alpha = mean);
    }
}

/// A colour with the transparency of a `draw:opacity`, which runs like a gradient.
pub(crate) fn see_through(g: &El, rgb: u32) -> Gradient {
    let c = |v: f32| Color { rgb, alpha: v.clamp(0., 1.), auto: false };
    let mut stops: Vec<(f32, Color)> = g
        .all_items("loext:opacity-stop")
        .filter_map(|s| Some((s.attr("svg:offset")?.parse::<f32>().ok()?.clamp(0., 1.), c(s.attr("svg:stop-opacity")?.parse().ok()?))))
        .take(50)
        .collect();
    if stops.len() < 2 {
        let v = |k: &str, d: f32| c(g.attr(k).and_then(pct).map_or(d, |p| p / 100.));
        stops = vec![(0., v("draw:start", 1.)), (1., v("draw:end", 0.))];
    }
    blend(g, stops)
}

/// Whether every part of a path ends where it began.
pub(super) fn closed(cmds: &[Cmd]) -> bool {
    let (mut begin, mut at) = ((0., 0.), (0., 0.));
    let mut open = false;
    for c in cmds {
        match *c {
            Cmd::M(x, y) => {
                if open && at != begin {
                    return false;
                }
                (begin, at, open) = ((x, y), (x, y), false);
            }
            Cmd::L(x, y) | Cmd::C([.., x, y]) | Cmd::Q([.., x, y]) => (at, open) = ((x, y), true),
            Cmd::Z => (at, open) = (begin, false),
        }
    }
    !open || at == begin
}

/// How a gradient runs: its border, its direction and whether it starts at the centre.
fn blend(g: &El, mut stops: Vec<(f32, Color)>) -> Gradient {
    let style = g.attr("draw:style").unwrap_or("linear");
    let border = g.attr("draw:border").and_then(pct).unwrap_or(0.).clamp(0., 100.) / 100.;
    let angle = ((90. - degrees(g.attr("draw:angle").unwrap_or("0"))) % 360. + 360.) % 360.;
    // This one starts in the middle, so its border is outside.
    if style == "axial" {
        let at = |p: f32, side: f32| 0.5 + side * p * (1. - border) / 2.;
        let mut v: Vec<(f32, Color)> = stops.iter().rev().map(|(p, c)| (at(*p, -1.), *c)).collect();
        v.extend(stops.iter().map(|(p, c)| (at(*p, 1.), *c)));
        return Gradient { stops: v, angle: angle as f32, radial: false, square: false, center: (0.5, 0.5), stays: false };
    }
    // The border is the unblended part at the start.
    if border > 0. {
        for p in &mut stops {
            p.0 = border + p.0 * (1. - border);
        }
        stops.insert(0, (0., stops[0].1));
    }
    match style {
        "radial" | "ellipsoid" | "square" | "rectangular" => {
            // In ODF the start colour is on the outside; in OOXML the first stop is the centre.
            let v = stops.iter().rev().map(|(p, c)| (1. - p, *c)).collect();
            let at = |k: &str| g.attr(k).and_then(pct).map_or(0.5, |p| (p / 100.).clamp(0., 1.));
            Gradient { stops: v, angle: 0., radial: true, square: matches!(style, "square" | "rectangular"), center: (at("draw:cx"), at("draw:cy")), stays: false }
        }
        _ => Gradient { stops, angle: angle as f32, radial: false, square: false, center: (0.5, 0.5), stays: false },
    }
}

/// The lines around a cell that are not whole.
pub(super) const BORDERS: [(&str, DashStyle); 5] = [("dotted", DashStyle::Point), ("dashed", DashStyle::Dash), ("fine-dashed", DashStyle::ShortDash), ("dash-dot", DashStyle::ShortDashDot), ("dash-dot-dot", DashStyle::ShortDashDotDot)];
/// `0.5pt solid #000000` to a line.
fn odf_border(s: &str, exact: bool) -> Option<Line> {
    let t: Vec<&str> = s.split_whitespace().collect();
    if t.is_empty() || t[0] == "none" || t.contains(&"none") {
        return Some(Line::default());
    }
    // LibreOffice draws the borders of these tables, and takes them to PPTX, twice as wide as it says.
    let width = t.iter().find_map(|x| length(x)).map_or(9525, |v| v.clamp(0, 10_000_000) * if exact { 1 } else { 2 });
    let col = t.iter().find_map(|x| color(x)).unwrap_or(0);
    let dash = BORDERS.iter().find(|b| t.contains(&b.0)).map_or(DashStyle::Solid, |b| b.1);
    let double = t.iter().any(|k| k.starts_with("double") || k.starts_with("thinthick") || k.starts_with("thickthin"));
    Some(Line { color: Some(Color::from_rgb(col)), width, dash, double, ..Default::default() })
}
