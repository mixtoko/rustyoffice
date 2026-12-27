//! Adding and changing parts of a package.
use crate::tree::{Child, Elem, Tree};
use crate::{Error, Package};
use std::collections::HashSet;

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
/// The identifiers of a list of relationships, also of the ones that a damaged file has where
/// they should not be.
pub fn used_ids(rels: &Elem) -> HashSet<String> {
    let mut used = HashSet::new();
    rels.walk(&mut |e| used.extend(e.attr("Id")));
    used
}
/// The next one that is free.
pub fn free_id(rels: &Elem) -> String {
    let used = used_ids(rels);
    (1..).map(|i| format!("rId{i}")).find(|i| !used.contains(i)).unwrap_or_default()
}
/// The number of something new among others that have theirs: after all of them, or the first that
/// is free if one already has the last that programs take.
pub fn free_number(used: impl IntoIterator<Item = i64>, first: i64, last: i64) -> i64 {
    let used: HashSet<i64> = used.into_iter().collect();
    match used.iter().max() {
        Some(&n) if n >= last => (first..last).find(|n| !used.contains(n)).unwrap_or(last),
        Some(&n) => (n + 1).max(first),
        None => first,
    }
}
/// Says what a part holds. A damaged file may say it already of a part that nothing points to:
/// twice, other programs would not open it.
pub fn add_type(q: &mut Package, part: &str, content: &str) -> Result<(), Error> {
    add_types(q, &[(part.to_string(), content.to_string())])
}
/// The same of many parts, with the list read and written a single time.
pub fn add_types(q: &mut Package, new: &[(String, String)]) -> Result<(), Error> {
    if new.is_empty() {
        return Ok(());
    }
    let names: HashSet<String> = new.iter().map(|n| n.0.to_ascii_lowercase()).collect();
    edit(q, "[Content_Types].xml", |a| {
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("Override") && e.attr("PartName").is_some_and(|n| names.contains(&n.trim_start_matches('/').to_ascii_lowercase()))));
        let pre = a.root.prefix().to_string();
        let tag = if pre.is_empty() { "Override".into() } else { format!("{pre}:Override") };
        for (part, content) in new {
            let mut e = a.new(&tag);
            e.set_attr("PartName", &format!("/{part}"));
            e.set_attr("ContentType", content);
            a.root.children.push(Child::E(e));
        }
        Ok(())
    })
}
/// New part, with its content type and its relationship. Returns the relationship id. If a damaged
/// file has no room for it, nothing is changed.
pub fn add_part(q: &mut Package, from: &str, part: &str, b: Vec<u8>, kind: &str, content: &str) -> Result<String, Error> {
    let types = q.part("[Content_Types].xml")?;
    let id = add_type(q, part, content).and_then(|_| add_relationship(q, from, part, kind)).inspect_err(|_| q.set("[Content_Types].xml", types))?;
    q.set(part, b);
    Ok(id)
}
/// Many new parts of one other: its name, what it has, the kind of its relationship and its content
/// type. The same as [`add_part`] for each one, but the lists are read and written a single time.
pub fn add_parts(q: &mut Package, from: &str, new: Vec<(String, Vec<u8>, &str, &str)>) -> Result<Vec<String>, Error> {
    let types = q.part("[Content_Types].xml")?;
    let all: Vec<(String, String)> = new.iter().map(|n| (n.0.clone(), n.3.to_string())).collect();
    let related: Vec<(&str, &str)> = new.iter().map(|n| (&*n.0, n.2)).collect();
    let ids = add_types(q, &all).and_then(|_| add_relationships(q, from, &related)).inspect_err(|_| q.set("[Content_Types].xml", types))?;
    for (part, b, ..) in new {
        q.set(&part, b);
    }
    Ok(ids)
}
/// Relationship from a part to another one that is there. Returns its id. The kind is the last
/// piece of its type, or all of it for those that are not of the standard.
pub fn add_relationship(q: &mut Package, from: &str, part: &str, kind: &str) -> Result<String, Error> {
    add_relationships(q, from, &[(part, kind)]).map(|v| v.into_iter().next().unwrap_or_default())
}
/// The same for many, with the list read and written a single time.
pub fn add_relationships(q: &mut Package, from: &str, new: &[(&str, &str)]) -> Result<Vec<String>, Error> {
    let r = rels_path(from);
    if !q.exists(&r) {
        q.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
    }
    edit(q, &r, |a| {
        let used = used_ids(&a.root);
        let mut free = (1..).map(|i| format!("rId{i}")).filter(|i| !used.contains(i));
        let pre = a.root.prefix().to_string();
        let tag = if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") };
        let mut ids = vec![];
        for (part, kind) in new {
            let id = free.next().unwrap_or_default();
            let mut e = a.new(&tag);
            e.set_attr("Id", &id);
            e.set_attr("Type", &if kind.contains("://") { kind.to_string() } else { format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}") });
            e.set_attr("Target", &format!("/{part}"));
            a.root.children.push(Child::E(e));
            ids.push(id);
        }
        Ok(ids)
    })
}
/// Adds the SVG that a picture was made from, next to `from`; returns what goes inside the `a:blip`
/// of its PNG (which old programs show).
pub fn add_svg(q: &mut Package, from: &str, part: &str, svg: Vec<u8>) -> Result<String, Error> {
    let rel = add_part(q, from, part, svg, "image", "image/svg+xml")?;
    Ok(svg_extension(&rel))
}
/// The same for one that is already there, by its relationship.
pub fn svg_extension(rel: &str) -> String {
    format!("<a:extLst><a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\"><asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" r:embed=\"{rel}\"/></a:ext></a:extLst>")
}
/// Whether `b` is an SVG file. Looks only at its beginning.
pub fn is_svg(b: &[u8]) -> bool {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b).trim_ascii_start();
    if b.first() != Some(&b'<') {
        return false;
    }
    let head = &b[..b.len().min(4096)];
    let has = |s: &[u8]| head.windows(s.len()).any(|w| w == s);
    has(b"<svg") || has(b":svg ") || has(b":svg\n")
}
/// Relationship of the SVG that an `a:blip` carries next to its PNG.
pub fn svg_blip(blip: &crate::xml::Node) -> Option<&str> {
    blip.find("svgBlip")?.rel("embed")
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_number_of_something_new() {
        use super::free_number;
        assert_eq!(free_number([], 1, 9), 1);
        assert_eq!(free_number([3, 1], 1, 9), 4);
        assert_eq!(free_number([-7], 0, 9), 0);
        assert_eq!(free_number([5], 164, 999), 164);
        // The last one is taken, or one beyond.
        assert_eq!((free_number([9, 1], 1, 9), free_number([i64::MAX, 1, 2], 1, 9), free_number([9], 0, 9)), (2, 3, 0));
    }
}
