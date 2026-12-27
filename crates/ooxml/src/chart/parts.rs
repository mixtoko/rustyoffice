//! Charts of documents and presentations inside their package: each one is a part, with its
//! workbook and its styles in others.
use super::write::CONTENT_TYPE;
use super::{data, edit, link, modern, read, write, Chart};
use crate::parts::rels_path;
use crate::theme::{Theme, GREYS};
use crate::tree::{escape, Tree};
use crate::xml::Node;
use crate::{Error, Package, Relationship};
use std::collections::{HashMap, HashSet};

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Largest embedded workbook that is opened to change it.
const MAX_BOOK: usize = 32 << 20;

/// A chart that has been put in a package, with the content types of its parts.
pub struct Placed {
    pub part: String,
    /// The kind of the relationship that leads to it.
    pub kind: &'static str,
    pub types: Vec<(String, String)>,
}

/// The workbook of a chart, if it is inside the file.
pub fn book_of(q: &mut Package, part: &str) -> Option<Vec<u8>> {
    let r = book_rel(q, part)?.1;
    q.part(&r.target).ok().filter(|b| !r.external && b.len() <= MAX_BOOK)
}
/// The workbook outside the file that a chart is linked to, as its relationship says it.
pub fn link_of(q: &mut Package, part: &str) -> Option<String> {
    if !q.relationships(part).values().any(|r| r.external && r.kind == link::KIND) {
        return None;
    }
    Some(book_rel(q, part)?.1).filter(|r| r.external && r.kind == link::KIND).map(|r| r.target)
}
fn book_rel(q: &mut Package, part: &str) -> Option<(String, Relationship)> {
    let n = q.xml(part).ok()?;
    let id = n.child("externalData").or_else(|| n.child("chartData")?.child("externalData"))?.rel("id")?.to_string();
    let r = q.relationships(part).remove(&id)?;
    Some((id, r))
}

/// A chart that is linked to a workbook. Each change goes to a new part: with the same one, it is as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Linked {
    pub part: String,
    pub target: String,
}
/// Bytes of all the charts that are read together to be changed.
pub const MOST_READ: usize = 256 << 20;
/// What the part says, if it fits in what is `left` for all of them.
pub fn chart_within(q: &mut Package, part: &str, theme: &Theme, left: &mut usize) -> Option<Chart> {
    let b = q.small_part(part, *left, left)?;
    Some(read(&Node::read(&b).ok()?, theme))
}

/// Names for many new parts, without trying again those that were taken.
#[derive(Clone, Default)]
pub struct Names(HashMap<String, usize>);
impl Names {
    pub fn free(&mut self, dir: &str, base: &str, ext: &str, taken: impl Fn(&str) -> bool) -> String {
        let n = self.0.entry(format!("{dir}/{base}.{ext}")).or_default();
        loop {
            *n += 1;
            let p = format!("{dir}/{base}{n}.{ext}");
            if !taken(&p) {
                return p;
            }
        }
    }
}

/// Where the data of a chart is.
pub enum Data {
    /// Where it was.
    Same,
    Book(Vec<u8>),
    /// In that workbook, outside the file.
    Link(String),
}
impl From<Option<Vec<u8>>> for Data {
    fn from(b: Option<Vec<u8>>) -> Data {
        b.map_or(Data::Same, Data::Book)
    }
}

/// Writes the chart in new parts of `folder` (`word` or `ppt`). `old` is the part it changes: what
/// it had and is not known goes along. `free` gives an unused name for folder, base and extension.
pub fn put(q: &mut Package, folder: &str, old: Option<&str>, g: &Chart, book: impl Into<Data>, theme: &Theme, free: &mut dyn FnMut(&Package, &str, &str, &str) -> String) -> Result<Placed, Error> {
    // One of Office 2016 is another kind of part: from one to the other, only its data goes along.
    let same = match old {
        Some(o) => modern::is_modern(&q.xml(o)?) == g.modern.is_some(),
        None => false,
    };
    let xml = match old.filter(|_| same) {
        Some(o) => edit::update(&q.part(o)?, g, theme)?,
        None => {
            made(q, g, theme).into_bytes()
        }
    };
    put_xml(q, folder, old, xml, book, free)
}
/// The same with the part already made.
pub fn put_xml(q: &mut Package, folder: &str, old: Option<&str>, mut xml: Vec<u8>, book: impl Into<Data>, free: &mut dyn FnMut(&Package, &str, &str, &str) -> String) -> Result<Placed, Error> {
    let book = book.into();
    let is_modern = |b: &[u8]| memchr::memmem::find(b, modern::NAMESPACE.as_bytes()).is_some();
    let new = is_modern(&xml);
    let (base, kind, content) = if new { ("chartEx", modern::RELATIONSHIP, modern::CONTENT_TYPE) } else { ("chart", "chart", CONTENT_TYPE) };
    let part = free(q, &format!("{folder}/charts"), base, "xml");
    let mut types = vec![(part.clone(), content.to_string())];
    let had = old.map(|o| book_rel(q, o));
    // Its other relationships (styles, colours, drawings on top) are the same.
    let mut rels: Vec<(String, Relationship, String)> = vec![];
    if let Some(o) = old {
        if let Ok(x) = q.xml(&rels_path(o)) {
            let r = q.relationships(o);
            rels.extend(x.all_items("Relationship").filter_map(|e| {
                let id = e.attr("Id")?;
                Some((id.to_string(), r.get(id)?.clone(), e.attr("Type")?.to_string()))
            }));
        }
    }
    if let Some(o) = old {
        // Their styles are not the same, nor what may be over them.
        if q.part(o).is_ok_and(|b| is_modern(&b) != new) {
            rels.retain(|r| had.iter().flatten().any(|h| h.0 == r.0));
        }
    }
    let linked = had.iter().flatten().next().filter(|h| rels.iter().any(|r| r.0 == h.0)).map(|h| h.0.clone());
    if let (Some(id), Data::Same, true) = (linked, &book, old.is_some()) {
        // The workbook that it had, also in a part that is written again.
        if !Tree::read(&xml)?.root.elems().any(|e| e.is("externalData") || e.child("externalData").is_some()) {
            xml = edit::link(&xml, &id)?;
        }
    }
    let new = match book {
        Data::Same => None,
        Data::Book(b) => {
            let target = free(q, &format!("{folder}/embeddings"), "Microsoft_Excel_Sheet", "xlsx");
            q.set(&target, b);
            types.push((target.clone(), data::BOOK_TYPE.into()));
            Some(Relationship { kind: "package".into(), target, external: false })
        }
        Data::Link(target) => Some(Relationship { kind: link::KIND.into(), target, external: true }),
    };
    if let Some(r) = new {
        let had = had.flatten().map(|h| h.0);
        rels.retain(|r| Some(&r.0) != had.as_ref());
        let id = had.unwrap_or_else(|| (1..).map(|i| format!("rId{i}")).find(|i| rels.iter().all(|r| r.0 != *i)).unwrap_or_default());
        xml = edit::link(&xml, &id)?;
        let kind = format!("{REL}/{}", r.kind);
        rels.push((id, r, kind));
    }
    if !rels.is_empty() {
        let v: String = rels
            .iter()
            .map(|(id, r, kind)| {
                let (slash, mode) = if r.external { ("", " TargetMode=\"External\"") } else { ("/", "") };
                format!("<Relationship Id=\"{}\" Type=\"{}\" Target=\"{slash}{}\"{mode}/>", escape(id), escape(kind), escape(r.target.trim_start_matches(if r.external { '\0' } else { '/' })))
            })
            .collect();
        q.set(&rels_path(&part), format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{v}</Relationships>").into_bytes());
    }
    q.set(&part, xml);
    Ok(Placed { part, kind, types })
}

/// The part of a chart that is new in a package, with the colours of its theme by their name.
pub fn made(q: &Package, g: &Chart, theme: &Theme) -> String {
    let new = if g.modern.is_some() { modern::write(g) } else { write::write(g, None) };
    // Without a theme there is nothing to take them from: other programs draw them black.
    if q.names().any(|n| n.contains("/theme/")) { in_theme(new, theme) } else { new }
}
/// What a chart that comes from somewhere else is here. One made in a workbook without a theme says
/// the usual colours one by one: with them by their name it takes those of where it goes.
pub fn arriving<'a>(q: &Package, xml: &'a [u8]) -> std::borrow::Cow<'a, [u8]> {
    let Some(s) = std::str::from_utf8(xml).ok().filter(|s| s.len() <= super::carry::MAX_XML && !s.contains("schemeClr") && q.names().any(|n| n.contains("/theme/"))) else { return xml.into() };
    in_theme(s.to_string(), &Theme::default()).into_bytes().into()
}
/// The accents, the letters and the grid by their name, so that a new chart follows a change of
/// colours, and is read on whatever background it is pasted over.
fn in_theme(xml: String, theme: &Theme) -> String {
    const GRID: &str = "majorGridlines>";
    let plain = |c: u32| format!("<a:srgbClr val=\"{c:06X}\"/>");
    let grey = |k: usize| {
        let (_, name, by, more) = GREYS[k];
        format!("<a:schemeClr val=\"{name}\"><a:lumMod val=\"{by}\"/><a:lumOff val=\"{more}\"/></a:schemeClr>")
    };
    let greys = theme.chart_greys();
    let (letters, lines) = ((plain(greys[0]), grey(0)), (plain(greys[1]), grey(1)));
    let mut o = String::with_capacity(xml.len() + xml.len() / 4);
    for (i, p) in xml.split(GRID).enumerate() {
        if i > 0 {
            o += GRID;
        }
        // What is between the two ends of a grid is every other one.
        let p = if i % 2 == 1 { p.replace(&lines.0, &lines.1).into() } else { std::borrow::Cow::Borrowed(p) };
        // Of the rest, only the letters: their colour may be that of something else.
        let mut rest = &*p;
        while let Some(a) = rest.find("<a:defRPr") {
            let end = rest[a..].find('>').map_or(rest.len(), |b| a + b + 1);
            // With nothing in it, it has no end of its own.
            let b = if rest[..end].ends_with("/>") { end } else { rest[end..].find("</a:defRPr>").map_or(rest.len(), |b| end + b) };
            o += &rest[..a];
            o += &rest[a..b].replace(&letters.0, &letters.1);
            rest = &rest[b..];
        }
        o += rest;
    }
    let mut xml = o;
    for (k, c) in theme.colors[4..10].iter().enumerate() {
        xml = xml.replace(&plain(*c), &format!("<a:schemeClr val=\"accent{}\"/>", k + 1));
    }
    xml
}

/// `c:chart` as it goes inside a `graphicData`.
pub fn reference(rel: &str) -> String {
    format!("<c:chart xmlns:c=\"{}\" xmlns:r=\"{REL}\" r:id=\"{}\"/>", write::NAMESPACE, escape(rel))
}
/// What goes in the `graphicData` of a chart, with the `uri` it is under.
pub fn data_of(g: &Chart, rel: &str) -> String {
    let (uri, inside) = match g.modern {
        Some(_) => (modern::NAMESPACE, format!("<cx:chart xmlns:cx=\"{}\" xmlns:r=\"{REL}\" r:id=\"{}\"/>", modern::NAMESPACE, escape(rel))),
        None => (write::NAMESPACE, reference(rel)),
    };
    format!("<a:graphicData xmlns:a=\"{}\" uri=\"{uri}\">{inside}</a:graphicData>", write::DML)
}
/// What the part says.
pub fn chart_of(q: &mut Package, part: &str, theme: &Theme) -> Option<Chart> {
    Some(read(&q.xml(part).ok()?, theme))
}

/// Takes out the charts nobody points to any more, with their workbooks: versions that were
/// changed and charts that were deleted. `live` are the parts the remaining relationships point
/// to; `made`, those that may go. Returns what was removed.
pub fn prune(q: &mut Package, made: &[String], live: &HashSet<String>) -> Vec<String> {
    let of = |q: &mut Package, p: &str| -> Vec<String> { q.relationships(p).into_values().filter(|r| !r.external).map(|r| r.target).collect() };
    let low = |s: &str| s.trim_start_matches('/').to_lowercase();
    let (stay, go): (Vec<&String>, Vec<&String>) = made.iter().filter(|p| q.exists(p)).partition(|p| live.contains(&low(p)));
    // Another chart, also one that was never touched, may share a part with one that goes.
    let mut kept: HashSet<String> = stay.into_iter().flat_map(|p| of(q, p)).map(|p| low(&p)).collect();
    for p in live.iter().filter(|p| p.contains("chart")) {
        kept.extend(of(q, p).iter().map(|p| low(p)));
    }
    let mut out = vec![];
    for p in go {
        for t in of(q, p) {
            if !kept.contains(&low(&t)) && !live.contains(&low(&t)) && q.exists(&t) {
                q.delete(&t);
                out.push(t);
            }
        }
        q.delete(&rels_path(p));
        q.delete(p);
        out.push(p.clone());
    }
    out
}

/// The list of content types without those parts.
pub fn without_types(b: &[u8], gone: &[String]) -> Result<Vec<u8>, Error> {
    let mut a = Tree::read(b)?;
    let gone: HashSet<String> = gone.iter().map(|g| g.to_ascii_lowercase()).collect();
    a.root.children.retain(|h| !matches!(h, crate::tree::Child::E(e) if e.is("Override") && e.attr("PartName").is_some_and(|n| gone.contains(&n.trim_start_matches('/').to_ascii_lowercase()))));
    Ok(a.write())
}
