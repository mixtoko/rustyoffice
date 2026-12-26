//! `xl/metadata.xml`: what `cm` means on a cell. Only its mark of dynamic arrays is used.
use ooxml::parts::{add_part, edit};
use ooxml::tree::{insert, Child, Elem, Tree};
use ooxml::xml::Node;
use ooxml::{Error, Package};

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"/>";
pub(crate) const ROOT: &str = "<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"/>";
pub(crate) const CONTENT: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml";
const TYPE: &str = "<metadataType name=\"XLDAPR\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\" cellMeta=\"1\"/>";
const FUTURE: &str = "<futureMetadata name=\"XLDAPR\" count=\"1\"><bk><extLst><ext uri=\"{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}\"><xda:dynamicArrayProperties xmlns:xda=\"http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray\" fDynamic=\"1\" fCollapsed=\"0\"/></ext></extLst></bk></futureMetadata>";
pub(crate) const ORDER: &[&str] = &["metadataTypes", "metadataStrings", "mdxMetadata", "futureMetadata", "cellMetadata", "valueMetadata", "extLst"];

/// For each value of `cm`, from 1, whether it marks a dynamic array.
pub(crate) fn dynamic_marks(n: &Node) -> Vec<bool> {
    let types: Vec<&str> = n.child("metadataTypes").map(|t| t.all_items("metadataType").map(|t| t.attr("name").unwrap_or("")).collect()).unwrap_or_default();
    let on = |v: &str| matches!(v, "1" | "true");
    let future: Vec<bool> = n
        .children
        .iter()
        .find(|f| f.is("futureMetadata") && f.attr("name") == Some("XLDAPR"))
        .map(|f| f.all_items("bk").map(|b| b.find("dynamicArrayProperties").and_then(|p| p.attr("fDynamic")).is_some_and(on)).collect())
        .unwrap_or_default();
    let Some(cells) = n.child("cellMetadata") else { return vec![] };
    cells
        .all_items("bk")
        .map(|b| {
            b.all_items("rc").any(|r| {
                let t = r.num::<usize>("t").and_then(|t| t.checked_sub(1)).and_then(|t| types.get(t));
                t == Some(&"XLDAPR") && r.num::<usize>("v").and_then(|v| future.get(v)) == Some(&true)
            })
        })
        .collect()
}

/// A copy of a piece of XML with identifiers of this tree.
pub(crate) fn graft(a: &mut Tree, pre: &str, xml: &str) -> Result<Elem, Error> {
    fn copy(a: &mut Tree, pre: &str, e: &Elem) -> Elem {
        let mut n = a.new(&if e.name.contains(':') { e.name.to_string() } else { format!("{pre}{}", e.name) });
        for (k, v) in e.list() {
            n.set_attr(k, v);
        }
        n.children = e.elems().map(|e| Child::E(copy(a, pre, e))).collect();
        n
    }
    let t = Tree::read(xml.as_bytes())?;
    Ok(copy(a, pre, &t.root))
}

/// The `cm` of dynamic arrays in this workbook, which is added if it does not have one.
pub(crate) fn dynamic_index(q: &mut Package, workbook: &str) -> Result<u32, Error> {
    q.refresh();
    let part = q.relationships(workbook).values().find(|r| r.kind == "sheetMetadata").map(|r| r.target.clone()).filter(|p| q.exists(p));
    let part = match part {
        Some(p) => p,
        None => {
            let p = "xl/metadata.xml".to_string();
            add_part(q, workbook, &p, HEAD.into(), "sheetMetadata", CONTENT)?;
            p
        }
    };
    let a = Tree::read(&q.part(&part)?)?;
    if let Some(i) = dynamic_marks(&a.root.to_node()).iter().position(|x| *x) {
        return Ok(i as u32 + 1);
    }
    edit(q, &part, |a| {
        let pre = a.root.prefix().to_string();
        let pre = if pre.is_empty() { pre } else { format!("{pre}:") };
        // Adds an entry to a list, which may not be there. Returns its position.
        let mut add = |list: &str, e: Elem| {
            if a.root.child(list).is_none() {
                let l = a.new(&format!("{pre}{list}"));
                insert(&mut a.root, l, ORDER);
            }
            let l = a.root.child_mut(list).ok_or_else(|| Error::Corrupt("metadatos no válidos".into()))?;
            l.children.push(Child::E(e));
            let n = l.elems().count();
            l.set_attr("count", &n.to_string());
            Ok::<usize, Error>(n)
        };
        let mut fresh = Tree::read(HEAD.as_bytes())?;
        let kind = graft(&mut fresh, &pre, TYPE)?;
        let t = add("metadataTypes", kind)?;
        let cell = graft(&mut fresh, &pre, &format!("<bk><rc t=\"{t}\" v=\"0\"/></bk>"))?;
        let n = add("cellMetadata", cell)?;
        a.root.children.retain(|c| !matches!(c, Child::E(e) if e.is("futureMetadata") && e.attr("name").as_deref() == Some("XLDAPR")));
        let f = graft(&mut fresh, &pre, FUTURE)?;
        insert(&mut a.root, f, ORDER);
        Ok(n as u32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_added_once() {
        let mut q = crate::blank::template("Hoja1");
        let w = q.primary().unwrap();
        assert_eq!(dynamic_index(&mut q, &w).unwrap(), 1);
        assert_eq!(dynamic_index(&mut q, &w).unwrap(), 1);
        // With the metadata of something else, it goes after it.
        let other = format!("{}<metadataTypes count=\"1\"><metadataType name=\"XLRICHVALUE\"/></metadataTypes><futureMetadata name=\"XLRICHVALUE\" count=\"1\"><bk/></futureMetadata><cellMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/></bk></cellMetadata></metadata>", HEAD.replace("/>", ">"));
        q.set("xl/metadata.xml", other.into_bytes());
        assert_eq!(dynamic_index(&mut q, &w).unwrap(), 2);
        assert_eq!(dynamic_marks(&q.xml("xl/metadata.xml").unwrap()), [false, true]);
        assert_eq!(dynamic_index(&mut q, &w).unwrap(), 2);
    }
}
