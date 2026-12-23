//! Documents inside of a sheet. Each one is in the `oleObjects` of the sheet, with its place and
//! its picture since Excel 2010, and has a shape in the VML drawing of the notes and the controls,
//! which is all there was before. They are arranged as the controls are, and so they are one kind
//! of them.
use crate::form_controls::{has_controls, well_formed, Control, Kind};
use crate::light_sort::LightSort as _;
use crate::shared_parts::SharedParts;
use crate::xml::Node;
use crate::{Package, Relationships};
use std::collections::{HashMap, HashSet};

/// A picture larger than this is not shown.
const MAX_PICTURE: usize = 64 << 20;

/// The corners that an `anchor` says, in cells and pixels.
fn corners(a: &Node) -> Option<[u32; 8]> {
    let mut v = [0; 8];
    for (k, end) in ["from", "to"].into_iter().enumerate() {
        let e = a.child(end)?;
        for (j, name) in ["col", "colOff", "row", "rowOff"].into_iter().enumerate() {
            let n = e.child(name)?.text.trim().parse::<i64>().ok()?;
            v[k * 4 + j] = if j % 2 == 1 { n / 9525 } else { n }.clamp(0, 1 << 20) as u32;
        }
    }
    Some(v)
}
/// The corners and the relationship of the picture of each shape of a VML drawing.
fn shapes(q: &mut Package, part: &str) -> HashMap<String, ([u32; 8], Option<String>)> {
    let Some(n) = q.part(part).ok().filter(|b| has_controls(b)).and_then(|b| Node::read(&well_formed(b)).ok()) else { return HashMap::new() };
    let mut v = HashMap::new();
    for e in n.all_items("shape").take(crate::form_controls::MAX) {
        let (Some(id), Some(a)) = (e.attr("id"), e.child("ClientData").and_then(|d| d.child("Anchor"))) else { continue };
        let a: Vec<u32> = a.text.split(',').filter_map(|x| x.trim().parse::<i64>().ok()).map(|x| x.clamp(0, 1 << 20) as u32).collect();
        if let Ok(a) = a.try_into() {
            v.insert(id.to_string(), (a, e.child("imagedata").and_then(|i| i.attr("relid")).map(String::from)));
        }
    }
    v
}

/// What there is in the `oleObjects` of a sheet.
#[derive(Default)]
pub struct Found {
    pub objects: Vec<Control>,
    /// Some could not be read, or there were too many.
    pub missed: bool,
    /// Some has a picture that could not be read.
    pub unseen: bool,
}
/// The objects of a sheet. `own` are its relationships, `drawing` its VML drawing, and `list` its
/// `oleObjects`, or what they come wrapped in. `pictures` has to be the same for all the sheets of
/// a book: many may show the same one.
pub fn read(q: &mut Package, drawing: Option<&str>, own: &Relationships, list: &Node, pictures: &mut SharedParts) -> Found {
    let mut found: Vec<&Node> = vec![];
    fn walk<'a>(n: &'a Node, v: &mut Vec<&'a Node>, depth: usize) {
        if &*n.name == "oleObject" {
            v.push(n);
        } else if depth < 10 {
            n.children.iter().for_each(|h| walk(h, v, depth + 1));
        }
    }
    walk(list, &mut found, 0);
    let mut old = None;
    let mut missed = HashSet::new();
    let mut out: Vec<Control> = vec![];
    let (mut left_out, mut unseen) = (false, false);
    let mut ids = HashSet::new();
    for e in found {
        let id = format!("_x0000_s{}", e.attr("shapeId").unwrap_or_default());
        // The same one comes again for the programs that do not know the first.
        if ids.contains(&id) {
            continue;
        }
        if id.len() > 30 || out.len() >= crate::embedded::MAX_OBJECTS {
            left_out = true;
            continue;
        }
        missed.insert(id.clone());
        let Some(rel) = e.rel("id").and_then(|i| own.get(i)) else { continue };
        let more = e.child("objectPr");
        let inside = |r: Option<&crate::Relationship>| r.filter(|r| !r.external).map(|r| r.target.clone());
        let mut anchor = more.and_then(|m| m.child("anchor")).and_then(corners);
        let mut picture = more.and_then(|m| inside(own.get(m.rel("id")?)));
        if let (true, Some(d)) = (anchor.is_none() || picture.is_none(), drawing) {
            let old = old.get_or_insert_with(|| (shapes(q, d), q.relationships(d)));
            if let Some((a, i)) = old.0.get(&id) {
                anchor = anchor.or(Some(*a));
                picture = picture.or_else(|| inside(old.1.get(i.as_ref()?)));
            }
        }
        let Some(anchor) = anchor else { continue };
        missed.remove(&id);
        ids.insert(id.clone());
        let shown = picture.as_ref().and_then(|p| pictures.get(q, p)).filter(|b| b.len() <= MAX_PICTURE);
        unseen |= picture.is_some() && shown.is_none();
        out.push(Control {
            kind: Kind::Object,
            anchor,
            text: e.attr("progId").unwrap_or_default().chars().take(200).collect(),
            link: if rel.external { rel.target.chars().take(1_000).collect() } else { String::new() },
            printed: more.and_then(|m| m.attr("print")).is_none_or(|p| p != "0" && p != "false"),
            part: inside(Some(rel)),
            picture: shown,
            id,
            ..Default::default()
        });
    }
    Found { missed: left_out || !missed.is_empty(), unseen, objects: out }
}

/// Puts what is over the cells in the order of the shapes of the VML drawing `part`, which is the
/// one they are painted in.
pub fn sort(q: &mut Package, part: &str, v: &mut [Control]) {
    let Some(n) = q.part(part).ok().and_then(|b| Node::read(&well_formed(b)).ok()) else { return };
    let mut order = HashMap::new();
    for (k, e) in n.all_items("shape").enumerate() {
        if let Some(id) = e.attr("id") {
            order.entry(id.to_string()).or_insert(k);
        }
    }
    v.light_sort_by_key(|c| order.get(&c.id).copied().unwrap_or(usize::MAX));
    // A group is said by its place in the list.
    crate::form_controls::group(v);
}

/// The shape that the pictures of the objects are of, and the one of an object, whose picture is
/// the relationship `picture` of the drawing, with its size in points; `z` in the order they are
/// painted.
pub const SHAPE_TYPE: &str = "<v:shapetype xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\" o:preferrelative=\"t\" path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\"><v:stroke joinstyle=\"miter\"/><v:formulas><v:f eqn=\"if lineDrawn pixelLineWidth 0\"/><v:f eqn=\"sum @0 1 0\"/><v:f eqn=\"sum 0 0 @1\"/><v:f eqn=\"prod @2 1 2\"/><v:f eqn=\"prod @3 21600 pixelWidth\"/><v:f eqn=\"prod @3 21600 pixelHeight\"/><v:f eqn=\"sum @0 0 1\"/><v:f eqn=\"prod @6 1 2\"/><v:f eqn=\"prod @7 21600 pixelWidth\"/><v:f eqn=\"sum @8 21600 0\"/><v:f eqn=\"prod @7 21600 pixelHeight\"/><v:f eqn=\"sum @10 21600 0\"/></v:formulas><v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" aspectratio=\"t\"/></v:shapetype>";
pub fn shape(c: &Control, id: &str, picture: &str, (w, h): (f64, f64), z: usize) -> String {
    let anchor = c.anchor.map(|x| x.to_string()).join(", ");
    let printed = if c.printed { "" } else { "<x:PrintObject>False</x:PrintObject>" };
    format!("<v:shape id=\"{id}\" type=\"#_x0000_t75\" style=\"position:absolute;width:{w:.2}pt;height:{h:.2}pt;z-index:{z}\" filled=\"f\" stroked=\"f\" o:insetmode=\"auto\"><v:imagedata o:relid=\"{picture}\" o:title=\"\"/><x:ClientData ObjectType=\"Pict\"><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor>{printed}<x:CF>Pict</x:CF><x:AutoPict/></x:ClientData></v:shape>")
}
/// The same of a line to sign on.
pub fn signature_shape(c: &Control, id: &str, picture: &str, size: (f64, f64), z: usize) -> String {
    let line = c.signature.as_ref().map(|l| l.vml()).unwrap_or_default();
    shape(c, id, picture, size, z).replacen("<x:ClientData ", &format!("{line}<x:ClientData "), 1)
}
/// The line of an object in the `oleObjects` of its sheet, by the number of its shape and its
/// relationships: that of its content and that of its picture. `pre` is the prefix of the sheet.
pub fn listed(c: &Control, pre: &str, number: u32, data: &str, picture: &str) -> String {
    let prog = crate::tree::escape(&c.text);
    let start = format!("<{pre}oleObject xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" progId=\"{prog}\" shapeId=\"{number}\" r:id=\"{data}\"");
    let end = |t: &str, k: usize| {
        let a = &c.anchor[k..k + 4];
        format!("<{pre}{t}><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></{pre}{t}>", a[0], a[1] as u64 * 9525, a[2], a[3] as u64 * 9525)
    };
    let print = if c.printed { "" } else { " print=\"0\"" };
    format!(
        "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" Requires=\"x14\">{start}><{pre}objectPr defaultSize=\"0\"{print} r:id=\"{picture}\"><{pre}anchor xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" moveWithCells=\"1\">{}{}</{pre}anchor></{pre}objectPr></{pre}oleObject></mc:Choice><mc:Fallback>{start}/></mc:Fallback></mc:AlternateContent>",
        end("from", 0),
        end("to", 4)
    )
}
