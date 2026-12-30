//! What ODF drawings have and OOXML lacks, carried through the in-memory PPTX so that saving to
//! ODG again keeps it: each shape's ODF-only attributes (its layer, its exact hatch) in an
//! extension of its `p:nvPr`, and the drawing's layer set in an extension of `p:presentation`.
//! PowerPoint skips extensions it does not know, so a PPTX written from them stays valid.
use ooxml::drawing_scale::Scale;
use super::dom::{xml_escape, El};
use super::model::Layer;
use ooxml::xml::Node;

/// Extension URI and namespace of RustyOffice's ODF attributes.
pub const URI: &str = "urn:rustyoffice:odf";
/// Attributes a shape can carry: its layer, its exact hatch, and whether a line is a dimension
/// line (`draw:measure`); its own glue points and the ones a connector uses (`glue`); what a shape
/// of LibreOffice was made of (`native`).
pub const KEYS: [&str; 33] = [BESIDE, DASHES, WAYS, EVEN, STYLE, super::equations::KEY, FIGURES, ROUNDED, CURVED, WARPED, TEMPLATE, LEANS, MEASURED, CAPTION, TIPS, FRAME, TINT, TILE, RIM, "layer", "hatch", "measure", "glue", "joins", "sides", "ends", PLAIN, DISPLAY, SKEWS, STUBS, SPACING, RUNS, super::native::KEY];
/// What only PowerPoint says of a shape (`ppt_kept`): not one of `KEYS`, in a PPTX it goes in its place.
pub(super) const OWN: &str = "ppt";
/// The name of its style (`object_styles`).
pub(super) const STYLE: &str = "style";
/// A curved connector that LibreOffice draws as PowerPoint does, and not in its own way.
pub(super) const ROUNDED: &str = "rounded";
/// What ODF says of a fontwork and its warp does not (`fontwork::told`).
pub(super) const WARPED: &str = "warped";
/// How its text goes along its outline (`curved`).
pub(super) const CURVED: &str = "curved";
/// A `draw:rect`, a `draw:ellipse` or a path, instead of a custom shape.
pub(super) const PLAIN: &str = "plain";
/// The template of LibreOffice a table was made with, while it has no style of PowerPoint.
pub(super) const TEMPLATE: &str = "template";
/// How much a picture leans to the right for each unit down, around its middle.
pub(super) const LEANS: &str = "leans";
/// What a dimension line says and is not drawn (`measured`).
pub(super) const MEASURED: &str = "measured";
/// The letters of its length (`measured`).
pub(super) const FIGURES: &str = "figures";
/// What somebody wrote beside its length, or instead of it (`measured`).
pub(super) const BESIDE: &str = "beside";
/// What the line of a caption is made from (`caption`).
pub(super) const CAPTION: &str = "caption";
/// How big its arrowheads are, exactly (`tips`).
pub(super) const TIPS: &str = "tips";
/// The dashes of its line as ODF says them, when they are not one of those of OOXML (`tips`).
pub(super) const DASHES: &str = "dashes";
/// Where ODF puts its text, when it is not said as it would be here (`frame`).
pub(super) const FRAME: &str = "frame";
/// Its lines are as tall as its letters say, whatever their font is (`style:font-independent-line-spacing`).
pub(super) const EVEN: &str = "even";
/// That one, among what the style of the shape says of its paragraphs.
pub(super) fn with_even(pp: &str, extras: &[(String, String)]) -> String {
    const SAID: &str = "<style:paragraph-properties style:font-independent-line-spacing=\"true\"";
    match pp.strip_prefix("<style:paragraph-properties") {
        _ if get(extras, EVEN).is_none() => pp.into(),
        Some(rest) => format!("{SAID}{rest}"),
        None => format!("{SAID}/>{pp}"),
    }
}
/// The glow of the text, `radius rrggbb opacity`. PPTX has it in each run, so it is not an attribute of the extension.
pub(super) const LETTERS: &str = "letters";
/// The line of a picture goes around it instead of half over it.
pub(super) const RIM: &str = "rim";
/// How big a repeated picture is as a part of its shape, and how far its rows or columns are moved.
pub(super) const TILE: &str = "tile";
/// Red, green, blue and gamma of a picture, in per cent.
pub(super) const TINT: &str = "tint";
pub(super) const TINTS: [(&str, i32, i32, i32); 4] = [("draw:red", 0, -100, 100), ("draw:green", 0, -100, 100), ("draw:blue", 0, -100, 100), ("draw:gamma", 100, 1, 1000)];
/// `draw:display` of one that is only for the screen or only for the printer.
pub(super) const DISPLAY: &str = "display";
/// `draw:line-skew` of a connector, and the way it had with it.
pub(super) const SKEWS: &str = "skews";
/// A connector of lines (`draw:type="lines"`): straight, but for a bit at each end.
pub(super) const STUBS: &str = "lines";
/// Which way connectors leave each of its own glue points, with commas.
pub(super) const WAYS: &str = "ways";
/// How far from its shapes a connector bends: across and down, at its start and at its end.
pub(super) const SPACING: &str = "spacing";
pub(super) const SPACINGS: [&str; 4] = ["draw:start-line-spacing-horizontal", "draw:start-line-spacing-vertical", "draw:end-line-spacing-horizontal", "draw:end-line-spacing-vertical"];
/// How a gradient runs in ODF, when OOXML has nothing like it: `style angle cx cy border|` and how it was
/// written there, to know if it is still the same.
pub(super) const RUNS: &str = "gradient";
/// A shape of a text that is a picture cut to it (`ro:picture`).
pub const PICTURE: &str = "picture";
/// What the control of a form of a text is, in a group: see `text::controls`.
pub(crate) const CONTROL: &str = "control";
/// The layers every ODF drawing has; shapes on `layout` say nothing.
pub const STANDARD_LAYERS: [&str; 5] = ["layout", "background", "backgroundobjects", "controls", "measurelines"];
/// Most layers kept (a drawing with more is hostile).
const MAX_LAYERS: usize = 256;

/// `p:extLst` for a shape's `p:nvPr`, or nothing.
pub fn shape_ext(extras: &[(String, String)]) -> String {
    let attrs: String = extras.iter().filter(|(k, _)| KEYS.contains(&k.as_str())).map(|(k, v)| format!(" {k}=\"{}\"", xml_escape(v))).collect();
    if attrs.is_empty() {
        return String::new();
    }
    ext(&attrs)
}
/// `p:extLst` with some attributes, each after a space.
pub fn ext(attrs: &str) -> String {
    format!("<p:extLst><p:ext uri=\"{URI}\"><ro:odf xmlns:ro=\"{URI}\"{attrs}/></p:ext></p:extLst>")
}
/// `a:extLst` of a cell with its exact hatch.
pub fn cell_ext(hatch: &str) -> String {
    ext(&format!(" hatch=\"{}\"", xml_escape(hatch))).replace("p:ext", "a:ext")
}
/// That hatch, from `a:tcPr`, or that of a background, from `p:bgPr`.
pub fn cell_hatch(pr: &Node) -> Option<String> {
    let e = pr.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(URI))?.child("odf")?;
    Some(e.attr("hatch")?.chars().take(1000).collect())
}

/// The carried attributes of a shape, from its non-visual properties (`p:nvSpPr`...).
pub fn read_shape(nv: &Node) -> Vec<(String, String)> {
    let Some(e) = nv.child("nvPr").and_then(|n| n.child("extLst")).and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(URI))).and_then(|e| e.child("odf")) else { return vec![] };
    KEYS.iter().filter_map(|k| Some((k.to_string(), e.attr(k)?.chars().take(match *k {
        super::native::KEY => super::native::MAX,
        super::equations::KEY => super::equations::MAX,
        _ => 1000,
    }).collect()))).collect()
}

/// Value of a carried attribute.
pub fn get<'a>(extras: &'a [(String, String)], k: &str) -> Option<&'a str> {
    extras.iter().find(|x| x.0 == k).map(|x| x.1.as_str())
}

/// `p:extLst` for `p:presentation` with the layer set, or nothing.
pub fn layers_ext(layers: &[Layer], scale: Scale) -> String {
    let kept = scale != Scale::default();
    if layers.is_empty() && !kept {
        return String::new();
    }
    let v: String = layers.iter().map(|l| format!("<ro:layer name=\"{}\" visible=\"{}\" printable=\"{}\" locked=\"{}\"{}/>", xml_escape(&l.name), l.visible as u8, l.printable as u8, l.locked as u8, [" title", " desc"].iter().zip(&l.says).filter(|x| !x.1.is_empty()).map(|(k, v)| format!("{k}=\"{}\"", xml_escape(v))).collect::<String>())).collect();
    let scale = if kept { format!(" scale=\"{}\"", scale.written()) } else { String::new() };
    format!("<p:extLst><p:ext uri=\"{URI}\"><ro:layers xmlns:ro=\"{URI}\"{scale}>{v}</ro:layers></p:ext></p:extLst>")
}

/// Extension that says that lines are as tall as the font shown.
const LINES: &str = "urn:rustyoffice:lines";
/// Extension that says that the spaces of two paragraphs are not added up.
const GAPS: &str = "urn:rustyoffice:gaps";
/// Extension that says that it was an ODP or an ODG.
const WAS_ODF: &str = "urn:rustyoffice:was-odf";
/// Adds them to the `p:extLst` of `p:presentation`.
pub fn with_marks(mut ext: String, [font_lines, greatest_gap, from_odf]: [bool; 3]) -> String {
    for (uri, name) in [(LINES, "lines"), (GAPS, "gaps"), (WAS_ODF, "was-odf")].into_iter().zip([font_lines, greatest_gap, from_odf]).filter(|x| x.1).map(|x| x.0) {
        let own = format!("<p:ext uri=\"{uri}\"><ro:{name} xmlns:ro=\"{URI}\"/></p:ext></p:extLst>");
        ext = ext.strip_suffix("</p:extLst>").unwrap_or("<p:extLst>").to_string() + &own;
    }
    ext
}
/// Extension with the margins of the pages: left, top, right and bottom. OOXML has none.
const MARGINS: &str = "urn:rustyoffice:margins";
pub fn with_margins(ext: String, m: [i64; 4]) -> String {
    if m == [0; 4] {
        return ext;
    }
    let own = format!("<p:ext uri=\"{MARGINS}\"><ro:margins xmlns:ro=\"{URI}\" of=\"{} {} {} {}\"/></p:ext></p:extLst>", m[0], m[1], m[2], m[3]);
    ext.strip_suffix("</p:extLst>").unwrap_or("<p:extLst>").to_string() + &own
}
pub fn read_margins(pres: &Node) -> [i64; 4] {
    let said = pres.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(MARGINS))?.child("margins")?.attr("of"));
    let mut m = [0; 4];
    said.into_iter().flat_map(str::split_whitespace).zip(&mut m).for_each(|(v, m)| *m = v.parse().unwrap_or(0).clamp(0, 100_000_000));
    m
}
fn marked(pres: &Node, uri: &str) -> bool {
    pres.child("extLst").is_some_and(|l| l.all_items("ext").any(|e| e.attr("uri") == Some(uri)))
}
pub fn read_lines(pres: &Node) -> bool {
    marked(pres, LINES)
}
pub fn read_gaps(pres: &Node) -> bool {
    marked(pres, GAPS)
}
pub fn was_odf(pres: &Node) -> bool {
    marked(pres, WAS_ODF)
}

fn own_ext(pres: &Node) -> Option<&Node> {
    pres.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(URI))?.child("layers")
}
/// The scale carried in `p:presentation`.
pub fn read_scale(pres: &Node) -> Scale {
    own_ext(pres).and_then(|e| Scale::read(e.attr("scale")?)).unwrap_or_default()
}
/// The layer set carried in `p:presentation`.
pub fn read_layers(pres: &Node) -> Vec<Layer> {
    let Some(e) = own_ext(pres) else { return vec![] };
    let on = |l: &Node, k: &str| l.attr(k) != Some("0");
    e.all_items("layer").take(MAX_LAYERS).filter_map(|l| Some(Layer { name: l.attr("name").filter(|n| !n.is_empty())?.chars().take(200).collect(), visible: on(l, "visible"), printable: on(l, "printable"), locked: l.attr("locked") == Some("1"), says: ["title", "desc"].map(|k| l.attr(k).unwrap_or_default().chars().take(1000).collect()) })).collect()
}

/// The layer set of an ODF drawing (`office:master-styles/draw:layer-set`). Standard layers with
/// their usual settings say nothing and are left out.
pub fn read_layer_set(styles: &El) -> Vec<Layer> {
    let Some(set) = styles.path(&["office:master-styles", "draw:layer-set"]) else { return vec![] };
    let mut v = vec![];
    for l in set.all_items("draw:layer").take(MAX_LAYERS) {
        let Some(name) = l.attr("draw:name").filter(|n| !n.is_empty()) else { continue };
        let display = l.attr("draw:display").unwrap_or("always");
        let layer = Layer { name: name.chars().take(200).collect(), visible: matches!(display, "always" | "screen"), printable: matches!(display, "always" | "printer"), locked: l.attr("draw:protected") == Some("true"), says: ["svg:title", "svg:desc"].map(|k| l.child(k).map(|x| x.text().chars().take(1000).collect()).unwrap_or_default()) };
        if STANDARD_LAYERS.contains(&name) && layer.visible && layer.printable && !layer.locked && layer.says.iter().all(String::is_empty) {
            continue;
        }
        if !v.iter().any(|x: &Layer| x.name == layer.name) {
            v.push(layer);
        }
    }
    v
}

/// `draw:layer-set` with the standard layers and then the drawing's own.
pub fn layer_set_xml(layers: &[Layer]) -> String {
    let mut s = String::from("<draw:layer-set>");
    let one = |s: &mut String, l: &Layer| {
        let display = match (l.visible, l.printable) {
            (true, true) => "",
            (true, false) => " draw:display=\"screen\"",
            (false, true) => " draw:display=\"printer\"",
            (false, false) => " draw:display=\"none\"",
        };
        let locked = if l.locked { " draw:protected=\"true\"" } else { "" };
        let says: String = ["title", "desc"].iter().zip(&l.says).filter(|x| !x.1.is_empty()).map(|(k, v)| format!("<svg:{k}>{}</svg:{k}>", xml_escape(v))).collect();
        let end = if says.is_empty() { "/>".into() } else { format!(">{says}</draw:layer>") };
        s.push_str(&format!("<draw:layer draw:name=\"{}\"{display}{locked}{end}", xml_escape(&l.name)));
    };
    for n in STANDARD_LAYERS {
        let l = layers.iter().find(|l| l.name == n).cloned().unwrap_or(Layer { name: n.into(), visible: true, printable: true, locked: false, says: Default::default() });
        one(&mut s, &l);
    }
    for l in layers.iter().filter(|l| !STANDARD_LAYERS.contains(&l.name.as_str())) {
        one(&mut s, l);
    }
    s + "</draw:layer-set>"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_and_layer_extensions_go_and_come_back() {
        let extras = vec![("layer".to_string(), "Cotas & \"notas\"".to_string()), ("hatch".to_string(), "45 0.1cm 2".to_string())];
        let s = shape_ext(&extras);
        let nv = Node::read(format!("<p:nvSpPr xmlns:p=\"p\"><p:cNvPr id=\"2\" name=\"x\"/><p:nvPr>{s}</p:nvPr></p:nvSpPr>").as_bytes()).unwrap();
        assert_eq!(read_shape(&nv), extras);
        assert_eq!(get(&extras, "hatch"), Some("45 0.1cm 2"));
        assert!(shape_ext(&[]).is_empty());
        let layers = vec![Layer { name: "Capa 1".into(), visible: false, printable: true, locked: true, says: ["Cotas & \"más\"".into(), "De obra\ny reforma".into()] }, Layer { name: "layout".into(), visible: true, printable: false, locked: false, says: Default::default() }];
        let p = Node::read(format!("<p:presentation xmlns:p=\"p\"><p:sldSz cx=\"1\" cy=\"1\"/>{}</p:presentation>", layers_ext(&layers, Scale::default())).as_bytes()).unwrap();
        assert_eq!(read_layers(&p), layers);
        let set = layer_set_xml(&layers);
        assert!(set.starts_with("<draw:layer-set><draw:layer draw:name=\"layout\" draw:display=\"screen\"/>"), "{set}");
        assert!(set.contains("<draw:layer draw:name=\"Capa 1\" draw:display=\"printer\" draw:protected=\"true\"><svg:title>"));
        let styles = super::super::dom::read(format!("<office:document-styles><office:master-styles>{set}</office:master-styles></office:document-styles>").as_bytes()).unwrap();
        let mut back = read_layer_set(&styles);
        back.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(back, layers);
    }
}
