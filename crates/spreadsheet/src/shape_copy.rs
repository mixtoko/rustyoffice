//! Shapes of a sheet, copied whole: their XML as it is in the file, with the pictures and links it
//! uses. What is pasted may come from another program, so nothing in it is taken on trust.
use ooxml::light_sort::LightSort as _;
use crate::edit::{err, Editor, R};
use crate::objects::{bbox, point};
use crate::objects_many::{frame_of, put_anchor, set_frame, Hold};
use crate::{Anchor, Content, Object, Range, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::chart::{carry, modern, parts, Chart};
use ooxml::parts::{add_part, add_parts, edit, rels_path};
use ooxml::tree::{Child, Elem, Tree};
use ooxml::xml::Node;
use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::sync::Arc;

const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMU: f64 = 9525.;
const MOST_BYTES: usize = 64 << 20;
/// Pictures and links of a shape: each one rewrites the lists of the file.
const MOST_REFERENCES: usize = 500;
/// How many pictures of a drawing are looked at for one that is pasted again.
const MOST_PICTURES: usize = 2000;
/// Pictures that a shape may be filled with.
const PICTURES: [(&str, &str); 6] = [("png", "image/png"), ("jpeg", "image/jpeg"), ("jpg", "image/jpeg"), ("gif", "image/gif"), ("bmp", "image/bmp"), ("svg", "image/svg+xml")];

/// What a shape refers to by `id`: a picture, or an address outside the file.
#[derive(Clone, Debug, PartialEq)]
pub enum Reference {
    /// Its extension and its bytes.
    Picture(String, Vec<u8>),
    /// That of a picture too, if an `a:blip` has it as its `r:link`.
    Link(String),
    Chart(ChartCopy),
}
/// The chart of a frame of a group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartCopy {
    /// Its part, with its data in it, and a workbook with them.
    pub xml: Vec<u8>,
    pub book: Vec<u8>,
    /// Where it was and what it said, for the workbook that has its cells.
    own: Option<(String, Vec<u8>)>,
}
impl ChartCopy {
    pub fn new(xml: Vec<u8>, book: Vec<u8>) -> ChartCopy {
        ChartCopy { xml, book, own: None }
    }
}
/// Where the charts that are pasted have their data.
#[derive(Clone, Copy)]
pub enum Cells<'a> {
    /// They are of this workbook: in the same cells, if they are still there. If not, as the others.
    Here(&'a str),
    /// In new sheets, called so or something like it.
    Apart(&'a str),
}
/// A shape, a line, a picture or a group.
#[derive(Clone, Debug, PartialEq)]
pub struct LooseShape {
    /// With the prefixes `xdr`, `a` and `r`, that nothing in it declares.
    pub xml: String,
    pub references: Vec<(String, Reference)>,
    /// In pixels.
    pub size: (f64, f64),
}

impl LooseShape {
    /// Whether a sheet can take it.
    pub fn is_sound(&self) -> bool {
        self.xml.len() <= MOST_BYTES && self.references.len() <= MOST_REFERENCES && self.references.iter().all(|r| match &r.1 {
            Reference::Picture(ext, b) => b.len() <= MOST_BYTES && PICTURES.iter().any(|p| p.0 == ext),
            Reference::Chart(g) => g.xml.len() <= carry::MAX_XML,
            Reference::Link(_) => true,
        })
    }
}
/// What an anchor has, by itself.
fn taken(a: &Elem) -> Option<Elem> {
    a.elems().find(|e| is_shape(e)).cloned().or_else(|| a.elems().find_map(ooxml::math_run::taken_out))
}
fn is_shape(e: &Elem) -> bool {
    e.is("sp") || e.is("cxnSp") || e.is("grpSp") || e.is("pic")
}
/// The identifier of the chart of a frame.
fn chart_of(f: &Elem) -> Option<String> {
    Some(f).filter(|f| f.is("graphicFrame"))?.child("graphic")?.child("graphicData")?.child("chart")?.attr("id")
}
/// The frames with a chart as they are for any program: without what those of Office 2016 have for
/// the programs that do not know them, and named in the same way.
fn undress(x: &mut Elem) {
    x.walk_mut(&mut |e| {
        if let Some(s) = ooxml::math_run::taken_out(e) {
            *e = s;
        }
        if e.is("AlternateContent") {
            if let Some(f) = e.child("Choice").and_then(|c| c.child("graphicFrame")).filter(|f| chart_of(f).is_some()).cloned() {
                *e = f;
            }
        }
        let Some(id) = chart_of(e) else { return };
        let new = Tree::read(format!("<x>{}</x>", parts::reference(&id)).as_bytes());
        if let (Ok(t), Some(d)) = (new, e.child_mut("graphic").and_then(|g| g.child_mut("graphicData"))) {
            d.set_attr("uri", ooxml::chart::write::NAMESPACE);
            d.children = t.root.children;
        }
    });
}
/// Dresses the frames again, with the relationships that their charts have now.
fn dress(t: &mut Tree, x: &mut Elem, charts: &HashMap<String, Arc<Chart>>) {
    for f in x.elems_mut() {
        dress(t, f, charts);
        let Some((id, g)) = chart_of(f).and_then(|id| charts.get(&id).map(|g| (id, g))) else { continue };
        f.set_attr("macro", "");
        let data = t.from_text(&parts::data_of(g, &id));
        if let Some(d) = f.child_mut("graphic").and_then(|g| g.child_mut("graphicData")) {
            *d = data;
        }
        if let Some(m) = &g.modern {
            let place = f.child("xfrm").map(|p| ["off", "ext"].map(|n| p.child(n).cloned()));
            let mut new = t.from_text(&modern::alternate(m, "xdr", "", (0, 0)));
            if let Some(p) = new.child_mut("Fallback").and_then(|s| s.child_mut("sp")?.child_mut("spPr")?.child_mut("xfrm")) {
                p.children = place.into_iter().flatten().flatten().map(Child::E).collect();
            }
            if let Some(c) = new.child_mut("Choice") {
                c.children.push(Child::E(f.clone()));
                *f = new;
            }
        }
    }
}
/// What a chart is, apart from the cells it reads and what they have.
fn without_cells(part: &[u8]) -> Option<Vec<u8>> {
    let mut t = Tree::read(part).ok()?;
    t.root.walk_mut(&mut |e| e.children.retain(|c| !matches!(c, Child::E(e) if matches!(e.local(), "f" | "strCache" | "numCache" | "multiLvlStrCache" | "lvl"))));
    Some(t.write())
}
/// The prefixes of a drawing that are not the usual ones, changed for them. False if it has
/// something of another namespace that is not declared in it.
fn usual_prefixes(x: &mut Elem, root: &Elem) -> bool {
    let map: Vec<(String, &str)> = [("spreadsheetDrawing", "xdr"), ("main", "a")].into_iter().map(|(n, p)| (format!("{DML}/{n}"), p)).chain([(REL.to_string(), "r")]).filter_map(|(uri, p)| Some((root.namespace(&uri)?, p))).collect();
    // The usual case; with others the shape goes as a picture.
    map.iter().all(|(own, p)| own == p) && {
        x.declare_from(root, &["xdr", "a", "r"]);
        x.undeclared().iter().all(|p| ["xdr", "a", "r"].contains(p))
    }
}
/// The numbers of the shapes in it.
pub(crate) fn ids(x: &Elem) -> HashSet<String> {
    let mut v = HashSet::new();
    x.walk(&mut |e| v.extend(e.is("cNvPr").then(|| e.attr("id")).flatten()));
    v
}
/// The attributes with which something refers to another part.
fn references(x: &Elem) -> Vec<String> {
    let mut v = vec![];
    x.walk(&mut |e| v.extend(e.list().into_iter().filter(|(k, v)| k.starts_with("r:") && !v.is_empty()).map(|(_, v)| ooxml::xml::unescape(v.as_bytes()).into_owned())));
    v
}

impl Editor {
    /// The shape that is object `k`, to copy it. `None` if it is something else or it has parts
    /// that cannot go with it.
    pub fn loose_shape(&mut self, l: &Workbook, i: usize, k: usize) -> Option<LooseShape> {
        let h = l.sheets.get(i)?;
        let o = h.objects.get(k)?;
        let [_, _, w, high] = bbox(h, &o.anchor);
        self.package.refresh();
        let part = self.drawing(i)?;
        let tree = Tree::read(&self.package.part(&part).ok()?).ok()?;
        self.loose_from(l, i, &tree, &part, o.n, (w, high), &HashSet::new())
    }
    /// The same from a drawing that has been read already, by its place in it. `with`: the numbers of the shapes that
    /// are copied together, which a line goes on being glued to.
    pub(crate) fn loose_from(&mut self, l: &Workbook, i: usize, tree: &Tree, part: &str, n: usize, (w, high): (f64, f64), with: &HashSet<String>) -> Option<LooseShape> {
        let mut x = taken(tree.root.elems().nth(n)?)?;
        undress(&mut x);
        // The cells of a live picture are said with their sheet, for it may go to another one.
        crate::cameras::rewrite(&mut x, &|s| crate::cameras::from_anywhere(l, i, s));
        if !usual_prefixes(&mut x, &tree.root) {
            return None;
        }
        // Neither the macro nor the cell whose text it shows are of the place it goes to, nor is a
        // shape that does not go with the connector that ends in it.
        let own = ids(&x);
        x.walk_mut(&mut |e| {
            e.remove_attr("macro");
            e.remove_attr("textlink");
            if e.is("cNvCxnSpPr") {
                e.children.retain(|c| !matches!(c, Child::E(e) if (e.is("stCxn") || e.is("endCxn")) && e.attr("id").is_none_or(|id| !own.contains(&id) && !with.contains(&id))));
            }
            // What the sheet takes for granted, another place does not.
            if (e.is("rPr") || e.is("endParaRPr")) && e.attr("sz").is_none() {
                e.set_attr("sz", "1100");
            }
        });
        // Its size is that of the cells it is on, whatever the shape says.
        if let Some(f) = x.child_mut(if x.is("grpSp") { "grpSpPr" } else { "spPr" }).and_then(|p| p.child_mut("xfrm")) {
            if let Some(e) = f.child_mut("ext") {
                e.set_attr("cx", &((w * EMU) as i64).to_string());
                e.set_attr("cy", &((high * EMU) as i64).to_string());
            }
        }
        let rels = self.package.relationships(part);
        let mut all = HashMap::new();
        // Many frames may show the same chart, or others that say the same.
        let mut charts: HashMap<Vec<u8>, (Vec<u8>, Vec<u8>)> = HashMap::new();
        for id in references(&x) {
            if all.contains_key(&id) {
                continue;
            }
            let r = rels.get(&id)?;
            let what = if (r.external || r.target.starts_with('#')) && r.kind == "hyperlink" || r.external && r.kind == "image" {
                Reference::Link(r.target.clone())
            } else if !r.external && r.kind == "image" {
                let ext = r.target.rsplit_once('.')?.1.to_ascii_lowercase();
                PICTURES.iter().find(|p| p.0 == ext)?;
                Reference::Picture(ext, self.package.part(&r.target).ok()?)
            } else if !r.external && matches!(r.kind.as_str(), "chart" | "chartEx") {
                let b = l.chart_cells(&self.package.part(&r.target).ok()?).0.into_owned();
                let (xml, book) = match charts.get(&b) {
                    Some(c) => c.clone(),
                    None => {
                        let theme = &l.styles.theme;
                        let g = l.drawn_chart(&ooxml::chart::read(&Node::read_chart(&b).ok()?, theme), i);
                        let c = carry::detached(Some(&b), &g, theme).ok()?;
                        charts.insert(b.clone(), c.clone());
                        c
                    }
                };
                Reference::Chart(ChartCopy { xml, book, own: Some((r.target.clone(), b)) })
            } else {
                return None;
            };
            all.insert(id, what);
        }
        let mut references: Vec<_> = all.into_iter().collect();
        references.light_sort_by(|a, b| a.0.cmp(&b.0));
        let mut xml = String::new();
        x.write(&mut xml);
        Some(LooseShape { xml, references, size: (w, high) })
    }
    /// The part with the colours and the letters of the workbook.
    pub fn theme_part(&mut self) -> Option<Vec<u8>> {
        let part = self.package.relationships("xl/workbook.xml").into_values().find(|r| r.kind == "theme" && !r.external)?.target;
        self.package.part(&part).ok()
    }
    /// A chart that was copied from the part `name` as it is there now, as rows may have gone in
    /// above its data. `None` if it is not there, or another one is.
    pub fn chart_now(&mut self, l: &Workbook, name: &str, copied: &[u8]) -> Option<Vec<u8>> {
        self.package.refresh();
        let now = l.chart_cells(&self.package.part(name).ok()?).0.into_owned();
        (now == copied || without_cells(&now)? == without_cells(copied)?).then_some(now)
    }
    /// Puts a copied shape on the cell `at`; `data` is the name for the sheets with the data of its
    /// charts. Returns its number.
    pub fn paste_shape(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), s: &LooseShape, data: &str) -> R<usize> {
        let sheet = l.sheets.get(i).ok_or("No existe esa hoja")?;
        let side = |v: f64| if v.is_finite() { v.clamp(1., 20_000.) } else { 100. };
        let to = [sheet.width.pos(at.1.min(MAX_COLS - 1)), sheet.height.pos(at.0.min(MAX_ROWS - 1)), side(s.size.0), side(s.size.1)];
        self.paste_shapes(l, i, &[(s, to, Hold::Cells)], Cells::Apart(data))?.first().copied().ok_or_else(|| "no se entienden las formas copiadas".into())
    }
    /// Puts several, each in its box of the sheet, in pixels. Returns their numbers.
    pub fn paste_shapes(&mut self, l: &mut Workbook, i: usize, v: &[(&LooseShape, [f64; 4], Hold)], cells: Cells) -> R<Vec<usize>> {
        if self.is_csv() {
            return Err("Un CSV no guarda formas: guárdalo como Excel u ODS".into());
        }
        let sheet = l.sheets.get(i).cloned().ok_or("No existe esa hoja")?;
        if sheet.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        if sheet.objects.len() + v.len() > 5000 {
            return Err("Ya hay demasiados objetos en la hoja".into());
        }
        let bad = || "no se entienden las formas copiadas".to_string();
        let mut read = vec![];
        for (s, to, hold) in v {
            if s.xml.len() > MOST_BYTES || s.references.len() > MOST_REFERENCES || s.references.iter().any(|r| match &r.1 {
                Reference::Picture(_, b) => b.len() > MOST_BYTES,
                Reference::Chart(g) => g.xml.len() > carry::MAX_XML,
                Reference::Link(_) => false,
            }) {
                return Err(bad());
            }
            let open = format!("<x xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\">");
            let t = Tree::read(format!("{open}{}</x>", s.xml).as_bytes()).ok().filter(Tree::can_go_inside).ok_or_else(bad)?;
            let mut all = t.root.elems();
            let x = all.next().filter(|e| is_shape(e) && (!e.is("pic") || e.child("blipFill").is_some())).cloned().ok_or_else(bad)?;
            let mut x = x;
            crate::cameras::rewrite(&mut x, &|s| if matches!(cells, Cells::Here(_)) { crate::cameras::from_there(l, i, s) } else { None });
            let there: HashSet<&str> = s.references.iter().map(|r| r.0.as_str()).collect();
            if all.next().is_some() || references(&x).iter().any(|id| !there.contains(id.as_str())) {
                return Err(bad());
            }
            // A frame is of a chart, and nothing else is.
            let is_chart = |id: &String| s.references.iter().any(|r| r.0 == *id && matches!(r.1, Reference::Chart(_)));
            let mut frames = vec![];
            x.walk(&mut |e| frames.extend(chart_of(e)));
            if frames.len() != references(&x).iter().filter(|id| is_chart(id)).count() || !frames.iter().all(is_chart) {
                return Err(bad());
            }
            read.push((x, &s.references, *to, *hold));
        }
        let Some(first) = v.first() else { return Ok(vec![]) };
        let at = point(&sheet, first.1[0], first.1[1]);
        self.whole(l, (i, Range::single(at.row, at.col)), |e, l| {
            // Those of the charts, before anything is written in the drawing.
            let mut charts: Vec<(Vec<u8>, Arc<Chart>)> = vec![];
            // Those that were the same one, in many frames, have the same cells.
            let mut known: HashMap<&(String, Vec<u8>), usize> = HashMap::new();
            for (_, r) in read.iter().flat_map(|x| x.1) {
                let Reference::Chart(g) = r else { continue };
                if let Some(own) = &g.own {
                    match known.entry(own) {
                        Entry::Occupied(n) => {
                            charts.push(charts[*n.get()].clone());
                            continue;
                        }
                        Entry::Vacant(n) => _ = n.insert(charts.len()),
                    }
                }
                let own = match (cells, &g.own) {
                    (Cells::Here(_), Some((name, part))) => {
                        let now = e.chart_now(l, name, part);
                        l.chart_that_reads_here(now.as_ref().unwrap_or(part))
                    }
                    _ => None,
                };
                let (Cells::Here(name) | Cells::Apart(name)) = cells;
                let xml = match own {
                    Some(xml) => xml,
                    None => e.unrecorded(|e| e.chart_with_a_sheet(l, &g.xml, name))?.0,
                };
                let g = ooxml::chart::read(&Node::read_chart(&xml).map_err(err)?, &l.styles.theme);
                charts.push((xml, Arc::new(g)));
            }
            e.package.refresh();
            let drawing = e.drawing_part(i)?;
            let mut names = Default::default();
            let (parts, charts): (Vec<_>, Vec<_>) = charts.into_iter().map(|(xml, g)| (crate::objects::chart_part(&e.package, xml, g.modern.is_some(), &mut names), g)).unzip();
            let rels = if parts.is_empty() { vec![] } else { add_parts(&mut e.package, &drawing, parts).map_err(err)? };
            let mut charts = rels.into_iter().zip(charts);
            // The same picture is kept once.
            let mut had: Vec<(String, String, Option<u64>)> = vec![];
            if read.iter().any(|x| x.1.iter().any(|r| matches!(r.1, Reference::Picture(..)))) {
                let rels = e.package.relationships(&drawing);
                had.extend(rels.into_iter().filter(|r| r.1.kind == "image" && !r.1.external).take(MOST_PICTURES).map(|r| (r.0.to_string(), r.1.target.clone(), None)));
                had.iter_mut().for_each(|h| h.2 = e.package.fingerprint(&h.1));
            }
            for (x, refs, ..) in &mut read {
                let mut ids: HashMap<&str, String> = HashMap::new();
                let mut frames = HashMap::new();
                for (id, r) in refs.iter() {
                    let new = match r {
                        Reference::Picture(ext, b) => {
                            let p = PICTURES.iter().find(|p| p.0 == ext).ok_or_else(bad)?;
                            let q = &mut e.package;
                            let print = Some(ooxml::fingerprint(b));
                            match had.iter().find(|h| h.2 == print && h.1.to_ascii_lowercase().ends_with(p.0) && q.part(&h.1).is_ok_and(|o| o == *b)) {
                                Some(h) => h.0.clone(),
                                None => {
                                    let part = (1..).map(|k| format!("xl/media/image{k}.{}", p.0)).find(|p| !q.exists(p)).unwrap_or_default();
                                    let id = add_part(q, &drawing, &part, b.clone(), "image", p.1).map_err(err)?;
                                    had.push((id.clone(), part, print));
                                    id
                                }
                            }
                        }
                        Reference::Link(to) => {
                            let mut outside = false;
                            x.walk(&mut |x| outside |= x.is("blip") && x.attr("r:link").as_deref() == Some(id));
                            e.address_of_drawing(&drawing, to, if outside { "image" } else { "hyperlink" })?
                        }
                        Reference::Chart(_) => {
                            let (id, g) = charts.next().ok_or_else(bad)?;
                            frames.insert(id.clone(), g);
                            id
                        }
                    };
                    ids.insert(id, new);
                }
                x.walk_mut(&mut |e| {
                    let old: Vec<(String, String)> = e.list().into_iter().filter(|(k, v)| k.starts_with("r:") && !v.is_empty()).map(|(k, v)| (k.to_string(), ooxml::xml::unescape(v.as_bytes()).into_owned())).collect();
                    for (k, v) in old {
                        if let Some(new) = ids.get(v.as_str()) {
                            e.set_attr(&k, new);
                        }
                    }
                });
                if !frames.is_empty() {
                    let mut t = Tree::read(b"<x/>").map_err(err)?;
                    undress(x);
                    dress(&mut t, x, &frames);
                }
            }
            let k = l.sheets[i].objects.len();
            let h = Arc::make_mut(&mut l.sheets[i]);
            edit(&mut e.package, &drawing, |a| {
                let mut id = 1u32;
                a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let mut n = a.root.elems().count();
                let mut new: HashMap<String, String> = HashMap::new();
                for (x, ..) in &mut read {
                    x.walk_mut(&mut |e| if e.is("cNvPr") {
                        if let Some(old) = e.attr("id") {
                            new.entry(old).or_insert_with(|| id.to_string());
                        }
                        e.set_attr("id", &id.to_string());
                        id = id.saturating_add(1);
                    });
                }
                for (x, _, to, hold) in &mut read {
                    // The connectors go on ending in the shapes that came with them.
                    x.walk_mut(&mut |e| if e.is("cNvCxnSpPr") {
                        e.children.retain_mut(|c| match c {
                            Child::E(e) if e.is("stCxn") || e.is("endCxn") => match e.attr("id").and_then(|id| new.get(&id)) {
                                Some(id) => {
                                    e.set_attr("id", id);
                                    true
                                }
                                None => false,
                            },
                            _ => true,
                        });
                    });
                    let new = Anchor::like(*hold, h, *to);
                    let mut around = a.from_text(&format!("<xdr:twoCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\"><xdr:clientData/></xdr:twoCellAnchor>"));
                    put_anchor(a, &mut around, &new, h, Some(x));
                    let mut x = a.copy(x);
                    if let Some(f) = frame_of(a, &mut x) {
                        set_frame(f, *to);
                    }
                    around.children.insert(2, Child::E(x));
                    a.root.children.push(Child::E(around));
                    h.objects.push(Object { anchor: new, content: Content::Other(String::new()), n, art: false, hidden: false });
                    n += 1;
                }
                Ok(())
            })
            .map_err(err)?;
            // Read as the file will be.
            e.read_again(l, i, k, read.len())?;
            Ok((k..k + read.len()).collect())
        })
    }
    /// The relationship of the drawing with an address. Returns its id.
    pub(crate) fn link_of_drawing(&mut self, drawing: &str, to: &str) -> R<String> {
        self.address_of_drawing(drawing, to, "hyperlink")
    }
    fn address_of_drawing(&mut self, drawing: &str, to: &str, kind: &str) -> R<String> {
        let id = ooxml::parts::add_relationship(&mut self.package, drawing, "", kind).map_err(err)?;
        edit(&mut self.package, &rels_path(drawing), |a| {
            if let Some(r) = a.root.elems_mut().find(|r| r.attr("Id").as_deref() == Some(&id)) {
                r.set_attr("Target", to);
                if !to.starts_with('#') {
                    r.set_attr("TargetMode", "External");
                }
            }
            Ok(())
        })
        .map_err(err)?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;
    use crate::shapes::Shape;

    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let b = e.bytes(l).unwrap();
        testdir::package::check("a pasted shape", &b);
        Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
    }
    fn text(l: &Workbook, i: usize, k: usize) -> String {
        match &l.sheets[i].objects[k].content {
            Content::Shape(s) => s.text.clone(),
            Content::Group(v) => format!("{}", v.len()),
            _ => panic!(),
        }
    }

    #[test]
    fn copied_to_another_sheet_and_workbook() {
        let (mut l, mut e) = workbook(&["1;2"]);
        let mut s = Shape::new("ellipse");
        s.text = "Uno & dos".into();
        e.insert_shape(&mut l, 0, [10., 10., 100., 50.], &s).unwrap();
        // It was made bigger since.
        e.move_object(&mut l, 0, 0, [10., 10., 200., 80.]).unwrap();
        let x = e.loose_shape(&l, 0, 0).unwrap();
        assert!((x.size.0 - 200.).abs() < 0.2 && (x.size.1 - 80.).abs() < 0.2, "{:?}", x.size);
        assert_eq!(e.paste_shape(&mut l, 0, (9, 2), &x, "D").unwrap(), 1);
        let r = reread(&mut e, &l);
        assert_eq!((text(&r, 0, 0), text(&r, 0, 1)), ("Uno & dos".into(), "Uno & dos".into()));
        let b = bbox(&r.sheets[0], &r.sheets[0].objects[1].anchor);
        assert!((b[0] - r.sheets[0].width.pos(2)).abs() < 0.2 && (b[1] - r.sheets[0].height.pos(9)).abs() < 0.2 && (b[2] - 200.).abs() < 0.3, "{b:?}");
        e.undo(&mut l, false);
        assert_eq!(l.sheets[0].objects.len(), 1);
        e.undo(&mut l, true);
        assert_eq!(reread(&mut e, &l).sheets[0].objects.len(), 2);
        let (mut m, mut f) = workbook(&[""]);
        f.paste_shape(&mut m, 0, (0, 0), &x, "D").unwrap();
        assert_eq!(text(&reread(&mut f, &m), 0, 0), "Uno & dos");
    }
    #[test]
    fn a_group_with_a_picture_and_a_link() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
        let xml = "<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"7\" name=\"G\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"952500\" cy=\"952500\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"952500\" cy=\"952500\"/></a:xfrm></xdr:grpSpPr><xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"8\" name=\"F\"><a:hlinkClick r:id=\"rId9\"/></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"476250\" cy=\"476250\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:blipFill><a:blip r:embed=\"rId4\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></xdr:spPr></xdr:sp></xdr:grpSp>";
        let x = LooseShape { xml: xml.into(), references: vec![("rId4".into(), Reference::Picture("png".into(), png.clone())), ("rId9".into(), Reference::Link("https://example.org/?a=1&b=2".into()))], size: (100., 100.) };
        let (mut l, mut e) = workbook(&[""]);
        e.paste_shape(&mut l, 0, (1, 1), &x, "D").unwrap();
        assert_eq!(text(&reread(&mut e, &l), 0, 0), "1");
        // And copied again it takes the same with it.
        let y = e.loose_shape(&l, 0, 0).unwrap();
        let mut what: Vec<_> = y.references.into_iter().map(|r| r.1).collect();
        what.light_sort_by_key(|w| matches!(w, Reference::Link(_)));
        assert_eq!(what, [Reference::Picture("png".into(), png), Reference::Link("https://example.org/?a=1&b=2".into())]);
    }
    /// A picture that is outside is copied by its address, which is not that of a link.
    #[test]
    fn a_picture_that_is_outside() {
        let to = "https://example.invalid/a.png?x=1&y=2";
        let xml = "<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"8\" name=\"F\"><a:hlinkClick r:id=\"rId9\"/></xdr:cNvPr><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:link=\"rId4\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"476250\" cy=\"476250\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>";
        let references = vec![("rId4".into(), Reference::Link(to.into())), ("rId9".into(), Reference::Link("https://example.org/".into()))];
        let x = LooseShape { xml: xml.into(), references: references.clone(), size: (50., 50.) };
        let (mut l, mut e) = workbook(&[""]);
        for times in 1..3 {
            e.paste_shape(&mut l, 0, (1, 1), &x, "D").unwrap();
            l = reread(&mut e, &l);
            let seen = l.sheets[0].objects.iter().filter(|o| matches!(&o.content, crate::Content::Image(p) if p.outside.as_deref().is_some_and(|s| s.ends_with(to)))).count();
            assert_eq!((seen, l.sheets[0].objects.len()), (times, times));
            let mut again: Vec<_> = e.loose_shape(&l, 0, times - 1).unwrap().references.into_iter().map(|r| r.1).collect();
            again.light_sort_by_key(|w| matches!(w, Reference::Link(t) if t == "https://example.org/"));
            assert_eq!(again, references.iter().map(|r| r.1.clone()).collect::<Vec<_>>());
        }
    }
    #[test]
    fn what_is_not_a_shape_is_not_pasted() {
        let (mut l, mut e) = workbook(&[""]);
        let good = "<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"1\" name=\"\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp>";
        for xml in ["", "<xdr:pic/>", "<xdr:sp>", "</x><x>", "<xdr:sp/><xdr:sp/>", "<b:sp/>", "<xdr:sp r:id=\"rId1\"/>", &"<xdr:sp>".repeat(5000), &good.replace("<xdr:spPr/>", "<z:q/>")] {
            assert!(e.paste_shape(&mut l, 0, (0, 0), &LooseShape { xml: xml.into(), references: vec![], size: (9., 9.) }, "D").is_err(), "{:.60}", xml);
        }
        let evil = |ext: &str| LooseShape { xml: good.into(), references: vec![("a".into(), Reference::Picture(ext.into(), vec![1]))], size: (f64::NAN, f64::INFINITY) };
        assert!(e.paste_shape(&mut l, 0, (0, 0), &evil("exe"), "D").is_err() && e.paste_shape(&mut l, 0, (0, 0), &evil("../../x.png"), "D").is_err());
        let many = LooseShape { references: vec![evil("png").references.remove(0); MOST_REFERENCES + 1], ..evil("png") };
        assert!(e.paste_shape(&mut l, 0, (0, 0), &many, "D").is_err());
        assert!(l.sheets[0].objects.is_empty());
        e.paste_shape(&mut l, 0, (u32::MAX, u32::MAX), &evil("png"), "D").unwrap();
        reread(&mut e, &l);
    }
    /// The shapes get other numbers in the sheet, and the connectors follow them.
    #[test]
    fn a_connector_goes_on_ending_in_its_shapes() {
        let (mut l, mut e) = workbook(&[""]);
        let one = |id: u32, y: u32| format!("<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"{y}\"/><a:ext cx=\"900000\" cy=\"300000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp>");
        let line = "<xdr:cxnSp><xdr:nvCxnSpPr><xdr:cNvPr id=\"5\" name=\"\"/><xdr:cNvCxnSpPr><a:stCxn id=\"3\" idx=\"2\"/><a:endCxn id=\"77\" idx=\"0\"/></xdr:cNvCxnSpPr></xdr:nvCxnSpPr><xdr:spPr><a:xfrm><a:off x=\"450000\" y=\"300000\"/><a:ext cx=\"0\" cy=\"600000\"/></a:xfrm><a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:cxnSp>";
        let xml = format!("<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"2\" name=\"\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"1200000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"900000\" cy=\"1200000\"/></a:xfrm></xdr:grpSpPr>{line}{}{}</xdr:grpSp>", one(3, 0), one(4, 900000));
        let s = LooseShape { xml, references: vec![], size: (94., 126.) };
        e.paste_shape(&mut l, 0, (0, 0), &s, "D").unwrap();
        e.paste_shape(&mut l, 0, (9, 9), &s, "D").unwrap();
        // The second one, and what is copied of it.
        let x = e.loose_shape(&l, 0, 1).unwrap().xml;
        let id = x.split("stCxn id=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(id != "3" && x.contains(&format!("cNvPr id=\"{id}\"")) && !x.contains("endCxn"), "{x}");
        reread(&mut e, &l);
    }
    /// A line on its side in a group made twice as wide: it goes on starting and ending where it did.
    #[test]
    fn what_is_on_its_side_grows_with_its_group() {
        let (mut l, mut e) = workbook(&[""]);
        // Of 100 x 400 turned a quarter: it is seen from 0 to 400 and from 150 to 250.
        let line = "<xdr:cxnSp><xdr:nvCxnSpPr><xdr:cNvPr id=\"5\" name=\"\"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr><a:xfrm rot=\"5400000\"><a:off x=\"1500000\" y=\"0\"/><a:ext cx=\"1000000\" cy=\"4000000\"/></a:xfrm><a:prstGeom prst=\"bentConnector3\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:cxnSp>";
        let xml = format!("<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"2\" name=\"\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"4000000\" cy=\"4000000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"4000000\" cy=\"4000000\"/></a:xfrm></xdr:grpSpPr>{line}</xdr:grpSp>");
        e.paste_shape(&mut l, 0, (0, 0), &LooseShape { xml, references: vec![], size: (800., 400.) }, "D").unwrap();
        let Content::Group(v) = &l.sheets[0].objects[0].content else { panic!() };
        let (p, _) = v[0];
        // Before turning it; seen, from 0 to 800 and from 150 to 250.
        assert_eq!([p[0] * 800., p[1] * 400., p[2] * 800., p[3] * 400.].map(|v| v.round()), [350., -200., 100., 800.]);
    }
}
