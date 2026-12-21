//! Adding and changing parts of a package.
use crate::tree::{Tree, Child};
use crate::{Error, Package};
use std::collections::BTreeSet;

pub fn edit<T>(q: &mut Package, part: &str, f: impl FnOnce(&mut Tree) -> Result<T, Error>) -> Result<T, Error> {
    let mut a = Tree::read(&q.part(part)?)?;
    let r = f(&mut a)?;
    q.set(part, a.write());
    Ok(r)
}
pub fn rels_path(part: &str) -> String {
    let (d, n) = part.rsplit_once('/').unwrap_or(("", part));
    if d.is_empty() { format!("_rels/{n}.rels") } else { format!("{d}/_rels/{n}.rels") }
}
/// Says what a part holds.
pub fn add_type(q: &mut Package, part: &str, content: &str) -> Result<(), Error> {
    edit(q, "[Content_Types].xml", |a| {
        let pre = a.root.prefix().to_string();
        let mut e = a.new(&if pre.is_empty() { "Override".into() } else { format!("{pre}:Override") });
        e.set_attr("PartName", &format!("/{part}"));
        e.set_attr("ContentType", content);
        a.root.children.push(Child::E(e));
        Ok(())
    })
}
/// New part, with its content type and its relationship. Returns the relationship id.
pub fn add_part(q: &mut Package, from: &str, part: &str, b: Vec<u8>, kind: &str, content: &str) -> Result<String, Error> {
    q.set(part, b);
    add_type(q, part, content)?;
    let r = rels_path(from);
    if !q.exists(&r) {
        q.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
    }
    edit(q, &r, |a| {
        let used: BTreeSet<String> = a.root.elems().filter_map(|e| e.attr("Id")).collect();
        let id = (1..).map(|i| format!("rId{i}")).find(|i| !used.contains(i)).unwrap_or_default();
        let pre = a.root.prefix().to_string();
        let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
        e.set_attr("Id", &id);
        e.set_attr("Type", &format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}"));
        e.set_attr("Target", &format!("/{part}"));
        a.root.children.push(Child::E(e));
        Ok(id)
    })
}
/// Adds the SVG that a picture was made from, next to `from`; returns what goes inside the `a:blip`
/// of its PNG (which old programs show).
pub fn add_svg(q: &mut Package, from: &str, part: &str, svg: Vec<u8>) -> Result<String, Error> {
    let rel = add_part(q, from, part, svg, "image", "image/svg+xml")?;
    Ok(format!("<a:extLst><a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\"><asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" r:embed=\"{rel}\"/></a:ext></a:extLst>"))
}
