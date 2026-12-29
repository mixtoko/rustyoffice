//! Shapes of a text document as LibreOffice Writer keeps them.
use super::*;
use ooxml::shapes::text_area;

/// What a shape needs from the document it goes to.
pub trait Host {
    /// The paragraphs of the shape with that number.
    fn text(&mut self, id: u32) -> Option<String>;
    /// An automatic graphic style with those properties; the one on `top` also says how the text
    /// goes around it. `text` is a shape whose text belongs to the document.
    fn style(&mut self, properties: &str, inside: &str, top: bool, text: bool) -> String;
    /// `style:text-properties` with the letter of the text of the shape with that number, which
    /// LibreOffice draws fontwork with.
    fn letter(&mut self, _id: u32) -> Option<String> {
        None
    }
    /// The shapes that some line is glued to, by their number.
    fn glued(&self) -> &HashMap<u32, Shape>;
    /// The attributes of a `draw:control`, from what is kept of it. Without them it goes as its picture.
    fn control(&mut self, _kept: &str, _middle: usize) -> Option<String> {
        None
    }
    /// The object of the chart with that number.
    fn chart(&mut self, _i: usize) -> Option<String> {
        None
    }
}

/// Gradients, dashes, arrowheads and pictures that the shapes name.
#[derive(Default)]
pub struct Definitions(CommonStyles);
impl Definitions {
    /// For `office:styles`.
    pub fn xml(&self) -> String {
        definitions(&self.0)
    }
}

/// The pictures of the document: path of each one and natural size of the cropped ones.
#[derive(Default)]
pub struct Media {
    pub paths: Vec<String>,
    pub sizes: HashMap<usize, (Emu, Emu)>,
}

fn context<'a>(p: &'a Pres, definitions: &'a mut Definitions, media: &'a Media) -> Ctx<'a> {
    Ctx { p, auto: Auto::default(), com: &mut definitions.0, media: &media.paths, sizes: &media.sizes, master: 0, master_name: "Patron1".into(), in_master: false, drawing: false, page_idx: 0, alive: Default::default(), lines: Default::default(), para_targets: Default::default(), para_shape: None, named: Default::default(), worn: None }
}
/// The fill of a shape, as the attributes of its style.
pub fn fill(f: &Shape, definitions: &mut Definitions, media: &Media) -> String {
    let p = Pres::default();
    let mut ctx = context(&p, definitions, media);
    f.fill.as_ref().map_or_else(|| " draw:fill=\"none\"".into(), |r| fill_of(r, f, &mut ctx))
}

/// Writes a shape whose position is already that of the page; `attrs` are those of its anchor.
pub fn shape(o: &mut String, f: &Shape, attrs: &str, definitions: &mut Definitions, media: &Media, h: &mut dyn Host) {
    let p = Pres::default();
    let mut ctx = context(&p, definitions, media);
    write_shape(o, f, Some(attrs), &mut ctx, h);
}

fn write_shape(o: &mut String, f: &Shape, attrs: Option<&str>, ctx: &mut Ctx, h: &mut dyn Host) {
    let top = attrs.is_some();
    let attrs = attrs.unwrap_or("");
    let name = if f.name.is_empty() { String::new() } else { format!(" draw:name=\"{}\"", xml_escape(&f.name)) };
    let glued = |id: &u32| h.glued().contains_key(id);
    let name = match f.id.filter(glued) {
        Some(id) => format!("{name} xml:id=\"shape{id}\" draw:id=\"shape{id}\""),
        None => name,
    };
    let ends = f.link.map_or([None; 2], |l| [l.begin, l.end]).map(|e| e.filter(|e| glued(&e.0)));
    let title = super::super::extras::get(&f.extras, "title").map(|t| format!("<svg:title>{}</svg:title>", xml_escape(t))).unwrap_or_default();
    let description = title + &f.description.as_ref().map(|d| format!("<svg:desc>{}</svg:desc>", xml_escape(d))).unwrap_or_default();
    let mut g = match &f.fill {
        Some(r) => fill_of(r, f, ctx),
        None => " draw:fill=\"none\"".into(),
    };
    g += &match &f.line {
        Some(l) => line_attrs(l, ctx),
        None => " draw:stroke=\"none\"".to_string(),
    };
    match &f.kind {
        Kind::Group(v) => {
            let st = h.style("", "", top, false);
            let _ = write!(o, "<draw:g{name} draw:style-name=\"{st}\"{attrs}>{description}");
            for s in v {
                write_shape(o, s, None, ctx, h);
            }
            o.push_str("</draw:g>");
        }
        Kind::Image { middle, clip } => {
            if let Some(c) = super::super::extras::get(&f.extras, super::super::extras::CONTROL).and_then(|c| h.control(c, *middle)) {
                let _ = write!(o, "<draw:control{name}{attrs}{}{c}>{description}</draw:control>", position(&Rect { rot: 0., ..f.bbox }));
                return;
            }
            let Some(path) = ctx.media.get(*middle) else { return };
            if let Some((w, hh)) = ctx.sizes.get(middle).filter(|_| clip.iter().any(|v| *v != 0.)) {
                let v = |i: usize, d: Emu| cm((clip[i] * d as f64).round() as Emu);
                let _ = write!(g, " fo:clip=\"rect({}, {}, {}, {})\"", v(1, *hh), v(2, *w), v(3, *hh), v(0, *w));
            }
            g += &super::super::look::odf_style(&f.look, true);
            if f.bbox.fh || f.bbox.fv {
                g += &mirror(&f.bbox);
            }
            let st = h.style(&g, "", top, false);
            let map = map_of(f, ctx);
            let _ = write!(o, "<draw:frame{name} draw:style-name=\"{st}\"{attrs}{}><draw:image xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>{map}{description}</draw:frame>", position(&f.bbox), xml_escape(path));
        }
        Kind::Connector(p) if f.text.is_none() && ends.iter().any(Option::is_some) => {
            let st = h.style(&g, "", top, false);
            let kind = if p.starts_with("bent") { "standard" } else if p.starts_with("curved") { "curve" } else { "line" };
            let lines = ends.map(|e| e.and_then(|e| h.glued().get(&e.0)).map_or(0., super::super::connectors::out_of));
            let mut way = super::super::connectors::written_skew(f, lines) + &super::super::connectors::route(f);
            for (k, (id, idx)) in ["start", "end"].into_iter().zip(ends).filter_map(|(k, e)| Some((k, e?))) {
                let _ = write!(way, " draw:{k}-shape=\"shape{id}\"");
                if let Some(g) = odf_point(idx) {
                    let _ = write!(way, " draw:{k}-glue-point=\"{g}\"");
                }
            }
            let ((x1, y1), (x2, y2)) = f.bbox.ends();
            let p = |v: f64| cm(v.round() as Emu);
            let _ = write!(o, "<draw:connector{name} draw:style-name=\"{st}\"{attrs} draw:type=\"{kind}\"{way} svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\">{description}<text:p/></draw:connector>", p(x1), p(y1), p(x2), p(y2));
        }
        Kind::Connector(p) if f.text.is_none() && matches!(p.as_str(), "line" | "straightConnector1") => {
            let st = h.style(&g, "", top, false);
            let ((x1, y1), (x2, y2)) = f.bbox.ends();
            let p = |v: f64| cm(v.round() as Emu);
            let _ = write!(o, "<draw:line{name} draw:style-name=\"{st}\"{attrs} svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\">{description}<text:p/></draw:line>", p(x1), p(y1), p(x2), p(y2));
        }
        Kind::Chart(i) => {
            let Some(object) = h.chart(*i) else { return };
            let st = h.style(" draw:ole-draw-aspect=\"1\"", "", top, false);
            let _ = write!(o, "<draw:frame{name} draw:style-name=\"{st}\"{attrs}{}>{object}{description}</draw:frame>", position(&Rect { rot: 0., ..f.bbox }));
        }
        Kind::Table(_) => {}
        k => {
            // The insets that OOXML supposes; ODF has none.
            let margins = f.text.as_ref().map(|t| t.margins.unwrap_or([91_440, 45_720, 91_440, 45_720]));
            let body = Body { margins, anchor: f.text.as_ref().and_then(|t| t.anchor).or(Some(TextAnchor::Top)), ..f.text.as_deref().cloned().unwrap_or_default() };
            let text = f.id.filter(|_| f.text.is_some()).and_then(|i| h.text(i));
            // The default of the document is not to wrap: LibreOffice then puts the text outside the shape.
            let body = Body { wrap: body.wrap.or(text.is_some().then_some(true)), ..body };
            let warp = body.warp.is_some();
            // The text of a shape of Writer is a frame of its own: its sides are those of its letters.
            let columns = body.in_columns();
            g += if warp { " draw:textarea-horizontal-align=\"center\"" } else { " draw:textarea-horizontal-align=\"justify\"" };
            g += &(body_attrs(&body, false, false) + &super::margins(&body));
            if super::turned(&body) {
                g += if body.upwards { " loext:writing-mode=\"bt-lr\"" } else { " loext:writing-mode=\"tb-rl90\"" };
            }
            g += &super::super::look::odf_style(&f.look, false);
            // Without it LibreOffice shrinks the shape to the text.
            if !matches!(body.fitting, Some(Wrap::Shape)) {
                let [l, t, r, b] = area(&f.kind).map(|v| v as f64);
                let m = margins.unwrap_or_default();
                let side = |size: Emu, free: f64, m: Emu| cm(((size as f64 * (1. - free)) as Emu - m).max(0));
                let _ = write!(g, " fo:min-height=\"{}\" fo:min-width=\"{}\"", side(f.bbox.h, t + b, m[1] + m[3]), side(f.bbox.w, l + r, m[0] + m[2]));
            }
            let pp = if columns { super::vertical_text(false) } else { "" };
            // Fontwork is drawn with the letter of its shape, not of the document's frames.
            let st = match f.id.filter(|_| warp) {
                Some(id) => {
                    let letter = h.letter(id).unwrap_or_default();
                    h.style(&g, &format!("{pp}{letter}"), top, false)
                }
                None => h.style(&g, pp, top, text.is_some()),
            };
            // The routed connectors go as the shape they are drawn as.
            let as_shape = match k {
                Kind::Connector(p) => {
                    let bends = super::super::extras::get(&f.extras, "bend").or(super::super::extras::get(&f.extras, "bends")).unwrap_or("");
                    let aj = bends.split(',').enumerate().filter_map(|(k, v)| Some((format!("adj{}", k + 1), v.parse().ok()?))).collect();
                    Shape { kind: Kind::Geom { prst: p.clone(), aj }, ..f.clone() }
                }
                _ => f.clone(),
            };
            let name = if super::super::extras::get(&f.extras, super::super::extras::PICTURE).is_some() { format!("{name} ro:picture=\"true\"") } else { name };
            let name = name + &super::super::look::odf_own(&super::super::look::Look { ratio: None, outline: None, ..f.look.clone() });
            let _ = write!(o, "<draw:custom-shape{name} draw:style-name=\"{st}\"{attrs}{}>{description}{}{}{}</draw:custom-shape>", position(&Rect { rot: super::super::groups::mirrored_turn(f.bbox.rot, f.bbox.fh != f.bbox.fv), ..f.bbox }), super::super::glue::write(f), text.as_deref().unwrap_or("<text:p/>"), geometry_in_text(&as_shape, text.is_some()));
        }
    }
}

/// The part of the box that the text leaves free.
fn area(k: &Kind) -> [f32; 4] {
    match k {
        Kind::Geom { prst, .. } => text_area(prst),
        _ => [0.; 4],
    }
}

/// The outline, marked if it holds text.
fn geometry_in_text(f: &Shape, text: bool) -> String {
    let mut x = odf_geometry(f);
    if text {
        x = x.replacen("draw:type=\"ooxml-", &format!("draw:type=\"{}", crate::slides::read_odp::in_text::PRESET), 1);
    }
    x
}

/// The gradient behind a paragraph, as the attributes of its style.
pub fn shade(g: &ooxml::shade::Gradient, definitions: &mut Definitions) -> String {
    use ooxml::shade::Kind;
    let stops = g.stops.iter().map(|s| (s.0, Color { rgb: s.1, alpha: 1., auto: false })).collect();
    let (angle, center) = match g.kind {
        Kind::Linear(a) => (a, (0.5, 0.5)),
        Kind::Round(x, y) | Kind::Square(x, y) => (0., (x, y)),
    };
    let g = Gradient { stops, angle, radial: !matches!(g.kind, Kind::Linear(_)), square: matches!(g.kind, Kind::Square(..)), center, stays: false };
    let (p, media) = Default::default();
    gradient_attrs(&g, None, &mut context(&p, definitions, &media))
}
